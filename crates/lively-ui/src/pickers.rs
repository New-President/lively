//! Native dialogs run only after an explicit UI action, on their own thread.
use crate::UiError;
use std::path::PathBuf;

/// Event-driven serialization for native dialogs. Finishing or cancelling the active
/// dialog hands its slot directly to the oldest waiting request.
pub struct DialogQueue<T> {
    active: bool,
    waiting: std::collections::VecDeque<T>,
}

impl<T> Default for DialogQueue<T> {
    fn default() -> Self {
        Self {
            active: false,
            waiting: Default::default(),
        }
    }
}

impl<T> DialogQueue<T> {
    pub fn request(&mut self, request: T) -> Option<T> {
        if self.active {
            self.waiting.push_back(request);
            None
        } else {
            self.active = true;
            Some(request)
        }
    }

    pub fn complete(&mut self) -> Option<T> {
        let next = self.waiting.pop_front();
        self.active = next.is_some();
        next
    }
}

pub fn decode_file_selection(buffer: &[u16]) -> Vec<PathBuf> {
    let fields: Vec<_> = buffer
        .split(|unit| *unit == 0)
        .take_while(|part| !part.is_empty())
        .map(String::from_utf16_lossy)
        .collect();
    match fields.as_slice() {
        [] => Vec::new(),
        [file] => vec![file.into()],
        [directory, files @ ..] => files
            .iter()
            .map(|file| PathBuf::from(directory).join(file))
            .collect(),
    }
}

pub const PICTURE_FILTER: (&str, &str) = (
    "Pictures",
    "*.jpg;*.jpeg;*.png;*.bmp;*.tif;*.tiff;*.webp;*.jfif",
);
pub const WALLPAPER_FILTERS: &[(&str, &str)] = &[
    ("All files", "*.*"),
    (
        "Video",
        "*.wmv;*.avi;*.flv;*.m4v;*.mkv;*.mov;*.mp4;*.mp4v;*.mpeg4;*.mpg;*.webm;*.ogm;*.ogv;*.ogx",
    ),
    PICTURE_FILTER,
    ("GIF", "*.gif"),
    ("HTML", "*.html"),
    ("Applications", "*.exe"),
    ("Lively Wallpaper", "*.zip"),
];

pub fn file_filter_buffer(filters: &[(&str, &str)]) -> Vec<u16> {
    let mut buffer = Vec::new();
    for (label, pattern) in filters {
        buffer.extend(label.encode_utf16().chain(Some(0)));
        buffer.extend(pattern.encode_utf16().chain(Some(0)));
    }
    buffer.push(0);
    buffer
}

#[cfg(not(windows))]
pub fn files_with_filters(_: isize, _: bool, _: &[(&str, &str)]) -> Result<Vec<PathBuf>, UiError> {
    Err(UiError("Native file dialogs require Windows".into()))
}

#[cfg(windows)]
pub fn files(owner: isize, multiple: bool, filter: &str) -> Result<Vec<PathBuf>, UiError> {
    let pattern = filter.replace('|', ";");
    files_with_filters(
        owner,
        multiple,
        &[("Supported files", &pattern), ("All files", "*.*")],
    )
}

#[cfg(windows)]
pub fn files_with_filters(
    owner: isize,
    multiple: bool,
    filters: &[(&str, &str)],
) -> Result<Vec<PathBuf>, UiError> {
    use windows::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
    };
    use windows::{
        Win32::{Foundation::HWND, UI::Controls::Dialogs::*},
        core::{PCWSTR, PWSTR},
    };
    // SAFETY: this dialog runs on a dedicated thread and initializes its own
    // apartment. Every successful initialization is balanced by Apartment::drop.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }
        .ok()
        .map_err(|error| UiError(error.to_string()))?;
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: this guard stays on the same thread as successful CoInitializeEx.
            unsafe {
                CoUninitialize();
            }
        }
    }
    let _apartment = Apartment;
    let filter = file_filter_buffer(filters);
    let mut buffer = vec![0u16; 65536];
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: HWND(owner as *mut _),
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(buffer.as_mut_ptr()),
        nMaxFile: buffer.len() as u32,
        Flags: OFN_EXPLORER
            | OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_HIDEREADONLY,
        ..Default::default()
    };
    if multiple {
        dialog.Flags |= OFN_ALLOWMULTISELECT;
    }
    // SAFETY: all UTF-16 input/output buffers outlive the synchronous OS dialog;
    // hwndOwner is borrowed from this process's live Slint window.
    if unsafe { GetOpenFileNameW(&mut dialog) }.as_bool() {
        return Ok(decode_file_selection(&buffer));
    }
    // SAFETY: thread-local dialog error query requires no handles or pointers.
    let error = unsafe { CommDlgExtendedError() }.0;
    if error == 0 {
        Ok(Vec::new())
    } else {
        Err(UiError(format!("File picker failed: 0x{error:08x}")))
    }
}

