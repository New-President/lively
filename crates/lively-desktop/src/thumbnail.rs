//! Owned DWM thumbnail; source and destination HWND ownership stays with the core.
use windows::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Dwm::*,
};
pub struct Thumbnail(isize);
impl Thumbnail {
    pub fn register(source: HWND, destination: HWND) -> windows::core::Result<Self> {
        // SAFETY: DWM validates both borrowed window handles and creates a registration.
        Ok(Self(unsafe { DwmRegisterThumbnail(destination, source)? }))
    }
    pub fn update(
        &self,
        source: RECT,
        destination: RECT,
        visible: bool,
    ) -> windows::core::Result<()> {
        let properties = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION
                | DWM_TNP_RECTSOURCE
                | DWM_TNP_VISIBLE
                | DWM_TNP_OPACITY
                | DWM_TNP_SOURCECLIENTAREAONLY,
            rcDestination: destination,
            rcSource: source,
            opacity: 255,
            fVisible: visible.into(),
            fSourceClientAreaOnly: false.into(),
        };
        // SAFETY: self owns the registration and properties is a correctly sized struct.
        unsafe { DwmUpdateThumbnailProperties(self.0, &properties) }
    }
}
impl Drop for Thumbnail {
    fn drop(&mut self) {
        // SAFETY: This exclusively owned DWM registration is unregistered exactly once.
        unsafe {
            let _ = DwmUnregisterThumbnail(self.0);
        }
    }
}
