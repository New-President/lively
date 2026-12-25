//! Media Foundation's native renderer owns scheduling/decoding. A separate
//! child HWND supplies the destination rectangle, including its offset; EVR's
//! aspect mode is disabled because `geometry::layout` already did that work.

use super::{BACKGROUND, MediaFoundation, common, console, report_load_error, scaler_of};
use crate::args::WmfArgs;
use crate::window::{Event, HostWindow, Queue};
use crate::{geometry, ipc};
use lively_models::{ConsoleMessageType, IpcMessage, WallpaperScaler};
use std::path::Path;
use std::time::Duration;
use windows::Win32::Foundation::{COLORREF, SIZE};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::UI::WindowsAndMessaging::{HWND_BOTTOM, SWP_NOACTIVATE, SetWindowPos};
use windows::core::{HRESULT, HSTRING, PCWSTR};

#[windows_core::implement(IMFPMediaPlayerCallback)]
struct Notify(Queue);

impl IMFPMediaPlayerCallback_Impl for Notify_Impl {
    fn OnMediaPlayerEvent(&self, header: *const MFP_EVENT_HEADER) {
        // SAFETY: MFPlay owns this callback header until this method returns.
        let header = unsafe { &*header };
        // Ignore native progress/internal MF notifications: no subscriber
        // consumes them, and they must not wake the Rust window loop.
        if header.hrEvent.is_err()
            || matches!(
                header.eEventType,
                MFP_EVENT_TYPE_MEDIAITEM_SET | MFP_EVENT_TYPE_PLAY | MFP_EVENT_TYPE_PLAYBACK_ENDED
            )
        {
            self.0.push(Event::MfPlay {
                event: header.eEventType.0,
                result: header.hrEvent.0,
            });
        }
    }
}

struct Player {
    player: IMFPMediaPlayer,
    surface: HostWindow,
}

impl Drop for Player {
    fn drop(&mut self) {
        // SAFETY: Stops native scheduling/callbacks before the window is freed.
        unsafe {
            let _ = self.player.Shutdown();
        }
    }
}

impl Player {
    fn new(host: &HostWindow) -> windows::core::Result<Self> {
        let surface = HostWindow::child(host, BACKGROUND)?;
        let notify: IMFPMediaPlayerCallback = Notify(host.queue()).into();
        let mut player = None;
        // SAFETY: The window outlives the player, and MFPlay retains callback.
        unsafe {
            MFPCreateMediaPlayer(
                PCWSTR::null(),
                false,
                MFP_OPTION_FREE_THREADED_CALLBACK,
                &notify,
                Some(surface.hwnd()),
                Some(&mut player),
            )?;
        }
        let player = player.ok_or_else(windows::core::Error::from_thread)?;
        let repaint = player.clone();
        surface.set_painter(Box::new(move |_, _, _| {
            // SAFETY: The cloned interface remains live until this painter drops.
            unsafe {
                let _ = repaint.UpdateVideo();
            }
        }));
        Ok(Self { player, surface })
    }

    fn open(&self, path: &str) -> windows::core::Result<()> {
        let mut item = None;
        // SAFETY: Synchronous creation retains neither the stack output nor
        // path. Byte streams preserve literal '#' and '%' in local filenames.
        unsafe {
            if path.contains("://") {
                self.player.CreateMediaItemFromURL(
                    &HSTRING::from(path),
                    true,
                    0,
                    Some(&mut item),
                )?;
            } else {
                let stream = MFCreateFile(
                    MF_ACCESSMODE_READ,
                    MF_OPENMODE_FAIL_IF_NOT_EXIST,
                    MF_FILEFLAGS_NONE,
                    &HSTRING::from(path),
                )?;
                self.player
                    .CreateMediaItemFromObject(&stream, true, 0, Some(&mut item))?;
            }
            let item = item.ok_or_else(windows::core::Error::from_thread)?;
            let (mut video, mut selected) = (windows::core::BOOL(0), windows::core::BOOL(0));
            item.HasVideo(Some(&mut video), Some(&mut selected))?;
            if !video.as_bool() {
                return Err(windows::core::Error::from_hresult(MF_E_INVALIDMEDIATYPE));
            }
            self.player.SetMediaItem(&item)
        }
    }