/// Ask where to save `suggested`; `None` when cancelled.
#[cfg(windows)]
pub fn save(owner: isize, suggested: &str, extension: &str) -> Result<Option<PathBuf>, UiError> {
    use windows::{
        Win32::{Foundation::HWND, UI::Controls::Dialogs::*},
        core::{PCWSTR, PWSTR},
    };
    let filter: Vec<u16> = format!("*.{extension}\0*.{extension}\0\0")
        .encode_utf16()
        .collect();
    let default: Vec<u16> = format!("{extension}\0").encode_utf16().collect();
    let mut buffer = vec![0u16; 32768];
    for (slot, unit) in buffer.iter_mut().zip(suggested.encode_utf16().take(32767)) {
        *slot = unit;
    }
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: HWND(owner as *mut _),
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrDefExt: PCWSTR(default.as_ptr()),
        lpstrFile: PWSTR(buffer.as_mut_ptr()),
        nMaxFile: buffer.len() as u32,
        Flags: OFN_EXPLORER | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_OVERWRITEPROMPT,
        ..Default::default()
    };
    // SAFETY: every buffer outlives the modal call; the owner is a live window.
    if unsafe { GetSaveFileNameW(&mut dialog) }.as_bool() {
        return Ok(decode_file_selection(&buffer).into_iter().next());
    }
    // SAFETY: thread-local error query without pointers.
    let error = unsafe { CommDlgExtendedError() }.0;
    if error == 0 {
        Ok(None)
    } else {
        Err(UiError(format!("Save dialog failed: 0x{error:08x}")))
    }
}

/// Choose a folder; `None` when cancelled.
#[cfg(windows)]
pub fn folder(owner: isize) -> Result<Option<PathBuf>, UiError> {
    use windows::Win32::{
        Foundation::{ERROR_CANCELLED, HWND},
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
            CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
        },
        UI::Shell::{
            FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog,
            SIGDN_FILESYSPATH,
        },
    };
    let fail = |e: windows::core::Error| UiError(e.to_string());
    // SAFETY: a dedicated dialog thread; balanced by Apartment::drop.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }
        .ok()
        .map_err(fail)?;
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: same thread as the successful CoInitializeEx.
            unsafe { CoUninitialize() }
        }
    }
    let _apartment = Apartment;
    // SAFETY: interfaces stay on this thread and are released before the
    // apartment; the returned string is freed with the task allocator.
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).map_err(fail)?;
        let options = dialog.GetOptions().map_err(fail)?;
        dialog
            .SetOptions(options | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)
            .map_err(fail)?;
        if let Err(error) = dialog.Show(Some(HWND(owner as *mut _))) {
            return if error.code() == ERROR_CANCELLED.to_hresult() {
                Ok(None)
            } else {
                Err(fail(error))
            };
        }
        let name = dialog
            .GetResult()
            .and_then(|item| item.GetDisplayName(SIGDN_FILESYSPATH))
            .map_err(fail)?;
        let path = name.to_string();
        CoTaskMemFree(Some(name.0.cast()));
        Ok(Some(path.map_err(|e| UiError(e.to_string()))?.into()))
    }
}

#[cfg(not(windows))]
pub fn save(_: isize, _: &str, _: &str) -> Result<Option<PathBuf>, UiError> {
    Err(UiError("The native save dialog requires Windows".into()))
}
#[cfg(not(windows))]
pub fn folder(_: isize) -> Result<Option<PathBuf>, UiError> {
    Err(UiError("The native folder picker requires Windows".into()))
}

#[cfg(windows)]
pub fn color(owner: isize, initial: &str) -> Result<Option<String>, UiError> {
    use windows::Win32::{
        Foundation::{COLORREF, HWND},
        UI::Controls::Dialogs::*,
    };
    let rgb = u32::from_str_radix(initial.trim_start_matches('#'), 16).unwrap_or(0xffffff);
    let mut custom = [COLORREF(0xffffff); 16];
    let mut dialog = CHOOSECOLORW {
        lStructSize: std::mem::size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: HWND(owner as *mut _),
        rgbResult: COLORREF(((rgb >> 16) & 255) | (rgb & 0xff00) | ((rgb & 255) << 16)),
        lpCustColors: custom.as_mut_ptr(),
        Flags: CC_FULLOPEN | CC_RGBINIT,
        ..Default::default()
    };
    // SAFETY: the custom-color buffer and dialog remain valid until the modal
    // call returns; the owner is a borrowed, live window owned by this process.
    if unsafe { ChooseColorW(&mut dialog) }.as_bool() {
        let bgr = dialog.rgbResult.0;
        return Ok(Some(format!(
            "#{:02X}{:02X}{:02X}",
            bgr & 255,
            (bgr >> 8) & 255,
            (bgr >> 16) & 255
        )));
    }
    // SAFETY: this error query takes no pointers and uses the current thread.
    let error = unsafe { CommDlgExtendedError() }.0;
    if error == 0 {
        Ok(None)
    } else {
        Err(UiError(format!("Color picker failed: 0x{error:08x}")))
    }
}

#[cfg(not(windows))]
pub fn files(_: isize, _: bool, _: &str) -> Result<Vec<PathBuf>, UiError> {
    Err(UiError("The native file picker requires Windows".into()))
}
#[cfg(not(windows))]
pub fn color(_: isize, _: &str) -> Result<Option<String>, UiError> {
    Err(UiError("The native color picker requires Windows".into()))
}
