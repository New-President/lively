//! The parts of Windows that every window needs, loaded beside the start of the interface.
//!
//! The first window asks for them one after the other: the accessibility service, COM's own
//! connection (for drag and drop), the taskbar, the decoder of its icon and the text services.
//! Each one loads libraries or waits for another process, together a third of the time until the
//! window is there. Here they are asked for at the same time as the core and the texts, so that
//! the window finds them ready. What fails here is asked for again by the window itself.

use std::mem::ManuallyDrop;
use windows::Win32::{
    System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoIncrementMTAUsage,
        CoInitializeEx, CoUninitialize, Marshal::CoMarshalInterThreadInterfaceInStream,
        StructuredStorage::CoGetInterfaceAndReleaseStream,
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Accessibility::{
            AutomationIdentifierType_Property, ControlType_Property_GUID, UiaLookupId,
        },
        Shell::{ITaskbarList, TaskbarList},
        TextServices::{CLSID_TF_ThreadMgr, ITfThreadMgr},
        WindowsAndMessaging::{DestroyIcon, HICON, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW},
    },
};
use windows::core::{Interface, PCWSTR};

/// Load them on threads of their own, which end by themselves.
pub fn start() {
    for (name, work) in [
        ("lively-ui-warm-uia", accessibility as fn()),
        ("lively-ui-warm-com", com),
        ("lively-ui-warm-text", || {
            icon();
            text_services();
        }),
    ] {
        // Without the thread the window does this work itself.
        let _ = std::thread::Builder::new().name(name.into()).spawn(work);
    }
}

fn accessibility() {
    // SAFETY: the identifier is a constant that outlives the call.
    unsafe {
        UiaLookupId(
            AutomationIdentifierType_Property,
            &ControlType_Property_GUID,
        )
    };
}

/// Runs `work` in a COM apartment as the window's thread has it.
fn in_apartment(work: impl FnOnce()) {
    // SAFETY: the matching `CoUninitialize` runs on this thread, after `work` has let go of its
    // objects. The kept multithreaded apartment holds COM ready until the process ends.
    unsafe {
        let _ = CoIncrementMTAUsage();
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() {
            work();
            CoUninitialize();
        }
    }
}

fn com() {
    in_apartment(|| {
        // SAFETY: plain COM calls on this thread. The last call takes the stream over, so its
        // owner here must not release it again.
        unsafe {
            if let Ok(taskbar) =
                CoCreateInstance::<_, ITaskbarList>(&TaskbarList, None, CLSCTX_INPROC_SERVER)
            {
                let _ = taskbar.HrInit();
                // Handing an object to another thread is what connects COM. Drag and drop needs that.
                if let Ok(stream) =
                    CoMarshalInterThreadInterfaceInStream(&ITaskbarList::IID, &taskbar)
                {
                    let stream = ManuallyDrop::new(stream);
                    let _: windows::core::Result<ITaskbarList> =
                        CoGetInterfaceAndReleaseStream(&*stream);
                }
            }
        }
    });
}

/// Loads what Windows decodes the compressed icon of this program with.
fn icon() {
    // SAFETY: icon 1 is a resource of this program (build.rs). It is destroyed where it was made.
    unsafe {
        if let Ok(program) = GetModuleHandleW(None)
            && let Ok(icon) = LoadImageW(
                Some(program.into()),
                PCWSTR(std::ptr::without_provenance(1)),
                IMAGE_ICON,
                32,
                32,
                LR_DEFAULTCOLOR,
            )
        {
            let _ = DestroyIcon(HICON(icon.0));
        }
    }
}

fn text_services() {
    in_apartment(|| {
        // SAFETY: plain COM calls on this thread; the manager is stopped where it was started.
        unsafe {
            if let Ok(manager) =
                CoCreateInstance::<_, ITfThreadMgr>(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER)
                && manager.Activate().is_ok()
            {
                let _ = manager.Deactivate();
            }
        }
    });
}
