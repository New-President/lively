use std::{future::Future, io, time::Duration};
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeServer, ServerOptions};
use tonic::transport::{Channel, Endpoint};
use windows_sys::Win32::{
    Foundation::*,
    Security::{Authorization::*, *},
    System::{RemoteDesktop::*, Threading::*},
};

struct LocalAllocation(*mut core::ffi::c_void);
impl Drop for LocalAllocation {
    fn drop(&mut self) {
        // SAFETY: this allocation was returned by a Windows LocalAlloc-based API.
        unsafe {
            LocalFree(self.0);
        }
    }
}
struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the wrapper owns a valid token handle.
        unsafe {
            CloseHandle(self.0);
        }
    }
}
fn identity() -> io::Result<(String, u32)> {
    // SAFETY: every output pointer has valid backing storage; token and returned SID
    // string remain alive until copied, and both owning wrappers release resources.
    unsafe {
        let mut token = core::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = Handle(token);
        let mut size = 0;
        GetTokenInformation(token.0, TokenUser, core::ptr::null_mut(), 0, &mut size);
        let mut buffer = vec![0usize; (size as usize).div_ceil(size_of::<usize>())];
        if GetTokenInformation(
            token.0,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            size,
            &mut size,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let user = &*buffer.as_ptr().cast::<TOKEN_USER>();
        let mut string = core::ptr::null_mut();
        if ConvertSidToStringSidW(user.User.Sid, &mut string) == 0 {
            return Err(io::Error::last_os_error());
        }
        let _allocation = LocalAllocation(string.cast());
        let mut len = 0;
        while *string.add(len) != 0 {
            len += 1;
        }
        let sid = String::from_utf16_lossy(core::slice::from_raw_parts(string, len));
        let mut session = 0;
        if ProcessIdToSessionId(GetCurrentProcessId(), &mut session) == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((sid, session))
    }
}
/// Full local pipe path, scoped to the current Windows user and logon session.
pub fn default_pipe_name() -> io::Result<String> {
    let (sid, session) = identity()?;
    Ok(format!(r"\\.\pipe\Grpc_LIVELY-RS:{sid}:{session}"))
}
fn create(name: &str, first: bool) -> io::Result<NamedPipeServer> {
    let (sid, _) = identity()?;
    let sddl: Vec<u16> = format!("D:P(A;;GA;;;{sid})\0").encode_utf16().collect();
    // SAFETY: SDDL is terminated, descriptor ownership is retained through creation,
    // and SECURITY_ATTRIBUTES points to valid storage for the duration of the call.
    unsafe {
        let mut descriptor = core::ptr::null_mut();
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            core::ptr::null_mut(),
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let _allocation = LocalAllocation(descriptor);
        let mut attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        ServerOptions::new()
            .first_pipe_instance(first)
            .reject_remote_clients(true)
            .create_with_security_attributes_raw(
                name,
                (&mut attributes as *mut SECURITY_ATTRIBUTES).cast(),
            )
    }
}
/// Owns the first listening instance from election through service startup.
pub struct PipeListener {
    name: String,
    next: NamedPipeServer,
}
impl PipeListener {
    pub fn bind(name: impl Into<String>) -> io::Result<Self> {
        let name = name.into();
        Ok(Self {
            next: create(&name, true)?,
            name,
        })
    }
    pub async fn accept(&mut self) -> io::Result<NamedPipeServer> {
        self.next.connect().await?;
        // Create the spare before handing the connected instance to HTTP/2.
        let spare = create(&self.name, false)?;
        Ok(std::mem::replace(&mut self.next, spare))
    }
}
#[derive(Debug, thiserror::Error)]
#[error("The core of Rustly is not running or could not be reached: {0}")]
pub struct CoreUnavailable(#[from] tonic::transport::Error);
/// Connect eagerly; retries busy/startup races for at most `timeout`.
/// The connector is retained by tonic so subsequent requests can reconnect.
pub async fn connect(
    name: impl Into<String>,
    timeout: Duration,
) -> Result<Channel, CoreUnavailable> {
    let name = name.into();
    Endpoint::from_static("http://[::]:50051")
        .connect_timeout(timeout)
        .connect_with_connector(tower::service_fn(move |_| {
            let name = name.clone();
            async move {
                tokio::time::timeout(timeout, async {
                    loop {
                        match ClientOptions::new().open(&name) {
                            Ok(pipe) => return Ok(hyper_util::rt::TokioIo::new(pipe)),
                            Err(e) if matches!(e.raw_os_error(), Some(231 | 2)) => {
                                tokio::time::sleep(Duration::from_millis(10)).await
                            }
                            Err(e) => return Err(e),
                        }
                    }
                })
                .await
                .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "core pipe unavailable"))?
            }
        }))
        .await
        .map_err(CoreUnavailable)
}
/// Runtime intended for the core's single IPC background thread.
pub fn runtime() -> io::Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
}