    fn place(&self, scaler: WallpaperScaler, size: (i32, i32)) -> windows::core::Result<()> {
        let mut native = SIZE::default();
        let mut aspect = SIZE::default();
        // SAFETY: Writable size outputs and live player/window; geometry only
        // emits positive rectangles contained in the source and parent.
        unsafe {
            self.player
                .GetNativeVideoSize(Some(&mut native), Some(&mut aspect))?;
            // MFPlay returns the display aspect as a ratio (for example 4:3),
            // not a pixel size. Keep native height for `Stretch::None` and
            // cropping precision, correcting its width for nonsquare pixels.
            let display = if aspect.cx > 0 && aspect.cy > 0 {
                (
                    ((i64::from(native.cy) * i64::from(aspect.cx) + i64::from(aspect.cy) / 2)
                        / i64::from(aspect.cy)) as i32,
                    native.cy,
                )
            } else {
                (native.cx, native.cy)
            };
            let Some(layout) = geometry::layout(scaler, display, size) else {
                return Ok(());
            };
            let source = layout.source;
            let target = layout.target;
            let source = MFVideoNormalizedRect {
                left: source.x as f32 / display.0 as f32,
                top: source.y as f32 / display.1 as f32,
                right: (source.x + source.width) as f32 / display.0 as f32,
                bottom: (source.y + source.height) as f32 / display.1 as f32,
            };
            SetWindowPos(
                self.surface.hwnd(),
                Some(HWND_BOTTOM),
                target.x,
                target.y,
                target.width,
                target.height,
                SWP_NOACTIVATE,
            )?;
            self.player
                .SetAspectRatioMode(MFVideoARMode_None.0 as u32)?;
            self.player.SetVideoSourceRect(&source)?;
            self.player.SetBorderColor(COLORREF(0x002b2b2b))?;
            // MEDIAITEM_SET arrives before playback starts. EVR has no frame
            // to repaint in that state; a premature UpdateVideo can reject the
            // request and must not prevent the subsequent Play call.
            if matches!(
                self.player.GetState()?,
                MFP_MEDIAPLAYER_STATE_PLAYING | MFP_MEDIAPLAYER_STATE_PAUSED
            ) {
                self.player.UpdateVideo()
            } else {
                Ok(())
            }
        }
    }

    fn volume(&self, value: i32) -> windows::core::Result<()> {
        // SAFETY: Live player and scalar values in the documented ranges.
        unsafe {
            self.player.SetVolume(value.clamp(0, 100) as f32 / 100.0)?;
            self.player.SetMute(value <= 0)
        }
    }

    /// Play again where another copy is that went on for `behind` meanwhile.
    fn resume(&self, behind: Duration) -> windows::core::Result<()> {
        // SAFETY: Live player; every PROPVARIANT holds a scalar in 100ns.
        unsafe {
            if !behind.is_zero() {
                let position = self.player.GetPosition(&MFP_POSITIONTYPE_100NS)?;
                let length = self.player.GetDuration(&MFP_POSITIONTYPE_100NS)?;
                let target = ipc::later(
                    i64::try_from(&position)? as f64,
                    behind.as_secs_f64() * 1e7,
                    f64::from(self.player.GetRate()?),
                    i64::try_from(&length)? as f64,
                );
                if let Some(target) = target {
                    self.player
                        .SetPosition(&MFP_POSITIONTYPE_100NS, &PROPVARIANT::from(target as i64))?;
                }
            }
            self.player.Play()
        }
    }

    fn restart(&self) -> windows::core::Result<()> {
        // SAFETY: Live player; PROPVARIANT owns a scalar 100ns position.
        unsafe {
            self.player
                .SetPosition(&MFP_POSITIONTYPE_100NS, &PROPVARIANT::from(0_i64))?;
            self.player.Play()
        }
    }
}

