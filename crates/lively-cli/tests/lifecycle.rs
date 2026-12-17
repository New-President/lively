//! CLI-04: a 1.x core is told apart from a 2.x core by the pipe next to the mutex.
//! Mutexes and pipes are private to the test process; no Lively is touched.

use std::cell::Cell;

use lively_cli::lifecycle::{LivelyAppVer, classify, mutex_exists, pipe_exists, running_app_ver};
use windows::{
    Win32::{Foundation::CloseHandle, System::Threading::CreateMutexW},
    core::HSTRING,
};

#[test]
fn decision_table() {
    assert_eq!(classify(false, || true), LivelyAppVer::Nil);
    assert_eq!(classify(false, || false), LivelyAppVer::Nil);
    assert_eq!(classify(true, || false), LivelyAppVer::V1);
    assert_eq!(classify(true, || true), LivelyAppVer::V2);
}

#[test]
fn the_pipe_is_only_looked_at_when_the_mutex_exists() {
    let asked = Cell::new(false);
    classify(false, || {
        asked.set(true);
        true
    });
    assert!(!asked.get());
}

#[test]
fn real_mutex_and_pipe_give_nil_then_v1_then_v2() {
    let id = std::process::id();
    let mutex = format!("LIVELY-CLI-TEST-{id}");
    let pipe = format!(r"\\.\pipe\lively-cli-lifecycle-{id}");
    assert_eq!(running_app_ver(&mutex, &pipe), LivelyAppVer::Nil);
    assert!(!mutex_exists(&mutex) && !pipe_exists(&pipe));

    // SAFETY: the name is a terminated string; the handle is closed below.
    let handle = unsafe { CreateMutexW(None, false, &HSTRING::from(mutex.as_str())) }.unwrap();
    assert_eq!(running_app_ver(&mutex, &pipe), LivelyAppVer::V1);

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let _guard = runtime.enter();
    let server = tokio::net::windows::named_pipe::ServerOptions::new()
        .first_pipe_instance(true)
        .create(&pipe)
        .unwrap();
    assert_eq!(running_app_ver(&mutex, &pipe), LivelyAppVer::V2);
    drop(server);

    // A pipe without the mutex is no core at all.
    // SAFETY: the handle came from `CreateMutexW` above and is closed once.
    unsafe { CloseHandle(handle) }.unwrap();
    assert_eq!(running_app_ver(&mutex, &pipe), LivelyAppVer::Nil);
}
