#![cfg(windows)]
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
};
use windows::Win32::{Foundation::*, System::Threading::*};
struct Parent(Child);
impl Drop for Parent {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
struct Pinned(HANDLE);
impl Pinned {
    fn open(pid: u32) -> Self {
        // SAFETY: PID came directly from the owned fixture; retain a handle so cleanup cannot target a reused PID.
        Self(
            unsafe {
                OpenProcess(
                    PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE,
                    false,
                    pid,
                )
            }
            .unwrap(),
        )
    }
    fn exited(&self, milliseconds: u32) -> bool {
        // SAFETY: this wrapper owns a valid process handle until Drop.
        unsafe { WaitForSingleObject(self.0, milliseconds) == WAIT_OBJECT_0 }
    }
}
impl Drop for Pinned {
    fn drop(&mut self) {
        // SAFETY: this handle pins only a test-owned process; guards remove leftovers even after failed assertions.
        unsafe {
            let _ = TerminateProcess(self.0, 200);
            let _ = WaitForSingleObject(self.0, 5000);
            let _ = CloseHandle(self.0);
        }
    }
}
#[test]
#[ignore = "requires cargo build -p lively-core --example watchdog_fixture and built LIVELY_WATCHDOG helper"]
// WDOG-04: real helper survives abrupt parent death and kills an explicitly tracked non-job parked child.
fn helper_survives_parent_job_lifetime_and_cleans_tracked_fixture() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let fixture = std::env::var_os("LIVELY_WATCHDOG_FIXTURE")
        .map(std::path::PathBuf::from)
        .unwrap_or(root.join("target-lively-core/debug/examples/watchdog_fixture.exe"));
    let helper = std::env::var_os("LIVELY_WATCHDOG")
        .map(std::path::PathBuf::from)
        .unwrap_or(root.join("target-lively-cli/debug/lively-watchdog.exe"));
    let mut parent = Parent(
        Command::new(fixture)
            .env("LIVELY_WATCHDOG", helper)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut ready = String::new();
    BufReader::new(parent.0.stdout.take().unwrap())
        .read_line(&mut ready)
        .unwrap();
    let ids: Vec<u32> = ready
        .split_whitespace()
        .map(|p| p.parse().unwrap())
        .collect();
    assert_eq!(ids.len(), 2);
    let child = Pinned::open(ids[0]);
    let watchdog = Pinned::open(ids[1]);
    assert!(!child.exited(0));
    assert!(!watchdog.exited(0));
    parent.0.kill().unwrap();
    parent.0.wait().unwrap();
    assert!(
        child.exited(10000),
        "watchdog did not terminate tracked fixture after parent crash"
    );
    assert!(
        watchdog.exited(10000),
        "watchdog did not exit after finishing parent-crash cleanup"
    );
}
