//! What a test starts ends with it, as the players of the core do.
use std::sync::Once;
use windows::Win32::System::{JobObjects::*, Threading::GetCurrentProcess};

/// Put this process into a job that ends all of its children with it. A browser that is closed
/// while it starts can otherwise leave its crash reporter behind for good.
pub fn end_children_with_the_tests() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: the information has the layout that its class names. The handle stays open on
        // purpose until Windows closes it with this process.
        unsafe {
            let job = CreateJobObjectW(None, None).unwrap();
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&raw const info).cast(),
                size_of_val(&info) as u32,
            )
            .unwrap();
            AssignProcessToJobObject(job, GetCurrentProcess()).unwrap();
        }
    });
}
