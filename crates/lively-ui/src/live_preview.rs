//! A live DWM view of the core-owned window; never reparents or creates players.
use crate::UiError;
#[cfg(windows)]
mod native {
    use super::UiError;
    #[repr(C)]
    #[derive(Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[repr(C)]
    struct Properties {
        flags: u32,
        destination: Rect,
        source: Rect,
        opacity: u8,
        visible: i32,
        client_only: i32,
    }
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmRegisterThumbnail(destination: isize, source: isize, thumbnail: *mut isize) -> i32;
        fn DwmUpdateThumbnailProperties(thumbnail: isize, properties: *const Properties) -> i32;
        fn DwmUnregisterThumbnail(thumbnail: isize) -> i32;
    }
    pub struct LivePreview(isize);
    impl LivePreview {
        pub fn attach(destination: isize, source: i64) -> Result<Self, UiError> {
            let source = isize::try_from(source).map_err(|e| UiError(e.to_string()))?;
            if destination == 0 || source == 0 {
                return Err(UiError("Preview window is unavailable".into()));
            }
            let mut thumbnail = 0;
            // SAFETY: window handles originate from winit and the active core
            // preview session. DWM owns the referenced surfaces; no borrowed data.
            let result = unsafe { DwmRegisterThumbnail(destination, source, &mut thumbnail) };
            if result < 0 {
                return Err(UiError(format!(
                    "Live preview attachment failed (0x{result:08x})"
                )));
            }
            Ok(Self(thumbnail))
        }
        pub fn bounds(&self, left: i32, top: i32, width: i32, height: i32) -> Result<(), UiError> {
            let properties = Properties {
                flags: 1 | 4 | 8 | 16,
                destination: Rect {
                    left,
                    top,
                    right: left.saturating_add(width),
                    bottom: top.saturating_add(height),
                },
                source: Rect::default(),
                opacity: 255,
                visible: i32::from(width > 0 && height > 0),
                client_only: 1,
            };
            // SAFETY: thumbnail is registered for this object's lifetime and
            // properties follows DWM_THUMBNAIL_PROPERTIES' Windows ABI.
            let result = unsafe { DwmUpdateThumbnailProperties(self.0, &properties) };
            if result < 0 {
                return Err(UiError(format!(
                    "Live preview update failed (0x{result:08x})"
                )));
            }
            Ok(())
        }
    }
    impl Drop for LivePreview {
        fn drop(&mut self) {
            // SAFETY: this handle was returned by DWM and is released once.
            unsafe {
                DwmUnregisterThumbnail(self.0);
            }
        }
    }
}
#[cfg(windows)]
pub use native::LivePreview;
