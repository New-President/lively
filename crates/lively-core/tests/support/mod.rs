pub mod harness;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use windows::Win32::{
    Foundation::*,
    System::{Diagnostics::ToolHelp::*, Threading::*},
};
pub struct Pinned(HANDLE);
impl Pinned {
    #[allow(
        dead_code,
        reason = "Only tests that compare player identities need the PID."
    )]
    pub fn pid(&self) -> u32 {
        // SAFETY: the retained process handle has limited-query access.
        unsafe { GetProcessId(self.0) }
    }

    pub fn release(self) {
        let handle = self.0;
        std::mem::forget(self);
        // SAFETY: ownership was removed from the guard; close exactly once without terminating the observed process.
        unsafe {
            let _ = CloseHandle(handle);
        }
    }
    pub fn path(&self) -> windows::core::Result<std::path::PathBuf> {
        let mut buffer = vec![0u16; 32768];
        let mut size = buffer.len() as u32;
        // SAFETY: writable bounded buffer and an owned limited-query process handle.
        unsafe {
            QueryFullProcessImageNameW(
                self.0,
                PROCESS_NAME_WIN32,
                windows::core::PWSTR(buffer.as_mut_ptr()),
                &mut size,
            )?;
        }
        Ok(std::path::PathBuf::from(String::from_utf16_lossy(
            &buffer[..size as usize],
        )))
    }
    #[allow(
        dead_code,
        reason = "Shared helper; only crash-injection test binaries terminate a child."
    )]
    pub fn terminate(&self) -> windows::core::Result<()> {
        // SAFETY: this handle pins a test-owned descendant; no PID lookup occurs at termination.
        unsafe { TerminateProcess(self.0, 150) }
    }
    pub fn open(pid: u32) -> windows::core::Result<Self> {
        // SAFETY: caller provides only PIDs collected from its owned fixture tree; handle pins identity.
        unsafe {
            OpenProcess(
                PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE,
                false,
                pid,
            )
            .map(Self)
        }
    }
    pub fn exited(&self, milliseconds: u32) -> bool {
        // SAFETY: the wrapper owns a process handle for the complete wait.
        unsafe { WaitForSingleObject(self.0, milliseconds) == WAIT_OBJECT_0 }
    }
    #[allow(dead_code, reason = "Only the crash test looks at how a player ended.")]
    pub fn exit_code(&self) -> u32 {
        let mut code = 0;
        // SAFETY: an owned limited-query process handle and a writable output.
        unsafe { GetExitCodeProcess(self.0, &mut code) }.unwrap();
        code
    }
    fn created(&self) -> windows::core::Result<u64> {
        let (mut created, mut exited, mut kernel, mut user) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        // SAFETY: outputs are writable and the owned handle has limited-query access.
        unsafe {
            GetProcessTimes(self.0, &mut created, &mut exited, &mut kernel, &mut user)?;
        }
        Ok((u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime))
    }
}
impl Drop for Pinned {
    fn drop(&mut self) {
        // SAFETY: only test-owned pinned processes are retained; clean leftovers on failed assertions, then close.
        unsafe {
            let _ = TerminateProcess(self.0, 200);
            let _ = WaitForSingleObject(self.0, 5000);
            let _ = CloseHandle(self.0);
        }
    }
}
pub fn descendants(parent: u32) -> anyhow::Result<Vec<Pinned>> {
    let cutoff = u64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
            / 100,
    )? + 116_444_736_000_000_000;
    // SAFETY: snapshot is a new handle transferred to OwnedHandle for exactly one close.
    let snapshot =
        unsafe { OwnedHandle::from_raw_handle(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?.0) };
    let mut row = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut rows = Vec::new();
    // SAFETY: the snapshot remains owned; row advertises its initialized writable size.
    unsafe {
        if Process32FirstW(HANDLE(snapshot.as_raw_handle()), &mut row).is_ok() {
            loop {
                rows.push((row.th32ProcessID, row.th32ParentProcessID));
                if Process32NextW(HANDLE(snapshot.as_raw_handle()), &mut row).is_err() {
                    break;
                }
            }
        }
    }
    let mut ids = std::collections::BTreeSet::from([parent]);
    loop {
        let before = ids.len();
        for (id, parent) in &rows {
            if ids.contains(parent) {
                ids.insert(*id);
            }
        }
        if ids.len() == before {
            break;
        }
    }
    ids.remove(&parent);
    let root = Pinned::open(parent)?;
    let since = root.created();
    root.release();
    let since = since?;
    Ok(ids
        .into_iter()
        .filter_map(|pid| {
            let process = Pinned::open(pid).ok()?;
            // A reused parent PID can list strangers, which are older than the root. Dropping a
            // `Pinned` terminates it, so anything not ours must be released instead.
            if process
                .created()
                .is_ok_and(|created| (since..=cutoff).contains(&created))
            {
                Some(process)
            } else {
                process.release();
                None
            }
        })
        .collect())
}