pub enum Instance {
    Primary(PipeListener),
    Forwarded,
}
pub async fn become_or_forward(
    name: impl Into<String>,
    mut args: Vec<String>,
    timeout: Duration,
) -> Result<Instance, Box<dyn std::error::Error + Send + Sync>> {
    let name = name.into();
    match PipeListener::bind(name.clone()) {
        Ok(listener) => Ok(Instance::Primary(listener)),
        Err(e) if e.raw_os_error() == Some(5) => {
            if args.is_empty() {
                args = vec!["--showApp".into(), "true".into()];
            }
            let channel = connect(name, timeout).await?;
            // As upstream, what becomes of the command is the running core's business: it can
            // fail, or take longer than this process waits.
            let _ = tokio::time::timeout(
                timeout,
                crate::CommandsClient::new(channel)
                    .automation_command(crate::commands::AutomationCommandRequest { args }),
            )
            .await;
            Ok(Instance::Forwarded)
        }
        Err(e) => Err(e.into()),
    }
}

/// All service implementations are required, so no RPC silently goes missing.
pub struct ServerBuilder<C, D, S, U, W> {
    pub commands: C,
    pub display: D,
    pub settings: S,
    pub update: U,
    pub desktop: W,
}
impl<C, D, S, U, W> ServerBuilder<C, D, S, U, W>
where
    C: crate::commands::commands_service_server::CommandsService,
    D: crate::display::display_service_server::DisplayService,
    S: crate::settings::settings_service_server::SettingsService,
    U: crate::update::update_service_server::UpdateService,
    W: crate::desktop::desktop_service_server::DesktopService,
{
    pub async fn serve(
        self,
        mut listener: PipeListener,
        shutdown: impl Future<Output = ()>,
    ) -> Result<(), tonic::transport::Error> {
        let incoming = async_stream::stream! { loop { match listener.accept().await { Ok(pipe) => yield Ok::<_, io::Error>(PipeIo(pipe)), Err(error) => { yield Err(error); break; } } } };
        tonic::transport::Server::builder()
            .add_service(
                crate::commands::commands_service_server::CommandsServiceServer::new(self.commands),
            )
            .add_service(
                crate::display::display_service_server::DisplayServiceServer::new(self.display),
            )
            .add_service(
                crate::settings::settings_service_server::SettingsServiceServer::new(self.settings),
            )
            .add_service(
                crate::update::update_service_server::UpdateServiceServer::new(self.update),
            )
            .add_service(
                crate::desktop::desktop_service_server::DesktopServiceServer::new(self.desktop),
            )
            .serve_with_incoming_shutdown(incoming, shutdown)
            .await
    }
}

