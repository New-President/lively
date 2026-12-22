//! The app's own video player. Windows' media engine decodes on the graphics card and gives
//! the frames to the desktop compositor through its own swap chain, so this process does
//! nothing for each frame.

mod source;

use crate::args::NativeArgs;
use crate::window::{Event, HostWindow};
use crate::wmf::{BACKGROUND, MediaFoundation, common, console, report_load_error, scaler_of};
use crate::{geometry, ipc, launch, window};
use lively_models::{ConsoleMessageType, IpcMessage, WallpaperScaler};
use std::path::Path;
use windows::Win32::Foundation::{HMODULE, RECT};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::core::{BSTR, Interface};

#[windows_core::implement(IMFMediaEngineNotify)]
struct Notify(crate::window::Queue);

impl IMFMediaEngineNotify_Impl for Notify_Impl {
    fn EventNotify(&self, event: u32, first: usize, second: u32) -> windows::core::Result<()> {
        // The engine also reports its progress several times a second. Nobody needs that.
        if matches!(
            MF_MEDIA_ENGINE_EVENT(event as i32),
            MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA
                | MF_MEDIA_ENGINE_EVENT_FIRSTFRAMEREADY
                | MF_MEDIA_ENGINE_EVENT_FORMATCHANGE
                | MF_MEDIA_ENGINE_EVENT_ERROR
        ) {
            self.0.push(Event::Engine {
                event: event as i32,
                error: second as i32,
                kind: first as i32,
            });
        }
        Ok(())
    }
}

struct Player {
    engine: IMFMediaEngineEx,
    extension: windows_core::ComObject<source::Extension>,
    endless: std::cell::RefCell<Option<source::Endless>>,
    composition: IDCompositionDevice,
    visual: IDCompositionVisual,
    _target: IDCompositionTarget,
    _manager: IMFDXGIDeviceManager,
}

impl Drop for Player {
    fn drop(&mut self) {
        // SAFETY: stops the engine and its callbacks before the window goes.
        unsafe {
            let _ = self.engine.Shutdown();
        }
    }
}

fn device(hardware: bool) -> windows::core::Result<ID3D11Device> {
    let mut last = windows::core::Error::empty();
    for driver in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
        if !hardware && driver == D3D_DRIVER_TYPE_HARDWARE {
            continue;
        }
        let mut device = None;
        // SAFETY: only the written output is used.
        let created = unsafe {
            D3D11CreateDevice(
                None,
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )
        };
        match (created, device) {
            (Ok(()), Some(device)) => {
                // SAFETY: the engine uses the device from its own threads.
                unsafe {
                    let _ = device
                        .cast::<ID3D11Multithread>()?
                        .SetMultithreadProtected(true);
                }
                return Ok(device);
            }
            (Err(error), _) => last = error,
            _ => {}
        }
    }
    Err(last)
}

impl Player {
    fn new(host: &HostWindow, options: &NativeArgs) -> windows::core::Result<Self> {
        let device = device(true)?;
        // SAFETY: plain object creation; every interface is kept by the returned value.
        unsafe {
            let (mut token, mut manager) = (0, None);
            MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
            let manager = manager.ok_or_else(windows::core::Error::from_thread)?;
            manager.ResetDevice(&device, token)?;

            let mut attributes = None;
            MFCreateAttributes(&mut attributes, 4)?;
            let attributes = attributes.ok_or_else(windows::core::Error::from_thread)?;
            let notify: IMFMediaEngineNotify = Notify(host.queue()).into();
            attributes.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &notify)?;
            attributes.SetUINT32(
                &MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT,
                DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32,
            )?;
            let extension =
                windows_core::ComObject::new(source::Extension(std::sync::Mutex::new(None)));
            attributes.SetUnknown(
                &MF_MEDIA_ENGINE_EXTENSION,
                &extension.to_interface::<IMFMediaEngineExtension>(),
            )?;
            // Without the device the engine decodes on the processor.
            if options.hardware_decoding {
                attributes.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &manager)?;
            }
            let factory: IMFMediaEngineClassFactory =
                CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
            let engine: IMFMediaEngineEx = factory.CreateInstance(0, &attributes)?.cast()?;
            engine.EnableWindowlessSwapchainMode(true)?;
            engine.SetLoop(true)?;

