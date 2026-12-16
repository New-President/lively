//! libVLC 3's D3D11 adjust filter produces green snapshots. Removing and adding
//! that filter also races its native reconfiguration. Decode the requested
//! timestamp in a temporary CPU/dummy-output player instead. It exists only
//! during this explicit request, has no audio or window, and waits on native
//! events rather than polling the wallpaper player.

use super::ffi::{self, EventData, LibVlc};
use super::{properties, text};
use lively_models::WallpaperScaler;
use std::ffi::c_void;
use std::sync::mpsc;
use std::time::{Duration, Instant};

const EVENTS: [i32; 5] = [
    ffi::EVENT_VOUT,
    ffi::EVENT_TIME_CHANGED,
    ffi::EVENT_END_REACHED,
    ffi::EVENT_ENCOUNTERED_ERROR,
    ffi::EVENT_SNAPSHOT_TAKEN,
];

unsafe extern "C" fn event(event: *const EventData, data: *mut c_void) {
    // SAFETY: libVLC supplies a valid event and the boxed sender remains alive
    // until all callbacks are detached in Snapshot::drop.
    unsafe {
        if (*event).kind != ffi::EVENT_VOUT || (*event).video_outputs > 0 {
            let _ = (&*data.cast::<mpsc::Sender<i32>>()).send((*event).kind);
        }
    }
}

struct Snapshot<'a> {
    library: &'a LibVlc,
    instance: *mut c_void,
    media: *mut c_void,
    player: *mut c_void,
    manager: *mut c_void,
    sender: Box<mpsc::Sender<i32>>,
}

impl Drop for Snapshot<'_> {
    fn drop(&mut self) {
        // SAFETY: Owns its player/media; detaching synchronizes callbacks
        // before the sender is freed. The borrowed library outlives all of it.
        unsafe {
            if !self.manager.is_null() {
                for kind in EVENTS {
                    (self.library.event_detach)(
                        self.manager,
                        kind,
                        event,
                        (&*self.sender as *const mpsc::Sender<i32>)
                            .cast_mut()
                            .cast(),
                    );
                }
            }
            if !self.player.is_null() {
                (self.library.player_stop)(self.player);
                (self.library.player_release)(self.player);
            }
            if !self.media.is_null() {
                (self.library.media_release)(self.media);
            }
            if !self.instance.is_null() {
                (self.library.release)(self.instance);
            }
        }
    }
}

pub(super) fn capture(
    library: &LibVlc,
    media_path: &str,
    live: *mut c_void,
    destination: &str,
    scaler: WallpaperScaler,
    window: (i32, i32),
) -> Result<(), String> {
    let destination = text(destination)?;
    let (sender, receiver) = mpsc::channel();
    let mut snapshot = Snapshot {
        library,
        instance: std::ptr::null_mut(),
        media: std::ptr::null_mut(),
        player: std::ptr::null_mut(),
        manager: std::ptr::null_mut(),
        sender: Box::new(sender),
    };
    // SAFETY: The live player stays alive throughout this call.
    // Every new native reference is put in the Drop guard before another call.
    unsafe {
        // libVLC 3's snapshot callback is instance-global. A separate instance
        // keeps its completion event and filename isolated from live playback.
        let options = [
            c"--no-audio",
            c"--vout=dummy",
            c"--avcodec-hw=none",
            c"--no-stats",
            c"--no-osd",
            c"--no-snapshot-preview",
            c"--no-disable-screensaver",
        ];
        let arguments: Vec<_> = options.iter().map(|option| option.as_ptr()).collect();
        snapshot.instance = (library.new)(arguments.len() as i32, arguments.as_ptr());
        if snapshot.instance.is_null() {
            return Err("cannot create the snapshot instance".into());
        }
        let path = text(media_path)?;
        snapshot.media = if media_path.contains("://") {
            (library.media_new_location)(snapshot.instance, path.as_ptr())
        } else {
            (library.media_new_path)(snapshot.instance, path.as_ptr())
        };
        if snapshot.media.is_null() {
            return Err("cannot open the snapshot media".into());
        }
        let position = (library.player_get_time)(live).max(0);
        let start = text(&format!(":start-time={:.3}", position as f64 / 1000.0))?;
        for option in [
            c":avcodec-hw=none",
            c":vout=dummy",
            c":no-audio",
            c":video-filter=",
            start.as_c_str(),
        ] {
            (library.media_add_option)(snapshot.media, option.as_ptr());
        }
        snapshot.player = (library.player_new)(snapshot.instance);
        if snapshot.player.is_null() {
            return Err("cannot create the snapshot player".into());
        }
        snapshot.manager = (library.player_event_manager)(snapshot.player);
        let data = (&*snapshot.sender as *const mpsc::Sender<i32>)
            .cast_mut()
            .cast();
        for kind in EVENTS {
            if (library.event_attach)(snapshot.manager, kind, event, data) != 0 {
                return Err("cannot subscribe to snapshot events".into());
            }
        }
        (library.player_set_media)(snapshot.player, snapshot.media);
        if (library.player_play)(snapshot.player) != 0 {
            return Err("cannot start the snapshot decoder".into());
        }
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut ready = false;
    let mut requested = false;
    loop {
        let kind = receiver
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .map_err(|_| "snapshot timed out after five seconds".to_owned())?;
        if kind == ffi::EVENT_ENCOUNTERED_ERROR {
            return Err("the snapshot decoder could not read this media".into());
        }
        if kind == ffi::EVENT_SNAPSHOT_TAKEN {
            return Ok(());
        }
        if kind == ffi::EVENT_VOUT {
            ready = true;
            if let Some(scale) = properties::scale(scaler, window) {
                let aspect = scale.aspect_ratio.as_deref().map(text).transpose()?;
                let crop = scale.crop.as_deref().map(text).transpose()?;
                // SAFETY: A live video output; optional strings outlive calls.
                unsafe {
                    (library.set_scale)(snapshot.player, scale.factor);
                    (library.set_aspect_ratio)(
                        snapshot.player,
                        aspect.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
                    );
                    (library.set_crop_geometry)(
                        snapshot.player,
                        crop.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
                    );
                }
            }
        } else if ready && !requested {
            // TimeChanged means a frame is actually running; EndReached also
            // permits the retained final frame of very short clips.
            // SAFETY: A live CPU-backed output and a null-terminated path.
            if unsafe { (library.take_snapshot)(snapshot.player, 0, destination.as_ptr(), 0, 0) }
                == 0
            {
                requested = true;
                continue;
            }
            if kind == ffi::EVENT_END_REACHED {
                return Err("no decoded frame was available".into());
            }
        }
    }
}
