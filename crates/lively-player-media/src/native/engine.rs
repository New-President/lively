//! Windows' media engine, set up for a source that is made here or for an address.

use super::source::{Endless, Extension};
use crate::window::{Event, Queue};
use std::sync::Mutex;
use windows::Win32::Foundation::E_POINTER;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R10G10B10A2_UNORM,
};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::core::{BSTR, Interface, Result};
use windows_core::ComObject;

#[windows_core::implement(IMFMediaEngineNotify)]
struct Notify {
    queue: Queue,
    sound: Option<u64>,
}

impl IMFMediaEngineNotify_Impl for Notify_Impl {
    fn EventNotify(&self, event: u32, first: usize, second: u32) -> Result<()> {
        let event = event as i32;
        // The engine reports much more than the player has use for.
        match (self.sound, MF_MEDIA_ENGINE_EVENT(event)) {
            (Some(generation), MF_MEDIA_ENGINE_EVENT_CANPLAY | MF_MEDIA_ENGINE_EVENT_ERROR) => {
                self.queue.push(Event::Sound { generation, event });
            }
            (
                None,
                MF_MEDIA_ENGINE_EVENT_FIRSTFRAMEREADY
                | MF_MEDIA_ENGINE_EVENT_FORMATCHANGE
                | MF_MEDIA_ENGINE_EVENT_SEEKED
                | MF_MEDIA_ENGINE_EVENT_ERROR,
            ) => {
                self.queue.push(Event::Engine {
                    event,
                    error: second as i32,
                    kind: first as i32,
                });
            }
            _ => {}
        }
        Ok(())
    }
}

pub enum Origin<'a> {
    Endless(&'a Endless),
    Address(&'a str),
}

/// With `fine` the picture has 10 bits instead of 8 for a colour.
/// A sound engine has no use for a graphics device and reports `Event::Sound`.
pub fn create(
    origin: &Origin,
    queue: Queue,
    sound: Option<u64>,
    manager: Option<&IMFDXGIDeviceManager>,
    fine: bool,
) -> Result<IMFMediaEngineEx> {
    // SAFETY: plain object creation; the engine keeps what it is given.
    unsafe {
        let mut attributes = None;
        MFCreateAttributes(&mut attributes, 4)?;
        let attributes = attributes.ok_or(E_POINTER)?;
        let notify: IMFMediaEngineNotify = Notify { queue, sound }.into();
        attributes.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &notify)?;
        if sound.is_none() {
            let format = if fine {
                DXGI_FORMAT_R10G10B10A2_UNORM
            } else {
                DXGI_FORMAT_B8G8R8A8_UNORM
            };
            attributes.SetUINT32(&MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, format.0 as u32)?;
        }
        if let Origin::Endless(endless) = origin {
            let extension = ComObject::new(Extension(Mutex::new(Some(endless.source().clone()))));
            attributes.SetUnknown(
                &MF_MEDIA_ENGINE_EXTENSION,
                &extension.to_interface::<IMFMediaEngineExtension>(),
            )?;
        }
        if let Some(manager) = manager {
            attributes.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, manager)?;
        }
        let factory: IMFMediaEngineClassFactory =
            CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
        let flags = if sound.is_some() {
            MF_MEDIA_ENGINE_AUDIOONLY.0 as u32
        } else {
            0
        };
        let engine: IMFMediaEngineEx = factory.CreateInstance(flags, &attributes)?.cast()?;
        if sound.is_none() {
            engine.EnableWindowlessSwapchainMode(true)?;
        }
        engine.EnableTimeUpdateTimer(false)?;
        engine.SetLoop(true)?;
        engine.SetPreload(MF_MEDIA_ENGINE_PRELOAD_AUTOMATIC)?;
        engine.SetSource(&BSTR::from(match origin {
            Origin::Endless(_) => "lively://file",
            Origin::Address(address) => address,
        }))?;
        Ok(engine)
    }
}
