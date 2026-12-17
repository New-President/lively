//! `Lively.Common/Helpers/AppLifeCycleUtil.cs`: which Lively, if any, is running.
//!
//! A core is recognised by its single-instance mutex. Lively 1.x holds the same
//! mutex but has no gRPC pipe, which is how 2.x is told apart from it.

use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND},
        System::{
            Pipes::WaitNamedPipeW,
            Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE},
        },
    },
    core::HSTRING,
};

/// Upstream's `LivelyAppVer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LivelyAppVer {
    /// No core is running.
    Nil,
    /// A 1.x core: the mutex exists but the RPC pipe does not.
    V1,
    /// A 2.x core: the mutex and the RPC pipe both exist.
    V2,
}

/// The decision of `GetRunningLivelyAppVer`, given what was found. The pipe is
/// only looked at when the mutex exists, as upstream does.
pub fn classify(mutex_exists: bool, pipe_exists: impl FnOnce() -> bool) -> LivelyAppVer {
    if !mutex_exists {
        LivelyAppVer::Nil
    } else if pipe_exists() {
        LivelyAppVer::V2
    } else {
        LivelyAppVer::V1
    }
}

/// `IsAppMutexRunning`: whether a mutex of this name exists. Opens it for
/// waiting only, never takes it, and closes the handle at once.
pub fn mutex_exists(name: &str) -> bool {
    let name = HSTRING::from(name);
    // SAFETY: `name` is a terminated string that outlives the call.
    match unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &name) } {
        Ok(handle) => {
            // SAFETY: the handle was just returned by `OpenMutexW` and is closed once.
            let _ = unsafe { CloseHandle(handle) };
            true
        }
        // Access denied and the like still mean that the mutex exists.
        Err(error) => error.code() != ERROR_FILE_NOT_FOUND.to_hresult(),
    }
}

/// `IsNamedPipeExists`: whether a pipe of this full name (`\\.\pipe\...`) exists.
/// Does not connect to it or wait for it.
pub fn pipe_exists(pipe: &str) -> bool {
    let name = HSTRING::from(pipe);
    // SAFETY: `name` is a terminated string that outlives the call.
    let available = unsafe { WaitNamedPipeW(&name, 1) };
    // Any failure but "no such pipe" (all instances busy) means a server exists.
    available.as_bool()
        || std::io::Error::last_os_error().raw_os_error() != Some(ERROR_FILE_NOT_FOUND.0 as i32)
}

/// `GetRunningLivelyAppVer` with the real mutex and pipe.
pub fn running_app_ver(mutex: &str, pipe: &str) -> LivelyAppVer {
    classify(mutex_exists(mutex), || pipe_exists(pipe))
}