            let composition: IDCompositionDevice =
                DCompositionCreateDevice(&device.cast::<IDXGIDevice>()?)?;
            let target = composition.CreateTargetForHwnd(host.hwnd(), true)?;
            let visual = composition.CreateVisual()?;
            target.SetRoot(&visual)?;
            Ok(Self {
                engine,
                extension,
                endless: Default::default(),
                composition,
                visual,
                _target: target,
                _manager: manager,
            })
        }
    }

    fn open(&self, path: &str) -> windows::core::Result<()> {
        // SAFETY: the engine keeps its own references.
        unsafe {
            if path.contains("://") {
                return self.engine.SetSource(&BSTR::from(path));
            }
            let endless = source::Endless::new(std::sync::Arc::new(source::Native::open(path)?))?;
            *self.extension.0.lock().unwrap() = Some(endless.source().clone());
            *self.endless.borrow_mut() = Some(endless);
            self.engine.SetSource(&BSTR::from("lively://file"))
        }
    }

    /// Connect the engine's swap chain, which changes with the format of the video.
    fn show(&self) -> windows::core::Result<()> {
        // SAFETY: the handle belongs to the engine; the surface holds what it needs of it.
        unsafe {
            let handle = self.engine.GetVideoSwapchainHandle()?;
            let surface = self.composition.CreateSurfaceFromHandle(handle)?;
            self.visual.SetContent(&surface)?;
            self.composition.Commit()
        }
    }

    fn place(&self, scaler: WallpaperScaler, size: (i32, i32)) -> windows::core::Result<()> {
        let (mut width, mut height, mut across, mut down) = (0, 0, 0, 0);
        // SAFETY: writable outputs, and rectangles that live through the call.
        unsafe {
            self.engine
                .GetNativeVideoSize(Some(&mut width), Some(&mut height))?;
            self.engine
                .GetVideoAspectRatio(Some(&mut across), Some(&mut down))?;
            let mut video = (width as i32, height as i32);
            // The aspect is a ratio such as 16:9; pixels need not be square.
            if across > 0 && down > 0 {
                video.0 = ((u64::from(height) * u64::from(across) + u64::from(down) / 2)
                    / u64::from(down)) as i32;
            }
            let Some(layout) = geometry::layout(scaler, video, size) else {
                return Ok(());
            };
            let (source, target) = (layout.source, layout.target);
            self.engine.UpdateVideoStream(
                Some(&MFVideoNormalizedRect {
                    left: source.x as f32 / video.0 as f32,
                    top: source.y as f32 / video.1 as f32,
                    right: (source.x + source.width) as f32 / video.0 as f32,
                    bottom: (source.y + source.height) as f32 / video.1 as f32,
                }),
                Some(&RECT {
                    left: target.x,
                    top: target.y,
                    right: target.x + target.width,
                    bottom: target.y + target.height,
                }),
                Some(&MFARGB {
                    rgbRed: BACKGROUND[0],
                    rgbGreen: BACKGROUND[1],
                    rgbBlue: BACKGROUND[2],
                    rgbAlpha: 255,
                }),
            )
        }
    }

    fn volume(&self, value: i32) -> windows::core::Result<()> {
        // SAFETY: live engine and scalar values.
        unsafe {
            self.engine.SetMuted(value <= 0)?;
            self.engine
                .SetVolume(f64::from(value.clamp(0, 100)) / 100.0)
        }
    }

    fn pause(&self, paused: bool) -> windows::core::Result<()> {
        // SAFETY: live engine.
        unsafe {
            if paused {
                self.engine.Pause()
            } else {
                self.engine.Play()
            }
        }
    }
}

/// Run the player until the core closes it. Returns the exit code.
pub fn run(options: NativeArgs) -> i32 {
    window::set_dpi_aware();
    // SAFETY: initialises COM for this thread, which lives as long as the process.
    let started = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
        .ok()
        .and_then(|()| MediaFoundation::start())
        .and_then(|platform| {
            HostWindow::composed("MediaPlayer", window::screen_size()).map(|h| (platform, h))
        });
    let (_platform, host) = match started {
        Ok(started) => started,
        Err(error) => {
            console(
                ConsoleMessageType::error,
                format!("Initialization failed: {error}"),
            );
            return launch::EXIT_FAILURE;
        }
    };
    host.show();
    ipc::send_to_parent(&ipc::hwnd(host.hwnd().0 as isize));
    host.queue().read_stdin();

    let path = Path::new(&options.path);
    let scaler = scaler_of(options.stretch);
    let mut paused = false;
    let mut announced = false;
    let mut size = host.size();
    let player = Player::new(&host, &options).and_then(|player| {
        player.volume(options.volume)?;
        player.open(&options.path)?;
        player.pause(false)?;
        Ok(player)
    });
    let player = player
        .inspect_err(|error| report_load_error(path, &error.to_string()))
        .ok();
    host.run(|event| {
        let Some(player) = player.as_ref() else {
            return common(&event);
        };
        let result = match &event {
            Event::Input(ipc::Input::Message(message)) => match message.as_ref() {
                IpcMessage::LivelySuspendCmd(_) => {
                    paused = true;
                    player.pause(true)
                }
                IpcMessage::LivelyResumeCmd(_) => {
                    paused = false;
                    player.pause(false)
                }
                IpcMessage::LivelyVolumeCmd(m) => player.volume(m.volume),
                _ => Ok(()),
            },
            Event::Resized if host.size() != size => {
                size = host.size();
                if announced {
                    player.place(scaler, size)
                } else {
                    Ok(())
                }
            }
            Event::Engine { event, error, kind } => match MF_MEDIA_ENGINE_EVENT(*event) {
                MF_MEDIA_ENGINE_EVENT_ERROR => {
                    report_load_error(path, &format!("{kind}, 0x{error:08x}"));
                    Ok(())
                }
                MF_MEDIA_ENGINE_EVENT_FIRSTFRAMEREADY if !announced => {
                    announced = true;
                    let shown = player.show().and_then(|()| player.place(scaler, size));
                    ipc::send_to_parent(&ipc::loaded(shown.is_ok()));
                    shown
                }
                MF_MEDIA_ENGINE_EVENT_FORMATCHANGE if announced => {
                    player.show().and_then(|()| player.place(scaler, size))
                }
                _ => Ok(()),
            },
            _ => Ok(()),
        };
        if let Err(error) = result {
            console(
                ConsoleMessageType::error,
                format!("Media playback failure: {error}"),
            );
        }
        common(&event)
    });
    let _ = paused;
    0
}
