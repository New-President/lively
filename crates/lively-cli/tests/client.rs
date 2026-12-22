//! `Livelycu` against a mock core on a pipe of its own. The default pipe, which
//! a real core would serve, is never written to.
#![cfg(windows)]

use std::{
    io,
    pin::Pin,
    process::Command,
    sync::mpsc,
    task::{Context, Poll},
    thread,
};

use lively_cli::client::{
    EXIT_IPC, EXIT_NOT_RUNNING, EXIT_OK, EXIT_USAGE, NOT_RUNNING_WARNING, core_running, run,
};
use lively_ipc::{PipeListener, commands};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::windows::named_pipe::NamedPipeServer,
};
use tonic::{Request, Response, Status};

fn pipe_name(test: &str) -> String {
    format!(r"\\.\pipe\lively-cli-test:{test}:{}", std::process::id())
}

struct Mock(mpsc::Sender<Vec<String>>);

#[tonic::async_trait]
impl commands::commands_service_server::CommandsService for Mock {
    async fn automation_command(
        &self,
        request: Request<commands::AutomationCommandRequest>,
    ) -> Result<Response<()>, Status> {
        self.0.send(request.into_inner().args).unwrap();
        Ok(Response::new(()))
    }
    async fn show_ui(&self, _: Request<()>) -> Result<Response<()>, Status> {
        Err(Status::unimplemented("not expected"))
    }
    async fn close_ui(&self, _: Request<()>) -> Result<Response<()>, Status> {
        Err(Status::unimplemented("not expected"))
    }
    async fn restart_ui(&self, _: Request<()>) -> Result<Response<()>, Status> {
        Err(Status::unimplemented("not expected"))
    }
    async fn show_debugger(&self, _: Request<()>) -> Result<Response<()>, Status> {
        Err(Status::unimplemented("not expected"))
    }
    async fn screensaver(
        &self,
        _: Request<commands::ScreensaverRequest>,
    ) -> Result<Response<()>, Status> {
        Err(Status::unimplemented("not expected"))
    }
    async fn shut_down(&self, _: Request<()>) -> Result<Response<()>, Status> {
        Err(Status::unimplemented("not expected"))
    }
    async fn save_rect_ui(&self, _: Request<()>) -> Result<Response<()>, Status> {
        Err(Status::unimplemented("not expected"))
    }
    async fn restart_ui_with_args(
        &self,
        _: Request<commands::RestartRequest>,
    ) -> Result<Response<()>, Status> {
        Err(Status::unimplemented("not expected"))
    }
}

struct Connection(NamedPipeServer);

impl tonic::transport::server::Connected for Connection {
    type ConnectInfo = ();
    fn connect_info(&self) {}
}

impl AsyncRead for Connection {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_read(cx, buf)
    }
}

impl AsyncWrite for Connection {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.0).poll_write(cx, buf)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_shutdown(cx)
    }
}

/// Serve until the test process ends. Returns once the pipe exists.
fn mock_core(pipe: &str) -> mpsc::Receiver<Vec<String>> {
    let (sender, received) = mpsc::channel();
    let (ready, is_ready) = mpsc::channel();
    let pipe = pipe.to_owned();
    thread::spawn(move || {
        lively_ipc::runtime().unwrap().block_on(async {
            let mut listener = PipeListener::bind(pipe).unwrap();
            ready.send(()).unwrap();
            let incoming = async_stream::stream! {
                loop {
                    yield listener.accept().await.map(Connection);
                }
            };
            tonic::transport::Server::builder()
                .add_service(
                    commands::commands_service_server::CommandsServiceServer::new(Mock(sender)),
                )
                .serve_with_incoming(incoming)
                .await
                .unwrap();
        });
    });
    is_ready.recv().unwrap();
    received
}

