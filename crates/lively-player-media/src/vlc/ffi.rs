//! The part of the libVLC 3 C API the player uses, resolved at run time.

use std::ffi::{c_char, c_float, c_int, c_void};
use std::path::Path;
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_PIN, GetModuleHandleExW, GetProcAddress,
    LOAD_LIBRARY_SEARCH_SYSTEM32, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW,
};
use windows::core::{HSTRING, PCSTR, w};

/// Keep `d3d11.dll` mapped until the process ends.
///
/// Workaround for libVLC 3.0.21: with hardware decoding, closing the video
/// output frees `d3d11.dll` while its D3D11 `adjust` filter still holds video
/// processor views. The filter's later `Release` calls go through a method
/// table that is no longer mapped, and the process dies with 0xC0000005 inside
/// `libvlc_media_player_stop`. Pinning the module changes nothing about how
/// libVLC decodes or draws.
fn pin_direct3d11() -> Result<(), String> {
    let failed = |e: windows::core::Error| format!("cannot keep d3d11.dll loaded: {e}");
    let mut pinned = Default::default();
    // SAFETY: Loads the system's own DLL by name, then marks that module so
    // no later FreeLibrary can unmap it. `pinned` is a writable output.
    unsafe {
        LoadLibraryExW(w!("d3d11.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).map_err(failed)?;
        GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_PIN, w!("d3d11.dll"), &mut pinned)
            .map_err(failed)
    }
}

struct Module(windows::Win32::Foundation::HMODULE);

impl Drop for Module {
    fn drop(&mut self) {
        // SAFETY: Owns one LoadLibraryExW reference, released after all players.
        unsafe {
            let _ = windows::Win32::Foundation::FreeLibrary(self.0);
        }
    }
}

/// `libvlc_MediaPlayerPlaying`.
pub const EVENT_PLAYING: c_int = 260;
/// `libvlc_MediaPlayerEndReached`.
pub const EVENT_END_REACHED: c_int = 265;
/// `libvlc_MediaPlayerEncounteredError`.
pub const EVENT_ENCOUNTERED_ERROR: c_int = 266;
/// `libvlc_MediaPlayerVout`.
pub const EVENT_VOUT: c_int = 274;
/// `libvlc_MediaPlayerTimeChanged`.
pub const EVENT_TIME_CHANGED: c_int = 267;
/// `libvlc_MediaPlayerSnapshotTaken`.
pub const EVENT_SNAPSHOT_TAKEN: c_int = 272;

/// Leading fields of `libvlc_event_t`; nothing else is read.
#[repr(C)]
pub struct EventData {
    /// `libvlc_event_e`.
    pub kind: c_int,
    /// Object that emitted the event. The payload follows it in libvlc_event_t.
    pub object: *mut c_void,
    /// The leading payload field for `libvlc_MediaPlayerVout`.
    pub video_outputs: c_int,
}

/// `libvlc_callback_t`.
pub type Callback = unsafe extern "C" fn(*const EventData, *mut c_void);

macro_rules! library {
    ($($field:ident = $symbol:ident($($argument:ty),*) $(-> $result:ty)?;)*) => {
        /// Entry points of a loaded `libvlc.dll`.
        pub struct LibVlc {
            _module: Module,
            $(
                #[doc = concat!("`", stringify!($symbol), "`.")]
                pub $field: unsafe extern "C" fn($($argument),*) $(-> $result)?,
            )*
        }

        impl LibVlc {
            /// Load `libvlc.dll` from `directory`, keeping it loaded until Drop.
            pub fn load(directory: &Path) -> Result<Self, String> {
                pin_direct3d11()?;
                let file = std::path::absolute(directory.join("libvlc.dll"))
                    .map_err(|e| format!("invalid libVLC directory: {e}"))?;
                // SAFETY: Loads the DLL the user installed as the libVLC plugin;
                // the altered search path finds libvlccore.dll beside it.
                let module = unsafe {
                    LoadLibraryExW(
                        &HSTRING::from(file.as_os_str()),
                        None,
                        LOAD_WITH_ALTERED_SEARCH_PATH,
                    )
                }
                .map_err(|e| format!("cannot load {}: {e}", file.display()))?;
                let module_owner = Module(module);
                Ok(Self {
                    _module: module_owner,
                    $($field: {
                        let name = concat!(stringify!($symbol), "\0");
                        // SAFETY: `name` is null terminated and `module` is loaded.
                        let address = unsafe { GetProcAddress(module, PCSTR(name.as_ptr())) }
                            .ok_or_else(|| {
                                format!("{} has no {}", file.display(), stringify!($symbol))
                            })?;
                        // SAFETY: The signature is the one libVLC 3 declares
                        // for this export.
                        unsafe {
                            std::mem::transmute::<
                                unsafe extern "system" fn() -> isize,
                                unsafe extern "C" fn($($argument),*) $(-> $result)?,
                            >(address)
                        }
                    },)*
                })
            }
        }
    };
}

library! {
    error_message = libvlc_errmsg() -> *const c_char;
    new = libvlc_new(c_int, *const *const c_char) -> *mut c_void;
    release = libvlc_release(*mut c_void);
    media_new_path = libvlc_media_new_path(*mut c_void, *const c_char) -> *mut c_void;
    media_new_location = libvlc_media_new_location(*mut c_void, *const c_char) -> *mut c_void;
    media_add_option = libvlc_media_add_option(*mut c_void, *const c_char);
    media_release = libvlc_media_release(*mut c_void);
    player_new = libvlc_media_player_new(*mut c_void) -> *mut c_void;
    player_release = libvlc_media_player_release(*mut c_void);
    player_set_media = libvlc_media_player_set_media(*mut c_void, *mut c_void);
    player_set_hwnd = libvlc_media_player_set_hwnd(*mut c_void, *mut c_void);
    player_play = libvlc_media_player_play(*mut c_void) -> c_int;
    player_set_pause = libvlc_media_player_set_pause(*mut c_void, c_int);
    player_stop = libvlc_media_player_stop(*mut c_void);
    player_set_position = libvlc_media_player_set_position(*mut c_void, c_float);
    player_get_time = libvlc_media_player_get_time(*mut c_void) -> i64;
    player_get_length = libvlc_media_player_get_length(*mut c_void) -> i64;
    player_get_rate = libvlc_media_player_get_rate(*mut c_void) -> c_float;
    player_set_rate = libvlc_media_player_set_rate(*mut c_void, c_float) -> c_int;
    player_event_manager = libvlc_media_player_event_manager(*mut c_void) -> *mut c_void;
    event_attach = libvlc_event_attach(*mut c_void, c_int, Callback, *mut c_void) -> c_int;
    event_detach = libvlc_event_detach(*mut c_void, c_int, Callback, *mut c_void);
    audio_set_volume = libvlc_audio_set_volume(*mut c_void, c_int) -> c_int;
    audio_set_mute = libvlc_audio_set_mute(*mut c_void, c_int);
    set_key_input = libvlc_video_set_key_input(*mut c_void, u32);
    set_mouse_input = libvlc_video_set_mouse_input(*mut c_void, u32);
    set_adjust_int = libvlc_video_set_adjust_int(*mut c_void, u32, c_int);
    set_adjust_float = libvlc_video_set_adjust_float(*mut c_void, u32, c_float);
    set_scale = libvlc_video_set_scale(*mut c_void, c_float);
    set_aspect_ratio = libvlc_video_set_aspect_ratio(*mut c_void, *const c_char);
    set_crop_geometry = libvlc_video_set_crop_geometry(*mut c_void, *const c_char);
    take_snapshot = libvlc_video_take_snapshot(*mut c_void, u32, *const c_char, u32, u32) -> c_int;
}