pub(super) fn run_video(host: &HostWindow, options: &WmfArgs) {
    let path = Path::new(&options.path);
    let started = MediaFoundation::start()
        .and_then(|platform| Player::new(host).map(|player| (platform, player)));
    let (_platform, player) = match started {
        Ok(started) => started,
        Err(error) => {
            console(
                ConsoleMessageType::error,
                format!("Initialization failed: {error}"),
            );
            ipc::send_to_parent(&ipc::loaded(false));
            host.run(|e| common(&e));
            return;
        }
    };
    let configured = player
        .volume(options.volume)
        .and_then(|()| player.open(&options.path));
    let mut failed = false;
    if let Err(error) = configured {
        report_load_error(path, &error.to_string());
        failed = true;
    }
    let mut announced = false;
    let mut ready = false;
    let mut paused = false;
    let scaler = scaler_of(options.stretch);
    host.run(|event| {
        let result = match &event {
            Event::Input(ipc::Input::Message(message)) => match message.as_ref() {
                IpcMessage::LivelySuspendCmd(_) => {
                    paused = true;
                    if ready {
                        // SAFETY: A live player with its media item set.
                        unsafe { player.player.Pause() }
                    } else {
                        Ok(())
                    }
                }
                IpcMessage::LivelyResumeCmd(m) => {
                    paused = false;
                    if ready {
                        player.resume(ipc::behind(m))
                    } else {
                        Ok(())
                    }
                }
                IpcMessage::LivelyVolumeCmd(m) => player.volume(m.volume),
                _ => Ok(()),
            },
            Event::Resized if ready => player.place(scaler, host.size()),
            Event::MfPlay { result, .. } if HRESULT(*result).is_err() => {
                if !failed {
                    failed = true;
                    report_load_error(
                        path,
                        &windows::core::Error::from_hresult(HRESULT(*result)).to_string(),
                    );
                }
                Ok(())
            }
            Event::MfPlay { event, .. } => match MFP_EVENT_TYPE(*event) {
                MFP_EVENT_TYPE_MEDIAITEM_SET if !failed => {
                    ready = true;
                    player.place(scaler, host.size()).and_then(|()| {
                        if paused {
                            Ok(())
                        } else {
                            // SAFETY: A live player with its media item set.
                            unsafe { player.player.Play() }
                        }
                    })
                }
                MFP_EVENT_TYPE_PLAY if !failed => {
                    if !announced {
                        announced = true;
                        ipc::send_to_parent(&ipc::loaded(true));
                    }
                    Ok(())
                }
                MFP_EVENT_TYPE_PLAYBACK_ENDED if !failed && !paused => {
                    if options.verbose_log {
                        console(ConsoleMessageType::log, "Loop");
                    }
                    player.restart()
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_and_zero_volume_mute_reach_native_player_state() {
        struct Apartment;
        impl Drop for Apartment {
            fn drop(&mut self) {
                // SAFETY: Balances initialization on this test's thread.
                unsafe {
                    windows::Win32::System::Com::CoUninitialize();
                }
            }
        }
        // SAFETY: Initializes only this test's COM apartment.
        unsafe {
            windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_MULTITHREADED,
            )
            .ok()
            .unwrap();
        }
        let _apartment = Apartment;
        let _platform = MediaFoundation::start().unwrap();
        let host = HostWindow::new("Native volume test", (32, 32), BACKGROUND).unwrap();
        let player = Player::new(&host).unwrap();
        for (input, expected_volume, expected_mute) in [
            (35, 0.35, false),
            (0, 0.0, true),
            (200, 1.0, false),
            (-10, 0.0, true),
        ] {
            player.volume(input).unwrap();
            // SAFETY: Read-only queries on this test's owned native player.
            unsafe {
                assert!((player.player.GetVolume().unwrap() - expected_volume).abs() < 0.0001);
                assert_eq!(player.player.GetMute().unwrap().as_bool(), expected_mute);
            }
        }
    }
}