/// Tokio pipe adapter carrying tonic connection metadata.
struct PipeIo(NamedPipeServer);
impl tonic::transport::server::Connected for PipeIo {
    type ConnectInfo = ();
    fn connect_info(&self) {}
}
impl tokio::io::AsyncRead for PipeIo {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<io::Result<()>> {
        std::pin::Pin::new(&mut self.0).poll_read(cx, buf)
    }
}
impl tokio::io::AsyncWrite for PipeIo {
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<io::Result<usize>> {
        std::pin::Pin::new(&mut self.0).poll_write(cx, buf)
    }
    fn poll_flush(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<io::Result<()>> {
        std::pin::Pin::new(&mut self.0).poll_flush(cx)
    }
    fn poll_shutdown(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<io::Result<()>> {
        std::pin::Pin::new(&mut self.0).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::io::AsRawHandle;

    fn descriptor_dacl(descriptor: PSECURITY_DESCRIPTOR) -> String {
        // SAFETY: the caller keeps the descriptor live and LocalAllocation owns the returned text.
        unsafe {
            let mut text = core::ptr::null_mut();
            assert_ne!(
                ConvertSecurityDescriptorToStringSecurityDescriptorW(
                    descriptor,
                    SDDL_REVISION_1,
                    DACL_SECURITY_INFORMATION,
                    &mut text,
                    core::ptr::null_mut(),
                ),
                0
            );
            let _text = LocalAllocation(text.cast());
            let mut len = 0;
            while *text.add(len) != 0 {
                len += 1;
            }
            String::from_utf16_lossy(core::slice::from_raw_parts(text, len))
        }
    }

    fn dacl_sddl(handle: HANDLE) -> String {
        // SAFETY: caller owns the live kernel handle; Windows allocates the returned
        // descriptor and string and LocalAllocation releases both on drop.
        unsafe {
            let mut descriptor = core::ptr::null_mut();
            assert_eq!(
                GetSecurityInfo(
                    handle,
                    SE_KERNEL_OBJECT,
                    DACL_SECURITY_INFORMATION,
                    core::ptr::null_mut(),
                    core::ptr::null_mut(),
                    core::ptr::null_mut(),
                    core::ptr::null_mut(),
                    &mut descriptor,
                ),
                0
            );
            let _descriptor = LocalAllocation(descriptor);
            descriptor_dacl(descriptor)
        }
    }

    fn canonical_dacl(sddl: &str) -> String {
        let sddl: Vec<u16> = sddl.encode_utf16().chain(Some(0)).collect();
        // SAFETY: terminated input and writable output. LocalAllocation owns the descriptor.
        unsafe {
            let mut descriptor = core::ptr::null_mut();
            assert_ne!(
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    sddl.as_ptr(),
                    SDDL_REVISION_1,
                    &mut descriptor,
                    core::ptr::null_mut(),
                ),
                0
            );
            let _descriptor = LocalAllocation(descriptor);
            descriptor_dacl(descriptor)
        }
    }

    #[test]
    // PARITY: RPC-01 (production default_pipe_name scopes the Rust pipe to current user SID and session).
    fn default_pipe_name_is_scoped_to_current_user_and_session() {
        let (sid, session) = identity().unwrap();
        assert!(sid.starts_with("S-1-"), "unexpected SID shape");
        let name = default_pipe_name().unwrap();
        assert_eq!(name, format!(r"\\.\pipe\Grpc_LIVELY-RS:{sid}:{session}"));
    }

    #[tokio::test(flavor = "current_thread")]
    // PARITY: RPC-02 (first and spare pipe instances grant access exclusively to the current user SID).
    async fn acl_has_only_current_user_and_election_is_exclusive() {
        let name = format!(r"\\.\pipe\Grpc_LIVELY-RS:acl-test:{}", std::process::id());
        let mut listener = PipeListener::bind(name.clone()).unwrap();
        assert_eq!(
            PipeListener::bind(name.clone())
                .err()
                .unwrap()
                .raw_os_error(),
            Some(5)
        );
        // Windows may spell the local Administrator SID as LA in the retrieved descriptor.
        let expected = canonical_dacl(&format!("D:P(A;;FA;;;{})", identity().unwrap().0));
        assert_eq!(dacl_sddl(listener.next.as_raw_handle()), expected);

        let connect_name = name.clone();
        let client = tokio::spawn(async move { ClientOptions::new().open(&connect_name).unwrap() });
        let accepted = listener.accept().await.unwrap();
        let _client = client.await.unwrap();
        assert_eq!(dacl_sddl(accepted.as_raw_handle()), expected);
        assert_eq!(dacl_sddl(listener.next.as_raw_handle()), expected);
    }
}