/// Exit code, standard output, standard error.
fn livelycu(pipe: &str, args: &[&str]) -> (u8, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let args = args.iter().map(|a| (*a).to_owned()).collect();
    let code = run(args, pipe, &mut out, &mut err);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn forwards_the_arguments_unchanged() {
    let pipe = pipe_name("forward");
    let received = mock_core(&pipe);
    assert!(core_running(&pipe));
    for args in [
        &["closewp", "--monitor", "-1"][..],
        &["--volume=+10"],
        &["setwp", "--file", r"C:\a b\ü.mp4", "--monitor", "2"],
        &["unbound", "words", "--"],
        &[],
    ] {
        let (code, out, err) = livelycu(&pipe, args);
        assert_eq!(
            (code, out.as_str(), err.as_str()),
            (EXIT_OK, "", ""),
            "{args:?}"
        );
        assert_eq!(received.try_recv().unwrap(), args);
    }
}

#[test]
fn forwards_help_and_bad_arguments_after_rendering_local_diagnostics() {
    let pipe = pipe_name("rejected");
    let received = mock_core(&pipe);

    let (code, out, err) = livelycu(&pipe, &["closewp"]);
    assert_eq!((code, out.as_str()), (EXIT_USAGE, ""));
    assert!(
        err.contains("Required option 'monitor' is missing."),
        "{err}"
    );
    assert_eq!(received.try_recv().unwrap(), ["closewp"]);

    let (code, out, err) = livelycu(&pipe, &["--help"]);
    assert_eq!((code, out.as_str()), (EXIT_OK, ""));
    assert!(err.contains("  setwp          Apply wallpaper."), "{err}");
    assert_eq!(received.try_recv().unwrap(), ["--help"]);

    let (code, _, err) = livelycu(&pipe, &["--version"]);
    assert_eq!(code, EXIT_OK);
    assert_eq!(err, format!("Livelycu {}\n", env!("CARGO_PKG_VERSION")));
    assert_eq!(received.try_recv().unwrap(), ["--version"]);

    assert!(received.try_recv().is_err());
}

#[test]
fn warns_like_upstream_when_the_core_is_not_running() {
    let pipe = pipe_name("absent");
    assert!(!core_running(&pipe));
    let warning = format!("{NOT_RUNNING_WARNING}\n");

    let started = std::time::Instant::now();
    let (code, out, err) = livelycu(&pipe, &["--showApp", "true"]);
    assert_eq!(
        (code, out.as_str(), err.as_str()),
        (EXIT_NOT_RUNNING, warning.as_str(), "")
    );
    // It does not wait for a core to appear.
    assert!(started.elapsed() < std::time::Duration::from_secs(1));

    let (code, out, _) = livelycu(&pipe, &["closewp"]);
    assert_eq!((code, out.as_str()), (EXIT_USAGE, warning.as_str()));
    let (code, out, _) = livelycu(&pipe, &["help"]);
    assert_eq!((code, out.as_str()), (EXIT_OK, warning.as_str()));
}

#[test]
fn reports_a_core_that_does_not_answer() {
    let pipe = pipe_name("broken");
    let (ready, is_ready) = mpsc::channel();
    let name = pipe.clone();
    thread::spawn(move || {
        lively_ipc::runtime().unwrap().block_on(async {
            let mut listener = PipeListener::bind(name).unwrap();
            ready.send(()).unwrap();
            // Hang up on every caller.
            loop {
                drop(listener.accept().await.unwrap());
            }
        });
    });
    is_ready.recv().unwrap();

    let (code, out, err) = livelycu(&pipe, &["--play", "false"]);
    assert_eq!((code, out.as_str()), (EXIT_IPC, ""));
    assert!(err.starts_with("Failed to communicate with Core:"), "{err}");
}

/// The built program, using only help and invalid arguments with no effects.
#[test]
fn executable_exit_codes() {
    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_Livelycu"))
            .args(args)
            .output()
            .unwrap();
        (
            output.status.code().unwrap(),
            String::from_utf8(output.stderr).unwrap(),
        )
    };
    let (code, err) = run(&["help", "screenshot"]);
    assert_eq!(code, i32::from(EXIT_OK));
    assert!(
        err.contains("  --file       Required. Save filepath (.jpg)"),
        "{err}"
    );
    let (code, err) = run(&["seekwp"]);
    assert_eq!(code, i32::from(EXIT_USAGE));
    assert!(err.contains("Required option 'value' is missing."), "{err}");
}

/// CLI-08, the part owned by the command line: `app --showApp` parses to the
/// option the core acts on and reaches the core's command channel unchanged.
/// The core must call its UI runner on `show_app` (`Some(true)` shows, `Some(false)` closes).
#[test]
fn show_app_is_parsed_and_forwarded() {
    use lively_cli::{Command, parse};
    let pipe = pipe_name("showapp");
    let received = mock_core(&pipe);
    for (word, value) in [("true", true), ("false", false)] {
        let args = ["app", "--showApp", word];
        let Ok(Command::App(options)) = parse(&args) else {
            panic!("not an app command: {args:?}");
        };
        assert_eq!(options.show_app, Some(value));
        assert_eq!(livelycu(&pipe, &args).0, EXIT_OK);
        assert_eq!(received.try_recv().unwrap(), args);
    }
}

/// CLI-04: a 1.x core holds only a mutex with no RPC pipe, so `Livelycu` treats
/// it as not running until a 2.x pipe is also present.
#[test]
fn v1_mutex_without_pipe_is_not_treated_as_running_until_pipe_exists() {
    use lively_cli::lifecycle::{LivelyAppVer, running_app_ver};
    use windows::{
        Win32::{Foundation::CloseHandle, System::Threading::CreateMutexW},
        core::HSTRING,
    };

    let mutex_name = format!(r"Local\lively-cli-v1-test:{}", std::process::id());
    let pipe = pipe_name("v1-vs-v2");
    // SAFETY: unique test mutex closed before returning.
    let handle = unsafe { CreateMutexW(None, false, &HSTRING::from(&mutex_name)) }.unwrap();
    let warning = format!("{NOT_RUNNING_WARNING}\n");

    assert_eq!(running_app_ver(&mutex_name, &pipe), LivelyAppVer::V1);
    let (code, out, err) = livelycu(&pipe, &["--showApp", "true"]);
    assert_eq!(
        (code, out.as_str(), err.as_str()),
        (EXIT_NOT_RUNNING, warning.as_str(), "")
    );

    let received = mock_core(&pipe);
    assert_eq!(running_app_ver(&mutex_name, &pipe), LivelyAppVer::V2);
    let (code, out, err) = livelycu(&pipe, &["--showApp", "true"]);
    assert_eq!((code, out.as_str(), err.as_str()), (EXIT_OK, "", ""));
    assert_eq!(received.try_recv().unwrap(), ["--showApp", "true"]);

    // SAFETY: handle was created above and is closed once.
    unsafe {
        let _ = CloseHandle(handle);
    }
}
