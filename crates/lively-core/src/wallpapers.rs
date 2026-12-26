//! Main-thread wallpaper state and DesktopLayer orchestration.
use crate::plugins::Backend;
use clap::Parser;
use lively_common::factories::WallpaperLibraryFactory;
use lively_desktop::contract::*;
use lively_models::*;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use tokio::sync::mpsc::UnboundedSender;
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

pub struct Running {
    pub backend: Backend,
    pub pid: Option<u32>,
    pub volume: i32,
    pub id: WallpaperId,
    pub model: LibraryModel,
    pub display: DisplayMonitor,
    pub property: String,
    pub ready: bool,
    /// A wallpaper that had loaded lost its player, upstream's `IsExited`.
    pub(crate) exited: bool,
    pub paused: bool,
    /// What [`Together`] showed when this copy was paused.
    pub(crate) paused_at: Option<Duration>,
    pub hardware: bool,
    pub audio: bool,
    pub now_playing: bool,
    pub window: Option<HWND>,
    /// A secondary instance in duplicate mode stays silent.
    pub muted: bool,
    /// Where input is posted, found once per window; see [`input_window`].
    pub input: std::cell::Cell<InputTarget>,
    /// What a web view was created with; `None` for any other player.
    pub(crate) created: Option<CreatedView>,
    /// Shared native player actor id when multiple duplicate displays share one decoder.
    pub(crate) shared_actor: Option<String>,
    /// Output window index (0-based) within a shared multi-output native player.
    pub(crate) output_index: Option<usize>,
}

impl Running {
    pub(crate) fn actor_id<'a>(&'a self, own_id: &'a str) -> &'a str {
        self.shared_actor.as_deref().unwrap_or(own_id)
    }
}

/// The size a web view was created at and whether moving it can change the page's scale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CreatedView {
    size: (i32, i32),
    /// An explicit scale, or one display only: no monitor change can rescale the page.
    fixed_scale: bool,
}
impl CreatedView {
    /// DESK-20: attaching resizes a view that was created elsewhere. One that already has its
    /// size, and a scale that cannot change, loads its page once and needs no reload.
    fn survives_attach(self, now: Option<(i32, i32)>) -> bool {
        self.fixed_scale && now == Some(self.size)
    }
}
fn client_size(window: HWND) -> Option<(i32, i32)> {
    let mut rect = windows::Win32::Foundation::RECT::default();
    // SAFETY: a read-only query with a writable rectangle; a stale handle only fails.
    unsafe { GetClientRect(window, &mut rect) }.ok()?;
    Some((rect.right - rect.left, rect.bottom - rect.top))
}

#[derive(Clone, Copy, Default)]
pub struct InputTarget {
    window: Option<HWND>,
    /// Lookups that found nothing, so a page that never gets one is not searched for ever.
    misses: u8,
}

/// Lookups allowed to find no input window before the player window itself is used.
const INPUT_LOOKUPS: u8 = 20;

/// `WebWebView2`: the input window is `Chrome_WidgetWin_1` below `Chrome_WidgetWin_0` below the
/// player window.
fn widget_window(window: HWND) -> Option<HWND> {
    use windows::{Win32::UI::WindowsAndMessaging::FindWindowExW, core::w};
    // SAFETY: read-only lookups of child windows; a stale handle only finds nothing.
    unsafe {
        let outer = FindWindowExW(Some(window), None, w!("Chrome_WidgetWin_0"), None).ok()?;
        FindWindowExW(Some(outer), None, w!("Chrome_WidgetWin_1"), None).ok()
    }
}

/// The window input is posted to. It is looked up when the wallpaper first needs it and again
/// only when that window is gone, not for every mouse move.
fn input_window(
    backend: Backend,
    window: HWND,
    cache: &std::cell::Cell<InputTarget>,
    find: impl Fn(HWND) -> Option<HWND>,
    alive: impl Fn(HWND) -> bool,
) -> HWND {
    let mut target = cache.get();
    if let Some(found) = target.window.filter(|found| alive(*found)) {
        return found;
    }
    if target.window.is_some() {
        target = InputTarget::default();
    }
    if target.misses >= INPUT_LOOKUPS {
        return window;
    }
    let found = match backend {
        Backend::Web => find(window),
        _ => lively_common::platform::last_child_window(window),
    };
    match found {
        Some(found) => {
            cache.set(InputTarget {
                window: Some(found),
                misses: 0,
            });
            found
        }
        None => {
            cache.set(InputTarget {
                window: None,
                misses: target.misses + 1,
            });
            window
        }
    }
}
impl Running {
    fn category(&self) -> WallpaperType {
        self.model
            .lively_info
            .as_ref()
            .map(|i| i.kind)
            .unwrap_or_default()
    }
    fn audible(&self, volume: i32) -> i32 {
        if self.muted { 0 } else { volume }
    }
}
/// The copies of the duplicate layout show the same picture at the same time. This is how long at
/// least one of them has played, so a copy that was paused alone knows how far the others went.
#[derive(Default)]
struct Together {
    /// Copies follow each other only in the duplicate layout.
    on: bool,
    played: Duration,
    /// Since when one plays.
    since: Option<Instant>,
}
impl Together {
    fn played(&self, now: Instant) -> Duration {
        let since = self.since.map(|since| now.saturating_duration_since(since));
        self.played + since.unwrap_or_default()
    }
    fn update(&mut self, now: Instant, one_plays: bool) {
        self.played = self.played(now);
        self.since = one_plays.then_some(now);
    }
}
/// A wallpaper that was told to close and has not been confirmed gone.
struct Closing {
    surface: WallpaperId,
    backend: Backend,
    device_id: Option<String>,
    folder: Option<String>,
    category: i32,
    /// The close failed or timed out; asking again sends it again.
    failed: bool,
}
/// What a close request can select by.
pub struct Subject<'a> {
    pub device_id: Option<&'a str>,
    pub folder: Option<&'a str>,
    pub category: i32,
}
pub struct Wallpapers {
    pub running: BTreeMap<String, Running>,
    pub displays: Vec<DisplayMonitor>,
    pub layer: Box<dyn DesktopLayer>,
    sender: UnboundedSender<Value>,
    pub native_sender: Option<UnboundedSender<crate::native_players::Command>>,
    web_pid: Option<u32>,
    closing: BTreeMap<String, Closing>,
    requested: BTreeSet<String>,
    results: Vec<(String, Result<(), String>)>,
    /// Duplicate instances still have to be started from the same position.
    sync_pending: bool,
    /// Preserved mpv fallback for shared duplicate native video actors so fallback spawns
    /// independent mpv players across all displays.
    shared_fallbacks: BTreeMap<String, (lively_player_media::mpv::MpvOptions, WallpaperScaler)>,
    together: Together,
    next: u64,
    no_desktop: bool,
    /// The fresh browser profile of this engine, made when a web wallpaper first needs one.
    temp_profile: Option<PathBuf>,
    /// Allow `CefDiskCache` to keep per-display/Span/Duplicate profiles even under `--no-desktop`.
    /// Used only by the primary wallpaper engine under `--persistent-web-profile` in private tests.
    pub allow_persistent_web_profile: bool,
    /// True for the primary wallpaper engine; secondary engines (screensaver/preview/viewers)
    /// skip logging host-wide console messages that have no wallpaper id to avoid duplicates.
    primary: bool,
    /// The ids this engine hands out. Every engine sees the same player events, so a console
    /// message from a wallpaper this engine does not run is logged only by the engine whose
    /// range holds its id.
    ids: std::ops::Range<u64>,
}
impl Wallpapers {
    pub fn new(
        displays: Vec<DisplayMonitor>,
        layer: Box<dyn DesktopLayer>,
        sender: UnboundedSender<Value>,
    ) -> Self {
        Self {
            running: BTreeMap::new(),
            displays,
            layer,
            sender,
            native_sender: None,
            web_pid: None,
            closing: Default::default(),
            requested: Default::default(),
            results: Default::default(),
            sync_pending: false,
            shared_fallbacks: Default::default(),
            together: Default::default(),
            next: 0,
            no_desktop: true,
            temp_profile: None,
            allow_persistent_web_profile: false,
            primary: true,
            ids: 0..crate::screensaver::FIRST_ID,
        }
    }
    /// Take the temporary web-profile folder created for this engine so shutdown can remove it
    /// once the web player has exited.
    pub(crate) fn take_temp_profile(&mut self) -> Option<PathBuf> {
        self.temp_profile.take()
    }
    /// A second engine sharing the players needs ids of its own: `ids.start` upwards, below
    /// `ids.end` where the next engine's ids begin.
    pub fn start_ids_at(&mut self, ids: std::ops::Range<u64>) {
        self.next = ids.start;
        self.ids = ids;
        self.primary = false;
    }
    /// Whether an id that is not running was handed out by this engine, so that its late
    /// console messages are logged here and nowhere else. An id that is not a number belongs to
    /// the primary engine, which also logs the messages that have no id.
    fn owns(&self, id: &str) -> bool {
        id.parse::<u64>()
            .map_or(self.primary, |id| self.ids.contains(&id))
    }
    fn send(&self, value: Value) -> anyhow::Result<()> {
        self.sender
            .send(value)
            .map_err(|_| anyhow::anyhow!("web host stopped"))
    }
    fn dispatch(&self, id: &str, message: Value) -> anyhow::Result<()> {
        let backend = self
            .running
            .get(id)
            .ok_or_else(|| anyhow::anyhow!("wallpaper not found"))?
            .backend;
        dispatch(
            &self.sender,
            self.native_sender.as_ref(),
            backend,
            id,
            message,
        )
    }
    pub fn set(
        &mut self,
        paths: &lively_common::CommonPaths,
        settings: &SettingsModel,
        folder: &Path,
        monitor: &str,
        no_desktop: bool,
    ) -> anyhow::Result<()> {
        let packaged = lively_common::platform::system::package_full_name()?.is_some();
        self.set_packaged(paths, settings, folder, monitor, no_desktop, packaged)
    }

    /// `set` with the MSIX state supplied (`PackageUtil.IsRunningAsPackaged`).
    fn set_packaged(
        &mut self,
        paths: &lively_common::CommonPaths,
        settings: &SettingsModel,
        folder: &Path,
        monitor: &str,
        no_desktop: bool,
        packaged: bool,
    ) -> anyhow::Result<()> {
        self.no_desktop = no_desktop;
        let factory = WallpaperLibraryFactory {
            paths: paths.clone(),
        };
        let model = factory.create_from_directory(folder)?;
        let info = model
            .lively_info
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("missing wallpaper metadata"))?;
        let backend = crate::plugins::select(info.kind, settings, packaged, no_desktop)?;
        let mut base_options = if backend == Backend::Web {
            let mut options = web_options(info.arguments.as_deref().unwrap_or_default())?;
            options.wallpaper_url = model.file_path.clone();
            options.validate()?;
            options
        } else {
            lively_player_web::StartArgs::try_parse_from(["player"])?
        };
        base_options.wallpaper_url = model.file_path.clone();
        if !matches!(info.kind, WallpaperType::url | WallpaperType::videostream) {
            let file = model.file_path.as_deref().unwrap_or_default();
            anyhow::ensure!(
                Path::new(file).is_file(),
                "WallpaperNotFound: file not found: {file}"
            );
        }
        // Validate the selected plugin before replacing any currently running wallpaper.
        if backend != Backend::Web && backend != Backend::PictureApi {
            crate::native_factory::launch(
                backend,
                &model,
                settings,
                paths,
                None,
                Rectangle::new(0, 0, 320, 240),
                no_desktop,
            )?;
            anyhow::ensure!(self.native_sender.is_some(), "native manager stopped");
        }
        let targets: Vec<_> = if settings.wallpaper_arrangement == WallpaperArrangement::duplicate {
            self.displays.clone()
        } else {
            vec![
                // Upstream falls back to the primary display for an unknown id.
                self.displays
                    .iter()
                    .find(|d| d.device_id.as_deref() == Some(monitor))
                    .or_else(|| self.displays.iter().find(|d| d.is_primary))
                    .or_else(|| self.displays.first())
                    .cloned()
                    .ok_or_else(|| anyhow::anyhow!("display not found"))?,
            ]
        };
        if settings.wallpaper_arrangement != WallpaperArrangement::per {
            self.close_all()?;
        }
        let share_native = settings.wallpaper_arrangement == WallpaperArrangement::duplicate
            && backend == Backend::Native
            && targets.len() > 1
            && !matches!(info.kind, WallpaperType::picture | WallpaperType::gif);
        let target_count = targets.len();
        let mut shared_leader: Option<String> = None;
        for display in targets {
            let old: Vec<_> = self
                .running
                .iter()
                .filter(|(_, r)| r.display.device_id == display.device_id)
                .map(|(id, _)| id.clone())
                .collect();
            for id in old {
                self.close(&id)?;
            }
            self.next += 1;
            let id = self.next.to_string();
            let property = if backend == Backend::Vlc {
                None
            } else {
                property_copy(
                    settings
                        .wallpaper_dir
                        .as_deref()
                        .ok_or_else(|| anyhow::anyhow!("library path missing"))?,
                    folder,
                    display.index,
                    settings.wallpaper_arrangement,
                    model.lively_property_path.as_deref(),
                )?
            };
            let bounds = if settings.wallpaper_arrangement == WallpaperArrangement::span {
                lively_desktop::display::virtual_bounds(&self.displays)
                    .ok_or_else(|| anyhow::anyhow!("no displays"))?
            } else {
                display.bounds
            };
            let mut options = base_options.clone();
            options.multi = false;
            options.wallpaper_url = match &model.file_path {
                Some(file) if backend == Backend::Web && !is_online(info.kind) => Some(
                    packaged_path(Path::new(file))
                        .to_string_lossy()
                        .into_owned(),
                ),
                file => file.clone(),
            };
            options.wallpaper_type = if is_online(info.kind) {
                "online"
            } else {
                "local"
            }
            .into();
            options.wallpaper_property = property
                .as_ref()
                .filter(|p| p.is_file())
                .map(|p| p.to_string_lossy().into_owned());
            options.wallpaper_display = display.device_id.clone();
            options.wallpaper_geometry = format!("{}x{}", bounds.width, bounds.height);
            if backend == Backend::Web {
                let keep =
                    settings.cef_disk_cache && (!no_desktop || self.allow_persistent_web_profile);
                let temporary = if keep {
                    PathBuf::new()
                } else {
                    self.temp_profile
                        .get_or_insert_with(|| temporary_profile(paths))
                        .clone()
                };
                let profile = web_profile(
                    paths,
                    keep,
                    settings.wallpaper_arrangement,
                    display.index,
                    temporary,
                );
                std::fs::create_dir_all(&profile)?;
                options.wallpaper_user_data = Some(profile.to_string_lossy().into_owned());
                options.wallpaper_temporary_profile = !keep;
                // A page's own `--scale` stays; upstream appends it last.
                options.wallpaper_scale = options.wallpaper_scale.or_else(|| {
                    web_scale(self.displays.len() > 1, no_desktop, || {
                        lively_common::platform::system::display_scale(
                            windows::Win32::Graphics::Gdi::HMONITOR(
                                display.h_monitor.value as *mut _,
                            ),
                        )
                        .ok()
                        .flatten()
                    })
                });
            }
            let muted = settings.wallpaper_arrangement == WallpaperArrangement::duplicate
                && !display.is_primary
                && !matches!(
                    backend,
                    Backend::Application | Backend::PictureApi | Backend::Vlc
                );
            options.wallpaper_volume = if muted {
                0
            } else {
                settings.audio_volume_global
            };
            options.wallpaper_audio |= info.kind == WallpaperType::webaudio;
            options.show = no_desktop;
            options.window_x = bounds.x;
            if let Some(port) = settings.web_debug_port.as_ref().filter(|s| !s.is_empty()) {
                options.wallpaper_debug = Some(port.clone());
            }
            if options.wallpaper_color_scheme == "Auto" {
                options.wallpaper_color_scheme = match settings.application_theme.0 {
                    1 => "Light",
                    2 => "Dark",
                    _ => "Auto",
                }
                .into();
            }
            // CefSharp's pop-up handler loads a pop-up in the same view.
            options.wallpaper_popups_in_view |= settings.web_browser == LivelyWebBrowser::cef;
            options.validate()?;
            if backend == Backend::Web {
                self.send(json!({"id":id,"create":options}))?;
            } else if backend == Backend::PictureApi {
                crate::native_factory::set_picture(&display, &model, settings)?;
            } else if share_native && shared_leader.is_some() {
                // Reuses the shared native video process already launched for the first display.
            } else {
                let mut launch = crate::native_factory::launch(
                    backend,
                    &model,
                    settings,
                    paths,
                    property.as_deref().filter(|p| p.is_file()),
                    bounds,
                    no_desktop,
                )?;
                if share_native
                    && let crate::native_players::Launch::Process(ref mut process) = launch
                    && process
                        .native
                        .as_ref()
                        .is_some_and(|policy| policy.skipped.is_empty())
                {
                    if let Some(policy) = process.native.as_mut() {
                        policy.shared_outputs = target_count;
                        if let Some(mpv) = policy.fallback.as_deref() {
                            self.shared_fallbacks
                                .insert(id.clone(), (mpv.clone(), policy.scaler));
                        }
                    }
                    process.args.push("--outputs".into());
                    process.args.push(target_count.to_string());
                    shared_leader = Some(id.clone());
                }
                self.native_sender
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("native manager stopped"))?
                    .send(crate::native_players::Command::Launch {
                        id: id.clone(),
                        launch,
                    })
                    .map_err(|_| anyhow::anyhow!("native manager stopped"))?;
            }
            self.running.insert(
                id,
                Running {
                    backend,
                    pid: if backend == Backend::Web {
                        self.web_pid
                    } else {
                        None
                    },
                    volume: settings.audio_volume_global,
                    id: WallpaperId(self.next),
                    model: model.clone(),
                    display,
                    property: property
                        .as_ref()
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    ready: backend == Backend::PictureApi,
                    exited: false,
                    paused: false,
                    paused_at: None,
                    hardware: backend == Backend::Web && options.wallpaper_system_information,
                    audio: backend == Backend::Web
                        && (options.wallpaper_audio || info.kind == WallpaperType::webaudio),
                    now_playing: backend == Backend::Web && options.wallpaper_system_nowplaying,
                    window: None,
                    muted,
                    input: Default::default(),
                    created: (backend == Backend::Web).then(|| CreatedView {
                        size: (bounds.width, bounds.height),
                        fixed_scale: options.wallpaper_scale.is_some() || self.displays.len() <= 1,
                    }),
                    shared_actor: shared_leader.clone(),
                    output_index: None,
                },
            );
        }
        self.together.on = settings.wallpaper_arrangement == WallpaperArrangement::duplicate;
        self.together
            .update(Instant::now(), self.running.values().any(|r| !r.paused));
        self.sync_pending = self.together.on && self.running.len() > 1 && shared_leader.is_none();
        Ok(())
    }
    fn group_ids(&self, actor_id: &str) -> Vec<String> {
        let mut ids: Vec<_> = self
            .running
            .iter()
            .filter(|(k, r)| r.actor_id(k) == actor_id)
            .map(|(k, r)| (r.id, k.clone()))
            .collect();
        ids.sort_by_key(|(wid, _)| *wid);
        ids.into_iter().map(|(_, k)| k).collect()
    }
    /// Tell one wallpaper to close. It leaves the running list at once; its window stays
    /// attached until the player confirms that it is gone.
    pub fn close(&mut self, id: &str) -> anyhow::Result<()> {
        let Some(running) = self.running.get(id) else {
            return Ok(());
        };
        let actor = running.actor_id(id).to_owned();
        let surface = running.id;
        let has_siblings = self
            .running
            .iter()
            .any(|(k, r)| k != id && r.actor_id(k) == actor);
        if has_siblings {
            let output_index = running.output_index;
            let backend = running.backend;
            if let Some(idx) = output_index {
                dispatch(
                    &self.sender,
                    self.native_sender.as_ref(),
                    backend,
                    &actor,
                    json!({"Type": 5, "Output": idx}),
                )?;
            }
            self.layer.detach(surface);
            self.running.remove(id);
            let members = self.group_ids(&actor);
            let any_ready = members
                .iter()
                .filter_map(|m| self.running.get(m))
                .any(|r| r.ready);
            if any_ready {
                let volume = members
                    .iter()
                    .filter_map(|m| self.running.get(m))
                    .map(|r| r.audible(r.volume))
                    .max()
                    .unwrap_or(0);
                dispatch(
                    &self.sender,
                    self.native_sender.as_ref(),
                    backend,
                    &actor,
                    json!({"Type": 9, "Volume": volume}),
                )?;
            }
            return Ok(());
        }
        let entry = Closing {
            surface,
            backend: running.backend,
            device_id: running.display.device_id.clone(),
            folder: running.model.lively_info_folder_path.clone(),
            category: running.category().0,
            failed: false,
        };
        dispatch(
            &self.sender,
            self.native_sender.as_ref(),
            entry.backend,
            &actor,
            json!({"Type":5}),
        )?;
        self.shared_fallbacks.remove(&actor);
        if entry.backend == Backend::PictureApi {
            self.layer.detach(entry.surface);
        } else {
            self.closing.insert(actor, entry);
        }
        self.running.remove(id);
        Ok(())
    }
    pub fn close_all(&mut self) -> anyhow::Result<()> {
        let ids: Vec<_> = self.running.keys().cloned().collect();
        for id in ids {
            self.close(&id)?;
        }
        Ok(())
    }
    /// Shut down this engine without changing the saved layout.
    pub(crate) fn dispose(
        &mut self,
        refresh: impl FnOnce() -> anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        let closed = self.close_all();
        closed.and(refresh())
    }

    /// Close what matches on behalf of a caller that waits for it, including closes that are
    /// still unconfirmed. [`Self::take_close_requests`] lists what to wait for.
    pub fn request_close(&mut self, matches: impl Fn(&Subject<'_>) -> bool) -> anyhow::Result<()> {
        let ids: Vec<_> = self
            .running
            .iter()
            .filter(|(_, r)| {
                matches(&Subject {
                    device_id: r.display.device_id.as_deref(),
                    folder: r.model.lively_info_folder_path.as_deref(),
                    category: r.category().0,
                })
            })
            .map(|(id, _)| id.clone())
            .collect();
        let pending: Vec<_> = self
            .closing
            .iter()
            .filter(|(_, c)| {
                matches(&Subject {
                    device_id: c.device_id.as_deref(),
                    folder: c.folder.as_deref(),
                    category: c.category,
                })
            })
            .map(|(id, c)| (id.clone(), c.backend, c.failed))
            .collect();
        for (id, backend, failed) in pending {
            if failed {
                dispatch(
                    &self.sender,
                    self.native_sender.as_ref(),
                    backend,
                    &id,
                    json!({"Type":5}),
                )?;
                if let Some(entry) = self.closing.get_mut(&id) {
                    entry.failed = false;
                }
            }
            self.requested.insert(id);
        }
        for id in ids {
            let actor = self
                .running
                .get(&id)
                .map(|r| r.actor_id(&id).to_owned())
                .unwrap_or_else(|| id.clone());
            self.close(&id)?;
            if self.closing.contains_key(&actor) {
                self.requested.insert(actor);
            }
        }
        Ok(())
    }
    /// Nothing runs and every close has been confirmed.
    pub fn idle(&self) -> bool {
        self.running.is_empty() && self.closing.is_empty()
    }
    pub fn take_close_requests(&mut self) -> BTreeSet<String> {
        std::mem::take(&mut self.requested)
    }
    /// Outcomes of closes reported since the last call.
    pub fn take_close_results(&mut self) -> Vec<(String, Result<(), String>)> {
        std::mem::take(&mut self.results)
    }
    /// Seek in percent. Web and libVLC wallpapers can only start over.
    pub fn seek(&mut self, ids: &[String], position: f32, relative: bool) -> anyhow::Result<()> {
        let played = self.together.played(Instant::now());
        let mut sent_actors = BTreeSet::new();
        for id in ids {
            // A place in the file is the same one for every copy from now on.
            if !relative
                && let Some(running) = self.running.get_mut(id)
                && running.paused
            {
                running.paused_at = Some(played);
            }
            let Some(running) = self.running.get(id) else {
                continue;
            };
            let actor = running.actor_id(id).to_owned();
            if !sent_actors.insert(actor.clone()) {
                continue;
            }
            match running.backend {
                Backend::Mpv | Backend::Native if running.category() != WallpaperType::picture => {
                    self.native_sender
                        .as_ref()
                        .ok_or_else(|| anyhow::anyhow!("native manager stopped"))?
                        .send(crate::native_players::Command::Seek {
                            id: actor,
                            position,
                            relative,
                        })
                        .map_err(|_| anyhow::anyhow!("native manager stopped"))?;
                }
                Backend::Web | Backend::LibVlc if position == 0.0 && !relative => {
                    self.dispatch(&actor, json!({"Type":4}))?;
                }
                _ => {}
            }
        }
        Ok(())
    }
    pub fn actor_id(&self, id: &str) -> String {
        self.running
            .get(id)
            .map(|r| r.actor_id(id).to_owned())
            .unwrap_or_else(|| id.to_owned())
    }
    pub fn screenshot_target(
        &self,
        monitor: &str,
        arrangement: WallpaperArrangement,
    ) -> anyhow::Result<String> {
        self.running
            .iter()
            .find(|(_, r)| {
                arrangement != WallpaperArrangement::per
                    || monitor.is_empty()
                    || r.display.device_id.as_deref() == Some(monitor)
            })
            .map(|(id, _)| id.clone())
            .ok_or_else(|| anyhow::anyhow!("wallpaper not found"))
    }
    pub fn screenshot(&self, id: &str, path: &str) -> anyhow::Result<()> {
        let format = match Path::new(path)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "jpg" | "jpeg" => 0,
            "webp" => 2,
            "bmp" => 3,
            _ => 1,
        };
        anyhow::ensure!(
            self.running
                .get(id)
                .is_none_or(|r| r.backend != Backend::PictureApi),
            "the system picture wallpaper has no window to capture"
        );
        let running = self
            .running
            .get(id)
            .ok_or_else(|| anyhow::anyhow!("wallpaper not found"))?;
        let actor = running.actor_id(id);
        dispatch(
            &self.sender,
            self.native_sender.as_ref(),
            running.backend,
            actor,
            json!({"Type":6,"Format":format,"FilePath":path,"Delay":0}),
        )
    }
    pub fn message(&mut self, monitor: &str, folder: &str, msg: Value) -> anyhow::Result<()> {
        let sender = self.sender.clone();
        let native = self.native_sender.clone();
        let mut persisted = std::collections::BTreeSet::new();
        let mut shared_touched = BTreeMap::new();
        let now = Instant::now();
        let played = self.together.played(now);
        for (id, running) in &mut self.running {
            if (monitor.is_empty() || running.display.device_id.as_deref() == Some(monitor))
                && (folder.is_empty()
                    || running.model.lively_info_folder_path.as_deref() == Some(folder))
            {
                if persisted.insert(running.property.clone()) {
                    persist_property(Path::new(&running.property), &msg)?;
                }
                let mut msg = msg.clone();
                match msg["Type"].as_i64() {
                    Some(7) => {
                        if !std::mem::replace(&mut running.paused, true) {
                            running.paused_at = Some(played);
                        }
                    }
                    Some(8) => {
                        running.paused = false;
                        let behind = running
                            .paused_at
                            .take()
                            .map_or(0, |at| played.saturating_sub(at).as_millis() as u64);
                        if self.together.on && behind > 0 {
                            msg["Behind"] = behind.into();
                        }
                    }
                    Some(9) => running.volume = msg["Volume"].as_i64().unwrap_or(0) as i32,
                    _ => {}
                }
                if let Some(actor) = running.shared_actor.clone() {
                    if matches!(msg["Type"].as_i64(), Some(7 | 8)) {
                        if running.ready {
                            if let Some(idx) = running.output_index {
                                msg["Output"] = idx.into();
                            }
                            dispatch(&sender, native.as_ref(), running.backend, &actor, msg)?;
                        }
                    } else {
                        shared_touched.insert(actor, running.backend);
                    }
                    continue;
                }
                if msg["Type"].as_i64() == Some(9) {
                    msg["Volume"] = running.audible(running.volume).into();
                }
                if !running.ready && matches!(msg["Type"].as_i64(), Some(7 | 8)) {
                    continue;
                }
                dispatch(&sender, native.as_ref(), running.backend, id, msg)?;
            }
        }
        for (actor, backend) in shared_touched {
            let members = self.group_ids(&actor);
            let mut out = msg.clone();
            if out["Type"].as_i64() == Some(9) {
                let volume = members
                    .iter()
                    .filter_map(|m| self.running.get(m))
                    .map(|r| r.audible(r.volume))
                    .max()
                    .unwrap_or(0);
                out["Volume"] = volume.into();
            }
            dispatch(&sender, native.as_ref(), backend, &actor, out)?;
        }
        let one_plays = self.running.values().any(|r| !r.paused);
        self.together.update(now, one_plays);
        Ok(())
    }
    pub fn event(
        &mut self,
        event: Value,
        arrangement: WallpaperArrangement,
    ) -> anyhow::Result<bool> {
        let span_bounds = self.span_bounds(arrangement);
        if let Some(id) = event["id"].as_str() {
            if event["closed"].as_bool() == Some(true) {
                let fault = event["fault"].as_str();
                if let Some(entry) = self.closing.remove(id) {
                    self.layer.detach(entry.surface);
                    self.results.push((
                        id.into(),
                        fault.map_or(Ok(()), |fault| Err(fault.to_owned())),
                    ));
                }
                if let Some(fault) = fault {
                    anyhow::bail!("{fault}");
                }
                return Ok(false);
            }
            let teardown_error = event.pointer("/msg/Type").and_then(Value::as_i64) == Some(1)
                && event.pointer("/msg/Category").and_then(Value::as_i64) == Some(1)
                && self
                    .closing
                    .get(id)
                    .is_some_and(|c| c.backend == Backend::Web);
            let failure = event["close_failed"].as_str().or_else(|| {
                teardown_error.then(|| {
                    event
                        .pointer("/msg/Message")
                        .and_then(Value::as_str)
                        .unwrap_or("player teardown failed")
                })
            });
            if let Some(failure) = failure {
                if let Some(entry) = self.closing.get_mut(id) {
                    entry.failed = true;
                    self.results.push((id.into(), Err(failure.to_owned())));
                    anyhow::bail!("{failure}");
                }
                return Ok(false);
            }
            if event["fallback_mpv"].as_bool() == Some(true) {
                let members = self.group_ids(id);
                let Some((mpv_options, scaler)) = self.shared_fallbacks.remove(id) else {
                    return Ok(false);
                };
                if members.is_empty() {
                    return Ok(false);
                }
                let native = self
                    .native_sender
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("native manager stopped"))?
                    .clone();
                for member_id in &members {
                    if let Some(running) = self.running.get_mut(member_id) {
                        self.layer.detach(running.id);
                        running.window = None;
                        running.ready = false;
                        running.pid = None;
                        running.shared_actor = None;
                        running.output_index = None;
                        running.input.set(InputTarget::default());
                    }
                    native
                        .send(crate::native_players::Command::Launch {
                            id: member_id.clone(),
                            launch: crate::native_players::Launch::Mpv(mpv_options.clone(), scaler),
                        })
                        .map_err(|_| anyhow::anyhow!("native manager stopped"))?;
                }
                self.sync_pending = self.together.on && self.running.len() > 1;
                return Ok(true);
            }
            if event["gave_up"].as_bool() == Some(true) {
                self.shared_fallbacks.remove(id);
                let members = self.group_ids(id);
                if members.is_empty() {
                    return Ok(false);
                }
                for member_id in members {
                    let Some(running) = self.running.get(&member_id) else {
                        continue;
                    };
                    self.layer.detach(running.id);
                    // DESK-15: as upstream, a desktop wallpaper that had been shown stays listed,
                    // so that the layout keeps it and the next unlock starts it again.
                    if !self.primary || !running.exited {
                        self.running.remove(&member_id);
                    }
                }
                return Ok(true);
            }
        }
        if event.get("host_exit").and_then(Value::as_bool) == Some(true) {
            self.web_pid = None;
            for running in self
                .running
                .values_mut()
                .filter(|r| r.backend == Backend::Web)
            {
                running.pid = None;
                running.exited |= running.ready;
                running.ready = false;
                running.window = None;
            }
            return Ok(true);
        }
        if let Some(pid) = event["player_started"].as_u64() {
            if let Some(id) = event["id"].as_str() {
                for member_id in self.group_ids(id) {
                    if let Some(r) = self.running.get_mut(&member_id) {
                        r.pid = Some(pid as u32);
                    }
                }
            } else {
                self.web_pid = Some(pid as u32);
                for r in self
                    .running
                    .values_mut()
                    .filter(|r| r.backend == Backend::Web)
                {
                    r.pid = Some(pid as u32);
                }
            }
        }
        let sender = self.sender.clone();
        let native = self.native_sender.clone();
        let Some(id) = event["id"].as_str().filter(|id| !id.is_empty()) else {
            if self.primary && event.pointer("/msg/Type").and_then(Value::as_i64) == Some(1) {
                log_console_message("host", &event);
            }
            return Ok(false);
        };
        let owned = self.owns(id);
        let group = self.group_ids(id);
        if group.is_empty() {
            if owned && event.pointer("/msg/Type").and_then(Value::as_i64) == Some(1) {
                log_console_message(id, &event);
            }
            return Ok(false);
        }
        if event["instance_exit"].as_bool() == Some(true) {
            for member_id in group {
                if let Some(running) = self.running.get_mut(&member_id) {
                    running.exited |= running.ready;
                    running.ready = false;
                    running.window = None;
                    running.output_index = None;
                    running.input.set(InputTarget::default());
                    running.pid = None;
                }
            }
            return Ok(true);
        }
        let assigned_output_index = if event.pointer("/msg/Type").and_then(Value::as_i64) == Some(0)
        {
            Some(
                group
                    .iter()
                    .filter(|member_id| {
                        self.running
                            .get(*member_id)
                            .is_some_and(|r| r.output_index.is_some())
                    })
                    .count(),
            )
        } else {
            None
        };
        let target_id = if event.pointer("/msg/Type").and_then(Value::as_i64) == Some(0) {
            group
                .iter()
                .find(|member_id| {
                    self.running
                        .get(*member_id)
                        .is_some_and(|r| r.window.is_none())
                })
                .unwrap_or(&group[0])
                .clone()
        } else {
            group[0].clone()
        };
        let is_shared = group.len() > 1
            || self
                .running
                .get(&target_id)
                .is_some_and(|r| r.shared_actor.is_some());
        let Some(running) = self.running.get_mut(&target_id) else {
            return Ok(false);
        };
        match event.pointer("/msg/Type").and_then(Value::as_i64) {
            Some(0) => {
                if is_shared && running.output_index.is_none() {
                    running.output_index = assigned_output_index;
                }
                let handle = event
                    .pointer("/msg/Hwnd")
                    .and_then(Value::as_i64)
                    .ok_or_else(|| anyhow::anyhow!("player omitted window handle"))?;
                if running.backend == Backend::Application {
                    for style in [
                        lively_common::platform::borderless_style,
                        lively_common::platform::remove_from_taskbar,
                    ] {
                        if let Err(error) = style(HWND(handle as *mut _)) {
                            return running.gone_or(id, HWND(handle as *mut _), error.into());
                        }
                    }
                }
                running.window = Some(HWND(handle as *mut _));
                running.input.set(InputTarget::default());
                let mut display = running.display.clone();
                if let Some(bounds) = span_bounds {
                    display.bounds = bounds;
                }
                let info = running
                    .model
                    .lively_info
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("missing metadata"))?;
                if let Err(error) = self.layer.attach(
                    WallpaperSurface {
                        id: running.id,
                        window: HWND(handle as *mut _),
                        input: matches!(running.backend, Backend::Web | Backend::Application)
                            .then_some(HWND(handle as *mut _)),
                        category: info.kind,
                        display,
                        pid: None,
                    },
                    arrangement,
                ) {
                    return running.gone_or(id, HWND(handle as *mut _), error.into());
                }
                // DESK-20: the page may not handle the resize that attaching causes, so a web
                // wallpaper reloads once it has its final window (`WinDesktopCore.cs:327`),
                // unless attaching changed nothing the page can see or Duplicate sync will
                // already reload every attached display together once all are ready.
                let unchanged = running
                    .created
                    .is_some_and(|view| view.survives_attach(client_size(HWND(handle as *mut _))));
                if running.backend == Backend::Web && !unchanged && !self.sync_pending {
                    dispatch(
                        &sender,
                        native.as_ref(),
                        running.backend,
                        id,
                        json!({"Type":4}),
                    )?;
                }
                Ok(false)
            }
            Some(2) => {
                anyhow::ensure!(
                    event.pointer("/msg/Success").and_then(Value::as_bool) != Some(false),
                    "PlayerLoadFailed: native player could not load wallpaper"
                );
                if is_shared {
                    let backend = running.backend;
                    let mut volume = 0;
                    let mut all_paused = true;
                    for member_id in &group {
                        if let Some(member) = self.running.get_mut(member_id) {
                            member.ready = true;
                            member.exited = false;
                            volume = volume.max(member.audible(member.volume));
                            all_paused &= member.paused;
                        }
                    }
                    dispatch(
                        &sender,
                        native.as_ref(),
                        backend,
                        id,
                        json!({"Type":9,"Volume":volume}),
                    )?;
                    if all_paused {
                        dispatch(&sender, native.as_ref(), backend, id, json!({"Type":7}))?;
                    }
                    return Ok(true);
                }
                // Upstream raises `Loaded` once (`WebWebView2.cs:301`). A page that loads again
                // after the reload that follows attaching (DESK-20) is not a new wallpaper.
                let loaded_before = running.ready && running.backend == Backend::Web;
                running.ready = true;
                running.exited = false;
                if loaded_before {
                    return Ok(false);
                }
                // A restarted player starts from its launch options; bring it up to date.
                dispatch(
                    &sender,
                    native.as_ref(),
                    running.backend,
                    id,
                    json!({"Type":9,"Volume":running.audible(running.volume)}),
                )?;
                if running.paused {
                    dispatch(
                        &sender,
                        native.as_ref(),
                        running.backend,
                        id,
                        json!({"Type":7}),
                    )?;
                }
                if self.sync_pending && self.running.values().all(|r| r.ready) {
                    self.sync_pending = false;
                    let ids: Vec<_> = self.running.keys().cloned().collect();
                    self.seek(&ids, 0.0, false)?;
                }
                Ok(true)
            }
            // A native player's error, or the host's own (`failed`), ends the wallpaper. What a
            // web player reports about its page or a browser process that recovers is only
            // logged: upstream's `WebWebView2` does the same with every console message.
            Some(1)
                if event.pointer("/msg/Category").and_then(Value::as_i64) == Some(1)
                    && (running.backend != Backend::Web || event["failed"] == true) =>
            {
                log_console_message(id, &event);
                anyhow::bail!(
                    "{}",
                    event
                        .pointer("/msg/Message")
                        .and_then(Value::as_str)
                        .unwrap_or("web player failed")
                )
            }
            // What a player prints, and the errors it does not die of.
            Some(1) => {
                log_console_message(id, &event);
                Ok(false)
            }
            _ => Ok(false),
        }
    }
    pub(crate) fn has_exited_players(&self) -> bool {
        self.running.values().any(|running| running.exited)
    }

    pub fn layouts(&self) -> Vec<WallpaperLayoutModel> {
        self.running
            .values()
            .map(|r| WallpaperLayoutModel {
                display: Some(r.display.clone()),
                lively_info_path: r.model.lively_info_folder_path.clone(),
                ..Default::default()
            })
            .collect()
    }
    /// Whether a playing wallpaper reacts to the mouse or the keyboard. Videos and pictures do
    /// not, so the core does not listen to either for them.
    pub fn takes_input(&self) -> bool {
        self.running.values().any(|r| {
            r.ready
                && !r.paused
                && r.window.is_some()
                && matches!(r.backend, Backend::Web | Backend::Application)
                && lively_common::factories::is_device_input_allowed(r.category())
        })
    }

    pub fn surfaces(&self) -> Vec<WallpaperSurface> {
        self.running
            .values()
            .filter(|r| r.ready && !r.paused)
            .filter_map(|r| {
                r.window.map(|window| WallpaperSurface {
                    id: r.id,
                    window,
                    input: matches!(r.backend, Backend::Web | Backend::Application).then(|| {
                        input_window(r.backend, window, &r.input, widget_window, |found| {
                            // SAFETY: a query of any handle value.
                            unsafe {
                                windows::Win32::UI::WindowsAndMessaging::IsWindow(Some(found))
                            }
                            .as_bool()
                        })
                    }),
                    category: r
                        .model
                        .lively_info
                        .as_ref()
                        .map(|i| i.kind)
                        .unwrap_or_default(),
                    display: r.display.clone(),
                    pid: Some(lively_common::platform::window_pid(window)),
                })
            })
            .collect()
    }
    /// The stand-in layer places windows itself, so it needs the combined bounds for span.
    fn span_bounds(&self, arrangement: WallpaperArrangement) -> Option<Rectangle> {
        (self.no_desktop && arrangement == WallpaperArrangement::span)
            .then(|| lively_desktop::display::virtual_bounds(&self.displays))
            .flatten()
    }
    /// Apply the saved layout at start-up.
    pub fn restore(
        &mut self,
        layouts: &[WallpaperLayoutModel],
        paths: &lively_common::CommonPaths,
        settings: &SettingsModel,
        no_desktop: bool,
    ) -> Vec<String> {
        let targets: Vec<(&str, String)> = match settings.wallpaper_arrangement {
            WallpaperArrangement::per => layouts
                .iter()
                .filter_map(|layout| {
                    let device = layout.display.as_ref()?.device_id.as_deref()?;
                    // Disconnected displays are restored when they come back.
                    if !self
                        .displays
                        .iter()
                        .any(|d| d.device_id.as_deref() == Some(device))
                    {
                        return None;
                    }
                    Some((layout.lively_info_path.as_deref()?, device.to_owned()))
                })
                .collect(),
            // Span and duplicate have one wallpaper; upstream takes the first entry.
            _ => layouts
                .first()
                .and_then(|layout| layout.lively_info_path.as_deref())
                .map(|folder| (folder, String::new()))
                .into_iter()
                .collect(),
        };
        targets
            .into_iter()
            .filter_map(|(folder, monitor)| {
                self.set(paths, settings, Path::new(folder), &monitor, no_desktop)
                    .err()
                    .map(|error| format!("{folder}: {error}"))
            })
            .collect()
    }
    /// Follow a change of the displays. `refresh` repaints the desktop that moved wallpapers no
    /// longer cover (`WinDesktopCore.UpdateWallpaperRect`).
    pub fn update_displays(
        &mut self,
        next: Vec<DisplayMonitor>,
        desired: &[WallpaperLayoutModel],
        paths: &lively_common::CommonPaths,
        settings: &SettingsModel,
        refresh: impl FnOnce() -> anyhow::Result<()>,
    ) -> Vec<String> {
        if self.displays == next {
            return vec![];
        }
        let mut errors = Vec::new();
        // The core handles the display change on its message loop without a playback tick.
        if let Err(error) = self.message("", "", json!({"Type":8})) {
            errors.push(error.to_string());
        }
        self.displays = next;
        let arrangement = settings.wallpaper_arrangement;
        let primary = self
            .displays
            .iter()
            .find(|d| d.is_primary)
            .or_else(|| self.displays.first())
            .cloned();
        let connected = |displays: &[DisplayMonitor], device: &Option<String>| {
            displays.iter().any(|d| d.device_id == *device)
        };
        // One span wallpaper covers whatever is connected, so it is only moved.
        if arrangement != WallpaperArrangement::span {
            let missing: Vec<_> = self
                .running
                .iter()
                .filter(|(_, r)| !connected(&self.displays, &r.display.device_id))
                .map(|(id, _)| id.clone())
                .collect();
            for id in missing {
                if let Err(error) = self.close(&id) {
                    errors.push(error.to_string());
                }
            }
        }
        let span_bounds = self.span_bounds(arrangement);
        for running in self.running.values_mut() {
            let current = self
                .displays
                .iter()
                .find(|d| d.device_id == running.display.device_id)
                .or(primary.as_ref());
            let Some(current) = current else {
                continue;
            };
            running.display = current.clone();
            let Some(window) = running.window else {
                continue;
            };
            let mut display = current.clone();
            if let Some(bounds) = span_bounds {
                display.bounds = bounds;
            }
            let surface = WallpaperSurface {
                id: running.id,
                window,
                input: matches!(running.backend, Backend::Web | Backend::Application)
                    .then(|| lively_common::platform::last_child_window(window).unwrap_or(window)),
                category: running.category(),
                display,
                pid: Some(lively_common::platform::window_pid(window)),
            };
            if let Err(error) = self.layer.attach(surface, arrangement) {
                errors.push(error.to_string());
            }
        }
        if let Err(error) = refresh() {
            tracing::warn!(%error, "cannot refresh the desktop");
        }
        let wanted: Vec<(String, String)> = if arrangement == WallpaperArrangement::per {
            desired
                .iter()
                .filter_map(|layout| {
                    let device = &layout.display.as_ref()?.device_id;
                    let free = connected(&self.displays, device)
                        && !self
                            .running
                            .values()
                            .any(|r| r.display.device_id == *device);
                    if !free {
                        return None;
                    }
                    Some((
                        layout.lively_info_path.clone()?,
                        device.clone().unwrap_or_default(),
                    ))
                })
                .collect()
        } else {
            // As upstream, setting the wallpaper again covers a newly connected display.
            let short = if arrangement == WallpaperArrangement::duplicate {
                self.running.len() < self.displays.len()
            } else {
                self.running.is_empty()
            };
            let folder = self
                .running
                .values()
                .next()
                .and_then(|r| r.model.lively_info_folder_path.clone())
                .or_else(|| {
                    desired
                        .first()
                        .and_then(|layout| layout.lively_info_path.clone())
                });
            primary
                .filter(|_| short)
                .and_then(|primary| Some((folder?, primary.device_id.unwrap_or_default())))
                .into_iter()
                .collect()
        };
        for (folder, monitor) in wanted {
            if let Err(error) = self.set(
                paths,
                settings,
                Path::new(&folder),
                &monitor,
                self.no_desktop,
            ) {
                errors.push(error.to_string());
            }
        }
        errors
    }
}

/// The wallpaper's own copy of `LivelyProperties.json` (PLAY-09, PLAY-10). Without a source
/// file the wallpaper cannot be customised and nothing is created. The copy is made once and
/// keeps later edits.
fn property_copy(
    library: &str,
    folder: &Path,
    display: i32,
    arrangement: WallpaperArrangement,
    source: Option<&str>,
) -> anyhow::Result<Option<PathBuf>> {
    let Some(source) = source else {
        return Ok(None);
    };
    let leaf = match arrangement {
        WallpaperArrangement::span => "span".to_owned(),
        WallpaperArrangement::duplicate => "duplicate".to_owned(),
        _ => display.to_string(),
    };
    let directory = Path::new(library)
        .join("SaveData/wpdata")
        .join(
            folder
                .file_name()
                .ok_or_else(|| anyhow::anyhow!("wallpaper folder has no name"))?,
        )
        .join(leaf);
    std::fs::create_dir_all(&directory)?;
    let copy = directory.join("LivelyProperties.json");
    if !copy.exists() && Path::new(source).is_file() {
        std::fs::copy(source, &copy)?;
    }
    Ok(Some(copy))
}

fn log_console_message(id: &str, event: &Value) {
    if let Some(message) = event.pointer("/msg/Message").and_then(Value::as_str) {
        if event.pointer("/msg/Category").and_then(Value::as_i64) == Some(1) {
            tracing::error!(wallpaper = id, "player: {message}");
        } else {
            tracing::info!(wallpaper = id, "player: {message}");
        }
    }
}

fn dispatch(
    web: &UnboundedSender<Value>,
    native: Option<&UnboundedSender<crate::native_players::Command>>,
    backend: Backend,
    id: &str,
    message: Value,
) -> anyhow::Result<()> {
    if backend == Backend::Web {
        web.send(json!({"id":id,"msg":message}))
            .map_err(|_| anyhow::anyhow!("web host stopped"))?;
    } else if backend != Backend::PictureApi {
        native
            .ok_or_else(|| anyhow::anyhow!("native manager stopped"))?
            .send(crate::native_players::Command::Message {
                id: id.into(),
                message: serde_json::from_value(message)?,
            })
            .map_err(|_| anyhow::anyhow!("native manager stopped"))?;
    }
    Ok(())
}

/// `WallpaperExtensions.IsOnlineWallpaper`: a stream the web player runs is online too.
fn is_online(kind: WallpaperType) -> bool {
    matches!(kind, WallpaperType::url | WallpaperType::videostream)
}

/// A profile no earlier run has seen (`WebView2UserDataFactory.GetTempUserDataFolder`), shared
/// by this engine's web wallpapers so they use one browser. The startup cleanup empties the
/// folder it lives in.
fn temporary_profile(paths: &lively_common::CommonPaths) -> PathBuf {
    // PKG-05: Windows need not virtualise `%TEMP%` for a package. Its own folder goes with it.
    let base = if matches!(
        lively_common::platform::system::package_full_name(),
        Ok(Some(_))
    ) {
        let directory = paths.temp_dir.join("CEF");
        if let Err(error) = std::fs::create_dir_all(&directory) {
            tracing::error!(%error, "cannot create the folder for temporary browser data");
        }
        packaged_path(&directory)
    } else {
        paths.cef_root_cache_dir.clone()
    };
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    base.join(format!("{:x}{:x}", std::process::id(), nanos))
}

/// PKG-04, `WebView2UserDataFactory` and `WebWebView2.ResolveFilePath`: a packaged (MSIX) app
/// hands WebView2 the real path behind the virtualised one, and keeps the plain path when it
/// cannot be resolved. An unpackaged process uses the path as it is.
fn packaged_path(path: &Path) -> PathBuf {
    match lively_common::platform::system::package_full_name() {
        Ok(Some(_)) => lively_common::platform::system::validate_and_resolve_path(path)
            .unwrap_or_else(|error| {
                tracing::error!(%error, path = %path.display(), "cannot resolve the packaged path");
                path.to_path_buf()
            }),
        Ok(None) => path.to_path_buf(),
        Err(error) => {
            tracing::error!(%error, "cannot tell whether the app is packaged");
            path.to_path_buf()
        }
    }
}

/// `WallpaperPluginFactory.GetWebView2UserDataDir` and `WebView2UserDataFactory`: with the
/// disk cache on, a kept profile per display, `Span` or `Duplicate`; otherwise `temporary`.
/// The folder name is the player's assembly name, so the profile of an upgraded installation is
/// found again.
fn web_profile(
    paths: &lively_common::CommonPaths,
    keep: bool,
    arrangement: WallpaperArrangement,
    display_index: i32,
    temporary: PathBuf,
) -> PathBuf {
    if !keep {
        return temporary;
    }
    let sub = match arrangement {
        WallpaperArrangement::span => PathBuf::from("Span"),
        WallpaperArrangement::duplicate => PathBuf::from("Duplicate"),
        _ => Path::new("PerScreen").join(format!("Monitor_{display_index}")),
    };
    packaged_path(&paths.temp_webview2_dir)
        .join("Lively.Player.WebView2")
        .join(sub)
}

/// `WallpaperPluginFactory.GetWebView2Scale`: only on several displays and never in a window,
/// because a child of the desktop window does not see its display's scale.
fn web_scale(
    multi_screen: bool,
    windowed: bool,
    scale: impl FnOnce() -> Option<f64>,
) -> Option<f64> {
    if windowed || !multi_screen {
        return None;
    }
    scale()
}

fn web_options(metadata: &str) -> anyhow::Result<lively_player_web::StartArgs> {
    let tokens = split_arguments(metadata)?;
    let mut args = vec!["player".to_owned()];
    let mut index = 0;
    let mut pause_media = false;
    while index < tokens.len() {
        let token = &tokens[index];
        let key = token.split_once('=').map(|(key, _)| key).unwrap_or(token);
        let key = if key.starts_with("--")
            && !key.starts_with("--wallpaper-")
            && !matches!(
                key,
                "--fps"
                    | "--browser-flags"
                    | "--show"
                    | "--window-x"
                    | "--measure-frames"
                    | "--multi"
            ) {
            format!("--wallpaper-{}", &key[2..])
        } else {
            key.to_owned()
        };
        if key == "--wallpaper-pause-media" {
            pause_media = true;
        }
        if key == "--browser-flags" && !token.contains('=') && index + 1 < tokens.len() {
            index += 1;
            args.push(format!("{key}={}", tokens[index]));
        } else if let Some((_, value)) = token.split_once('=') {
            args.push(format!("{key}={value}"));
        } else {
            args.push(key);
        }
        index += 1;
    }
    let mut options = lively_player_web::StartArgs::try_parse_from(args)?;
    if !pause_media {
        options.wallpaper_pause_media = true;
    }
    Ok(options)
}

fn persist_property(path: &Path, message: &Value) -> anyhow::Result<()> {
    let Some(kind) = message["Type"].as_i64() else {
        return Ok(());
    };
    if !(12..=19).contains(&kind) || kind == 16 || !path.is_file() {
        return Ok(());
    }
    let Some(name) = message["Name"].as_str() else {
        return Ok(());
    };
    let Some(value) = message.get("Value") else {
        return Ok(());
    };
    let mut properties: Value = lively_common::JsonStorage::load(path)?;
    if let Some(control) = properties.get_mut(name) {
        // A folder dropdown is sent the path but stores the file name.
        control["value"] = match (kind, value.as_str()) {
            (15, Some(path)) => Path::new(path)
                .file_name()
                .map_or_else(|| value.clone(), |name| name.to_string_lossy().into()),
            _ => value.clone(),
        };
        lively_common::JsonStorage::store(path, &properties)?;
    }
    Ok(())
}

pub(crate) fn split_arguments(arguments: &str) -> anyhow::Result<Vec<String>> {
    use windows::{
        Win32::{Foundation::LocalFree, UI::Shell::CommandLineToArgvW},
        core::HSTRING,
    };
    if arguments.is_empty() {
        return Ok(vec![]);
    }
    let text = HSTRING::from(format!("player {arguments}"));
    // SAFETY: command text is terminated; Windows owns the returned array until LocalFree below.
    unsafe {
        let mut count = 0;
        let pointer = CommandLineToArgvW(&text, &mut count);
        anyhow::ensure!(!pointer.is_null(), "invalid wallpaper command line");
        let result = std::slice::from_raw_parts(pointer, count as usize)
            .iter()
            .skip(1)
            .map(|s| s.to_string())
            .collect::<Result<Vec<_>, _>>();
        let _ = LocalFree(Some(windows::Win32::Foundation::HLOCAL(pointer.cast())));
        Ok(result?)
    }
}
impl Running {
    /// A native player can be gone again before its window is handled: it could not load the
    /// file, or it crashed. That is no failure of the window. The manager either starts the next
    /// player (mpv after Lively's own one) or reports the real reason.
    fn gone_or(&mut self, id: &str, window: HWND, error: anyhow::Error) -> anyhow::Result<bool> {
        // SAFETY: a query of any handle value.
        if self.backend == Backend::Web || unsafe { IsWindow(Some(window)) }.as_bool() {
            return Err(error);
        }
        tracing::debug!(
            wallpaper = id,
            "the player closed before its window was attached: {error}"
        );
        self.window = None;
        Ok(false)
    }
}
/// Ordinary windows at the bottom of the z-order. Does not discover or message Explorer.
pub struct WindowLayer;
impl DesktopLayer for WindowLayer {
    fn attach(
        &mut self,
        surface: WallpaperSurface,
        _: WallpaperArrangement,
    ) -> Result<(), LayerError> {
        let r = surface.display.bounds;
        // SAFETY: the HWND belongs to the player's instance; only its own placement is changed.
        unsafe {
            SetWindowPos(
                surface.window,
                Some(HWND_BOTTOM),
                r.x,
                r.y,
                r.width,
                r.height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
        }
        .map_err(|e| LayerError::Win32 {
            call: "SetWindowPos",
            code: e.code().0,
        })
    }
    fn detach(&mut self, _: WallpaperId) {}
    fn relayout(&mut self, _: WallpaperArrangement) -> Result<(), LayerError> {
        Ok(())
    }
}

/// Retains native Explorer lifecycle access while implementing the stable contract.
pub struct SharedLayer(pub std::rc::Rc<std::cell::RefCell<lively_desktop::layer::WinDesktopLayer>>);
impl DesktopLayer for SharedLayer {
    fn attach(
        &mut self,
        surface: WallpaperSurface,
        arrangement: WallpaperArrangement,
    ) -> Result<(), LayerError> {
        self.0.borrow_mut().attach(surface, arrangement)
    }
    fn detach(&mut self, id: WallpaperId) {
        self.0.borrow_mut().detach(id);
    }
    fn relayout(&mut self, arrangement: WallpaperArrangement) -> Result<(), LayerError> {
        self.0.borrow_mut().relayout(arrangement)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};
    #[test]
    fn property_copies_per_display_span_and_duplicate() {
        // PLAY-09 and PLAY-10: one copy per display, per span and per duplicate, made once.
        let temp = tempfile::tempdir().unwrap();
        let library = temp.path().to_str().unwrap();
        let folder = temp.path().join("wallpapers/clean");
        std::fs::create_dir_all(&folder).unwrap();
        let source = folder.join("LivelyProperties.json");
        std::fs::write(&source, "original").unwrap();
        let source = source.to_str().unwrap();
        let cases = [
            (WallpaperArrangement::per, 1, "clean/1"),
            (WallpaperArrangement::per, 2, "clean/2"),
            (WallpaperArrangement::span, 2, "clean/span"),
            (WallpaperArrangement::duplicate, 2, "clean/duplicate"),
        ];
        for (arrangement, display, leaf) in cases {
            let copy = property_copy(library, &folder, display, arrangement, Some(source))
                .unwrap()
                .unwrap();
            assert_eq!(
                copy,
                temp.path()
                    .join("SaveData/wpdata")
                    .join(leaf)
                    .join("LivelyProperties.json")
            );
            assert_eq!(std::fs::read_to_string(&copy).unwrap(), "original");
            // An edit survives the next application, and the source is not read again.
            std::fs::write(&copy, "edited").unwrap();
            std::fs::write(source, "changed upstream").unwrap();
            let again = property_copy(library, &folder, display, arrangement, Some(source))
                .unwrap()
                .unwrap();
            assert_eq!(std::fs::read_to_string(again).unwrap(), "edited");
            std::fs::write(source, "original").unwrap();
        }
        // No source file: no copy, no folder (upstream returns before creating any).
        let none = tempfile::tempdir().unwrap();
        let plain = none.path().join("wallpapers/plain");
        assert!(
            property_copy(
                none.path().to_str().unwrap(),
                &plain,
                1,
                WallpaperArrangement::per,
                None
            )
            .unwrap()
            .is_none()
        );
        assert!(!none.path().join("SaveData").exists());
    }
    /// Remembers where each window was last put.
    #[derive(Clone, Default)]
    struct Placed(Rc<RefCell<Vec<(WallpaperId, Rectangle)>>>);
    impl DesktopLayer for Placed {
        fn attach(
            &mut self,
            surface: WallpaperSurface,
            _: WallpaperArrangement,
        ) -> Result<(), LayerError> {
            self.0
                .borrow_mut()
                .push((surface.id, surface.display.bounds));
            Ok(())
        }
        fn detach(&mut self, _: WallpaperId) {}
        fn relayout(&mut self, _: WallpaperArrangement) -> Result<(), LayerError> {
            Ok(())
        }
    }

    #[test]
    // SET-20: the real set/event path chooses targets and places all three arrangements.
    fn arrangements_create_and_place_the_expected_surfaces() {
        let root = tempfile::tempdir().unwrap();
        let paths = lively_common::CommonPaths::new(root.path(), root.path());
        let folder = root.path().join("wall");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("index.html"), "<html></html>").unwrap();
        lively_common::JsonStorage::store(
            folder.join("LivelyInfo.json"),
            &json!({"Type":1,"FileName":"index.html"}),
        )
        .unwrap();
        let displays = vec![
            DisplayMonitor {
                bounds: Rectangle::new(0, 0, 400, 300),
                ..display(1)
            },
            DisplayMonitor {
                bounds: Rectangle::new(-200, -100, 200, 400),
                ..display(2)
            },
        ];
        for (arrangement, expected) in [
            (
                WallpaperArrangement::per,
                vec![Rectangle::new(-200, -100, 200, 400)],
            ),
            (
                WallpaperArrangement::span,
                vec![Rectangle::new(-200, -100, 600, 400)],
            ),
            (
                WallpaperArrangement::duplicate,
                displays.iter().map(|d| d.bounds).collect(),
            ),
        ] {
            let settings = SettingsModel {
                wallpaper_arrangement: arrangement,
                wallpaper_dir: Some(root.path().join("Library").to_string_lossy().into_owned()),
                ..Default::default()
            };
            let layer = Placed::default();
            let placed = layer.0.clone();
            let (sender, mut commands) = tokio::sync::mpsc::unbounded_channel();
            let mut wallpapers = Wallpapers::new(displays.clone(), Box::new(layer), sender);
            wallpapers
                .set(&paths, &settings, &folder, "test-2", true)
                .unwrap();
            assert_eq!(wallpapers.running.len(), expected.len());
            for _ in &expected {
                let create = commands.try_recv().unwrap();
                assert!(create.get("create").is_some(), "{create}");
            }
            for (index, bounds) in expected.iter().enumerate() {
                let id = (index + 1).to_string();
                wallpapers
                    .event(json!({"id":id,"msg":{"Type":0,"Hwnd":100}}), arrangement)
                    .unwrap();
                assert_eq!(placed.borrow()[index].1, *bounds, "{arrangement:?}");
                if arrangement == WallpaperArrangement::duplicate && expected.len() > 1 {
                    // Duplicate reloads every display once together at sync rather than twice.
                    assert!(commands.try_recv().is_err());
                } else {
                    // The attachment asks the web host to reload.
                    assert_eq!(commands.try_recv().unwrap()["msg"]["Type"], 4);
                }
            }
            if arrangement == WallpaperArrangement::duplicate && expected.len() > 1 {
                for index in 0..expected.len() {
                    let id = (index + 1).to_string();
                    wallpapers
                        .event(
                            json!({"id":id,"msg":{"Type":2,"Success":true}}),
                            arrangement,
                        )
                        .unwrap();
                    assert_eq!(commands.try_recv().unwrap()["msg"]["Type"], 9);
                }
                for _ in 0..expected.len() {
                    assert_eq!(commands.try_recv().unwrap()["msg"]["Type"], 4);
                }
            }
        }
    }
    #[test]
    // WEB-20, WEB-22, WEB-23, TYPE-05, TYPE-06: through `set`, the kept profile follows the disk
    // cache and the arrangement, and the opt-ins of the metadata (or the type) become what the
    // player is created with and what the core later feeds it.
    fn web_set_builds_profile_and_opt_ins() {
        let root = tempfile::tempdir().unwrap();
        let paths =
            lively_common::CommonPaths::new(root.path().join("data"), root.path().join("tmp"));
        let cases = [
            (1, "", (false, false, false, false)),
            (
                1,
                "--system-information --system-nowplaying",
                (true, true, false, false),
            ),
            (1, "--audio", (false, false, true, false)),
            (2, "", (false, false, true, false)),
            (1, "--pause-event", (false, false, false, true)),
        ];
        for (kind, arguments, (hardware, track, audio, pause)) in cases {
            let folder = root.path().join(format!("w{kind}{}", arguments.len()));
            std::fs::create_dir(&folder).unwrap();
            lively_common::JsonStorage::store(
                folder.join("LivelyInfo.json"),
                &json!({"Type":kind,"FileName":"index.html","Arguments":arguments}),
            )
            .unwrap();
            std::fs::write(folder.join("index.html"), "<html></html>").unwrap();
            let settings = SettingsModel {
                wallpaper_dir: Some(root.path().join("Library").to_string_lossy().into_owned()),
                cef_disk_cache: true,
                ..Default::default()
            };
            let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
            let mut wallpapers = Wallpapers::new(vec![display(2)], Box::new(WindowLayer), sender);
            wallpapers
                .set(&paths, &settings, &folder, "test-2", false)
                .unwrap();
            let create = receiver.try_recv().unwrap()["create"].clone();
            let flag = |key: &str| create[key].as_bool().unwrap_or(false);
            assert_eq!(
                flag("wallpaper_system_information"),
                hardware,
                "{arguments}"
            );
            assert_eq!(flag("wallpaper_system_nowplaying"), track, "{arguments}");
            assert_eq!(flag("wallpaper_audio"), audio, "{arguments} {kind}");
            assert_eq!(flag("wallpaper_pause_event"), pause, "{arguments}");
            let running = &wallpapers.running["1"];
            assert_eq!(
                (running.hardware, running.now_playing, running.audio),
                (hardware, track, audio)
            );
            // The disk cache keeps the profile of display 2 below the web view folder.
            let profile = Path::new(create["wallpaper_user_data"].as_str().unwrap());
            assert_eq!(
                profile,
                packaged_path(&paths.temp_webview2_dir)
                    .join("Lively.Player.WebView2")
                    .join("PerScreen")
                    .join("Monitor_2")
            );
            assert!(profile.is_dir());
            // Only a profile thrown away with the program may go without the browser's caches.
            assert!(!flag("wallpaper_temporary_profile"));
            wallpapers
                .set(
                    &paths,
                    &SettingsModel {
                        cef_disk_cache: false,
                        ..settings
                    },
                    &folder,
                    "test-2",
                    false,
                )
                .unwrap();
            let create = std::iter::from_fn(|| receiver.try_recv().ok())
                .find_map(|line| line.get("create").cloned())
                .unwrap();
            assert_eq!(create["wallpaper_temporary_profile"], true);
        }
    }
    #[test]
    // DESK-20: a web wallpaper is told to reload once, right after it is attached; one that
    // could not be attached is not.
    fn web_wallpaper_reloads_after_it_is_attached() {
        struct Refuses;
        impl DesktopLayer for Refuses {
            fn attach(
                &mut self,
                _: WallpaperSurface,
                _: WallpaperArrangement,
            ) -> Result<(), LayerError> {
                Err(LayerError::WindowGone)
            }
            fn detach(&mut self, _: WallpaperId) {}
            fn relayout(&mut self, _: WallpaperArrangement) -> Result<(), LayerError> {
                Ok(())
            }
        }
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("wallpaper");
        std::fs::create_dir(&folder).unwrap();
        lively_common::JsonStorage::store(
            folder.join("LivelyInfo.json"),
            &json!({"Type":1,"FileName":"index.html"}),
        )
        .unwrap();
        std::fs::write(folder.join("index.html"), "<html></html>").unwrap();
        let paths = lively_common::CommonPaths::new(root.path(), root.path());
        let settings = SettingsModel {
            wallpaper_dir: Some(root.path().join("Library").to_string_lossy().into_owned()),
            ..Default::default()
        };
        for attaches in [true, false] {
            let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
            let layer: Box<dyn DesktopLayer> = if attaches {
                Box::<Placed>::default()
            } else {
                Box::new(Refuses)
            };
            let mut wallpapers = Wallpapers::new(vec![display(1)], layer, sender);
            wallpapers
                .set(&paths, &settings, &folder, "test-1", true)
                .unwrap();
            assert!(receiver.try_recv().unwrap().get("create").is_some());
            let arrangement = settings.wallpaper_arrangement;
            let attached =
                wallpapers.event(json!({"id":"1","msg":{"Type":0,"Hwnd":100}}), arrangement);
            assert_eq!(attached.is_ok(), attaches);
            if attaches {
                let reload = receiver.try_recv().unwrap();
                assert_eq!(reload, json!({"id":"1","msg":{"Type":4}}));
            }
            assert!(receiver.try_recv().is_err(), "attaches {attaches}");
            // Becoming ready later asks for nothing but the volume.
            if attaches {
                wallpapers
                    .event(json!({"id":"1","msg":{"Type":2}}), arrangement)
                    .unwrap();
                let next = receiver.try_recv().unwrap();
                assert_eq!(next["msg"]["Type"], 9);
                assert!(receiver.try_recv().is_err());
                // The page loading again after the reload is not a second load: no change is
                // announced and nothing is sent again.
                assert!(
                    !wallpapers
                        .event(json!({"id":"1","msg":{"Type":2}}), arrangement)
                        .unwrap()
                );
                assert!(receiver.try_recv().is_err());
            }
        }
    }
    #[test]
    // DESK-20: the reload after attaching is skipped only when the view already has the size it
    // is attached at and its scale cannot change; otherwise it stays.
    fn web_wallpaper_reload_is_skipped_only_when_nothing_changes_for_the_page() {
        use windows::{
            Win32::{Foundation::HWND, UI::WindowsAndMessaging::*},
            core::w,
        };
        let root = tempfile::tempdir().unwrap();
        let paths = lively_common::CommonPaths::new(root.path(), root.path());
        let settings = SettingsModel {
            wallpaper_dir: Some(root.path().join("Library").to_string_lossy().into_owned()),
            ..Default::default()
        };
        let mut index = 0;
        // Whether a web wallpaper on `displays` displays, started with `arguments`, is told to
        // reload when its window measures `size` at the time it is attached.
        let mut reloads = |displays: i32, arguments: &str, size: (i32, i32)| {
            index += 1;
            let folder = root.path().join(format!("wallpaper{index}"));
            std::fs::create_dir(&folder).unwrap();
            lively_common::JsonStorage::store(
                folder.join("LivelyInfo.json"),
                &json!({"Type":1,"FileName":"index.html","Arguments":arguments}),
            )
            .unwrap();
            std::fs::write(folder.join("index.html"), "<html></html>").unwrap();
            let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
            let mut wallpapers = Wallpapers::new(
                (1..=displays).map(display).collect(),
                Box::<Placed>::default(),
                sender,
            );
            wallpapers
                .set(&paths, &settings, &folder, "test-1", true)
                .unwrap();
            let create = receiver.try_recv().unwrap();
            assert_eq!(create["create"]["wallpaper_geometry"], "400x300");
            // SAFETY: a hidden window of the test's own, destroyed below.
            let window = unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("STATIC"),
                    w!(""),
                    WS_POPUP,
                    0,
                    0,
                    size.0,
                    size.1,
                    None,
                    None,
                    None,
                    None,
                )
                .unwrap()
            };
            let handle = window.0 as i64;
            wallpapers
                .event(
                    json!({"id":"1","msg":{"Type":0,"Hwnd":handle}}),
                    settings.wallpaper_arrangement,
                )
                .unwrap();
            // SAFETY: the window created above.
            unsafe { DestroyWindow(window).unwrap() };
            match receiver.try_recv() {
                Ok(message) => {
                    assert_eq!(message, json!({"id":"1","msg":{"Type":4}}));
                    true
                }
                Err(_) => false,
            }
        };
        // The view has the attached size and one display cannot rescale it.
        assert!(!reloads(1, "", (400, 300)));
        // It does not have it: the page sees a resize.
        assert!(reloads(1, "", (399, 300)));
        assert!(reloads(1, "", (400, 301)));
        // Several displays in a window: moving the view may change its scale.
        assert!(reloads(2, "", (400, 300)));
        // A scale the page was started with is fixed.
        assert!(!reloads(2, "--scale 1.25", (400, 300)));
        assert!(reloads(2, "--scale 1.25", (200, 300)));
        let _ = HWND::default();
    }
    #[test]
    // PLAY-03: the window of a player that has ended by the time it is handled does not fail the
    // wallpaper, so mpv can take over or the player's own reason is reported.
    fn a_window_that_is_gone_again_leaves_the_verdict_to_the_player() {
        let root = tempfile::tempdir().unwrap();
        let paths = lively_common::CommonPaths::new(root.path(), root.path());
        let vlc = root.path().join("vlc.exe");
        std::fs::write(&vlc, "stand-in").unwrap();
        let _env = crate::native_factory::TestEnvGuard::set(&[("LIVELY_VLC", &vlc)]);
        for (kind, file, survives) in [(1, "index.html", false), (7, "clip.mp4", true)] {
            let folder = root.path().join(file).with_extension("");
            std::fs::create_dir(&folder).unwrap();
            lively_common::JsonStorage::store(
                folder.join("LivelyInfo.json"),
                &json!({"Type":kind,"FileName":file}),
            )
            .unwrap();
            std::fs::write(folder.join(file), "media").unwrap();
            let settings = SettingsModel {
                wallpaper_dir: Some(root.path().join("Library").to_string_lossy().into_owned()),
                video_player: LivelyMediaPlayer::vlc,
                ..Default::default()
            };
            let (web, _web) = tokio::sync::mpsc::unbounded_channel();
            let (native, _native) = tokio::sync::mpsc::unbounded_channel();
            let mut wallpapers = Wallpapers::new(vec![display(1)], Box::new(WindowLayer), web);
            wallpapers.native_sender = Some(native);
            wallpapers
                .set(&paths, &settings, &folder, "test-1", true)
                .unwrap();
            // SAFETY: a hidden window of the test's own, gone before the core hears of it.
            let gone = unsafe {
                let window = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    windows::core::w!("STATIC"),
                    windows::core::w!(""),
                    WS_POPUP,
                    0,
                    0,
                    8,
                    8,
                    None,
                    None,
                    None,
                    None,
                )
                .unwrap();
                DestroyWindow(window).unwrap();
                window.0 as i64
            };
            let result = wallpapers.event(
                json!({"id":"1","msg":{"Type":0,"Hwnd":gone}}),
                settings.wallpaper_arrangement,
            );
            assert_eq!(result.is_ok(), survives, "{file}: {result:?}");
            if survives {
                assert!(!result.unwrap() && wallpapers.running["1"].window.is_none());
                // What the player says next is what the caller hears.
                let error = wallpapers
                    .event(
                        json!({"id":"1","msg":{"Type":1,"Category":1,"Message":"PlayerLoadFailed: x"}}),
                        settings.wallpaper_arrangement,
                    )
                    .unwrap_err();
                assert_eq!(error.to_string(), "PlayerLoadFailed: x");
            }
        }
    }
    #[test]
    // Duplicate web wallpapers reload once together at sync rather than reloading at attach and
    // then immediately reloading a second time at sync.
    fn duplicate_web_reloads_once_at_sync_instead_of_twice() {
        let root = tempfile::tempdir().unwrap();
        let paths = lively_common::CommonPaths::new(root.path(), root.path());
        lively_common::JsonStorage::store(
            root.path().join("LivelyInfo.json"),
            &json!({"Type": 1, "FileName": "index.html"}),
        )
        .unwrap();
        std::fs::write(root.path().join("index.html"), "<html></html>").unwrap();
        let settings = SettingsModel {
            wallpaper_arrangement: WallpaperArrangement::duplicate,
            wallpaper_dir: Some(root.path().join("Library").to_string_lossy().into_owned()),
            ..Default::default()
        };
        let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        let mut wallpapers = Wallpapers::new(
            vec![display(1), display(2)],
            Box::<Placed>::default(),
            sender,
        );
        wallpapers
            .set(&paths, &settings, root.path(), "test-1", true)
            .unwrap();
        // Drain the two `create` messages.
        assert!(receiver.try_recv().unwrap().get("create").is_some());
        assert!(receiver.try_recv().unwrap().get("create").is_some());
        // Attaching both displays must not emit an early Type:4 while Duplicate sync is pending.
        for id in ["1", "2"] {
            wallpapers
                .event(
                    json!({"id": id, "msg": {"Type": 0, "Hwnd": 100}}),
                    settings.wallpaper_arrangement,
                )
                .unwrap();
        }
        assert!(
            receiver.try_recv().is_err(),
            "unexpected early Type:4 reload before Duplicate sync"
        );
        // Once both displays report Type:2, Duplicate sync sends exactly one Type:4 per display.
        for id in ["1", "2"] {
            wallpapers
                .event(
                    json!({"id": id, "msg": {"Type": 2, "Success": true}}),
                    settings.wallpaper_arrangement,
                )
                .unwrap();
        }
        let mut reloads = Vec::new();
        while let Ok(msg) = receiver.try_recv() {
            if msg.pointer("/msg/Type").and_then(Value::as_i64) == Some(4) {
                reloads.push(msg["id"].as_str().unwrap().to_owned());
            }
        }
        assert_eq!(reloads, ["1", "2"]);
    }
    #[test]
    // DISP-15, DISP-16: a display that moved or changed size moves and resizes its window; a
    // span window follows the joint bounds of the displays.
    fn display_changes_move_and_resize_the_windows() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("wallpaper");
        std::fs::create_dir(&folder).unwrap();
        lively_common::JsonStorage::store(
            folder.join("LivelyInfo.json"),
            &json!({"Type":1,"FileName":"index.html"}),
        )
        .unwrap();
        std::fs::write(folder.join("index.html"), "<html></html>").unwrap();
        let paths = lively_common::CommonPaths::new(root.path(), root.path());
        let wide = |index: i32, width: i32, left: i32| DisplayMonitor {
            bounds: Rectangle::new(left, 0, width, 300),
            ..display(index)
        };
        for arrangement in [WallpaperArrangement::per, WallpaperArrangement::span] {
            let settings = SettingsModel {
                wallpaper_arrangement: arrangement,
                wallpaper_dir: Some(root.path().join("Library").to_string_lossy().into_owned()),
                ..Default::default()
            };
            let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
            let layer = Placed::default();
            let placed = layer.0.clone();
            let mut wallpapers = Wallpapers::new(
                vec![wide(1, 400, 0), wide(2, 400, 400)],
                Box::new(layer),
                sender,
            );
            wallpapers
                .set(&paths, &settings, &folder, "test-1", true)
                .unwrap();
            if arrangement == WallpaperArrangement::per {
                wallpapers
                    .set(&paths, &settings, &folder, "test-2", true)
                    .unwrap();
            }
            while receiver.try_recv().is_ok() {}
            let ids: Vec<String> = wallpapers.running.keys().cloned().collect();
            for id in &ids {
                wallpapers
                    .event(json!({"id":id,"msg":{"Type":0,"Hwnd":100}}), arrangement)
                    .unwrap();
                wallpapers
                    .event(json!({"id":id,"msg":{"Type":2}}), arrangement)
                    .unwrap();
            }
            wallpapers.message("", "", json!({"Type":7})).unwrap();
            assert!(
                wallpapers
                    .running
                    .values()
                    .all(|wallpaper| wallpaper.paused)
            );
            while receiver.try_recv().is_ok() {}
            placed.borrow_mut().clear();
            let refreshed_after = std::cell::Cell::new(None);
            // The second display is replaced by a wider one at another place.
            let errors = wallpapers.update_displays(
                vec![wide(1, 400, 0), wide(2, 700, 500)],
                &[],
                &paths,
                &settings,
                || {
                    refreshed_after.set(Some(placed.borrow().len()));
                    Ok(())
                },
            );
            assert!(errors.is_empty(), "{errors:?}");
            // The desktop is repainted once every window has its new place.
            assert_eq!(refreshed_after.get(), Some(ids.len()));
            assert!(
                wallpapers
                    .running
                    .values()
                    .all(|wallpaper| !wallpaper.paused)
            );
            for id in &ids {
                let command = receiver.try_recv().unwrap();
                assert_eq!(command["id"], *id);
                assert_eq!(command["msg"]["Type"], 8);
            }
            let last = |id: &str| {
                placed
                    .borrow()
                    .iter()
                    .rev()
                    .find(|(placed, _)| placed.0 == id.parse::<u64>().unwrap())
                    .map(|(_, bounds)| *bounds)
            };
            if arrangement == WallpaperArrangement::span {
                assert_eq!(wallpapers.running.len(), 1);
                assert_eq!(last(&ids[0]), Some(Rectangle::new(0, 0, 1200, 300)));
            } else {
                assert_eq!(last("1"), Some(Rectangle::new(0, 0, 400, 300)));
                assert_eq!(last("2"), Some(Rectangle::new(500, 0, 700, 300)));
            }
        }
    }
    #[test]
    fn experiments_remain_off_without_metadata() {
        let options = web_options("").unwrap();
        assert!(options.fps.is_none());
        assert!(options.browser_flags.is_empty());
        assert!(options.wallpaper_scale.is_none());
    }
    #[derive(Clone, Default)]
    struct Layer(Rc<RefCell<Vec<WallpaperId>>>);
    impl DesktopLayer for Layer {
        fn attach(
            &mut self,
            surface: WallpaperSurface,
            _: WallpaperArrangement,
        ) -> Result<(), LayerError> {
            self.0.borrow_mut().push(surface.id);
            Ok(())
        }
        fn detach(&mut self, id: WallpaperId) {
            self.0.borrow_mut().retain(|running| *running != id);
        }
        fn relayout(&mut self, _: WallpaperArrangement) -> Result<(), LayerError> {
            Ok(())
        }
    }
    fn display(index: i32) -> DisplayMonitor {
        DisplayMonitor {
            device_id: Some(format!("test-{index}")),
            index,
            is_primary: index == 1,
            bounds: Rectangle::new((index - 1) * 400, 0, 400, 300),
            ..Default::default()
        }
    }
    #[test]
    fn duplicate_audio_uses_the_primary_display_before_and_after_volume_changes() {
        let root = tempfile::tempdir().unwrap();
        let paths = lively_common::CommonPaths::new(root.path(), root.path());
        lively_common::JsonStorage::store(
            root.path().join("LivelyInfo.json"),
            &json!({"Type":1, "FileName":"index.html"}),
        )
        .unwrap();
        std::fs::write(root.path().join("index.html"), "<html></html>").unwrap();
        let settings = SettingsModel {
            wallpaper_arrangement: WallpaperArrangement::duplicate,
            wallpaper_dir: Some(root.path().join("Library").to_string_lossy().into_owned()),
            audio_volume_global: 73,
            ..Default::default()
        };
        let (sender, mut commands) = tokio::sync::mpsc::unbounded_channel();
        let mut wallpapers = Wallpapers::new(
            vec![display(2), display(1)],
            Box::<Layer>::default(),
            sender,
        );
        wallpapers
            .set(&paths, &settings, root.path(), "test-2", true)
            .unwrap();
        for (id, monitor, volume) in [("1", "test-2", 0), ("2", "test-1", 73)] {
            let create = commands.try_recv().unwrap();
            assert_eq!(create["id"], id);
            assert_eq!(create["create"]["wallpaper_display"], monitor);
            assert_eq!(create["create"]["wallpaper_volume"], volume);
        }
        for (id, volume) in [("1", 0), ("2", 73)] {
            wallpapers
                .event(
                    json!({"id":id,"msg":{"Type":2}}),
                    settings.wallpaper_arrangement,
                )
                .unwrap();
            assert_eq!(
                commands.try_recv().unwrap(),
                json!({"id":id,"msg":{"Type":9,"Volume":volume}})
            );
        }
        // Drain the duplicate position sync before changing volume.
        while commands.try_recv().is_ok() {}
        wallpapers
            .message("", "", json!({"Type":9,"Volume":41}))
            .unwrap();
        for (id, volume) in [("1", 0), ("2", 41)] {
            assert_eq!(
                commands.try_recv().unwrap(),
                json!({"id":id,"msg":{"Type":9,"Volume":volume}})
            );
        }
    }

    #[test]
    fn post_unlock_check_distinguishes_exited_from_loading_and_recovered() {
        let root = tempfile::tempdir().unwrap();
        let paths = lively_common::CommonPaths::new(root.path(), root.path());
        lively_common::JsonStorage::store(
            root.path().join("LivelyInfo.json"),
            &json!({"Type":1, "FileName":"index.html"}),
        )
        .unwrap();
        std::fs::write(root.path().join("index.html"), "<html></html>").unwrap();
        let settings = SettingsModel {
            wallpaper_dir: Some(root.path().join("Library").to_string_lossy().into_owned()),
            ..Default::default()
        };
        let (sender, _commands) = tokio::sync::mpsc::unbounded_channel();
        let mut wallpapers = Wallpapers::new(vec![display(1)], Box::<Layer>::default(), sender);
        wallpapers
            .set(&paths, &settings, root.path(), "test-1", true)
            .unwrap();
        let arrangement = settings.wallpaper_arrangement;
        wallpapers
            .event(json!({"id":"1","msg":{"Type":2}}), arrangement)
            .unwrap();
        assert!(!wallpapers.has_exited_players());
        wallpapers
            .event(json!({"host_exit":true}), arrangement)
            .unwrap();
        assert!(wallpapers.has_exited_players());
        wallpapers
            .event(json!({"id":"1","msg":{"Type":2}}), arrangement)
            .unwrap();
        assert!(!wallpapers.has_exited_players());
    }

    #[test]
    // DESK-15: a wallpaper whose player was given up after it had been shown is started again by
    // the reset after the next unlock. One that never loaded is gone, and so is any preview.
    fn a_given_up_wallpaper_waits_for_the_next_reset() {
        let root = tempfile::tempdir().unwrap();
        let paths = lively_common::CommonPaths::new(root.path(), root.path());
        lively_common::JsonStorage::store(
            root.path().join("LivelyInfo.json"),
            &json!({"Type":1, "FileName":"index.html"}),
        )
        .unwrap();
        std::fs::write(root.path().join("index.html"), "<html></html>").unwrap();
        let settings = SettingsModel {
            wallpaper_dir: Some(root.path().join("Library").to_string_lossy().into_owned()),
            ..Default::default()
        };
        let arrangement = settings.wallpaper_arrangement;
        for (loaded, primary, kept) in [
            (true, true, true),
            (false, true, false),
            (true, false, false),
        ] {
            let (sender, _commands) = tokio::sync::mpsc::unbounded_channel();
            let mut wallpapers = Wallpapers::new(vec![display(1)], Box::<Layer>::default(), sender);
            wallpapers.primary = primary;
            wallpapers
                .set(&paths, &settings, root.path(), "test-1", true)
                .unwrap();
            if loaded {
                wallpapers
                    .event(json!({"id":"1","msg":{"Type":2}}), arrangement)
                    .unwrap();
            }
            // The restarted player ends before it has loaded again.
            for event in [
                json!({"host_exit":true}),
                json!({"host_exit":true}),
                json!({"id":"1","gave_up":true}),
            ] {
                wallpapers.event(event, arrangement).unwrap();
            }
            assert_eq!(wallpapers.has_exited_players(), kept, "{loaded} {primary}");
            assert_eq!(wallpapers.running.len(), usize::from(kept));
            assert_eq!(wallpapers.layouts().len(), usize::from(kept));
        }
    }

    #[test]
    fn dispose_closes_every_wallpaper_before_refreshing() {
        let root = tempfile::tempdir().unwrap();
        let paths = lively_common::CommonPaths::new(root.path(), root.path());
        lively_common::JsonStorage::store(
            root.path().join("LivelyInfo.json"),
            &json!({"Type":1, "FileName":"index.html"}),
        )
        .unwrap();
        std::fs::write(root.path().join("index.html"), "<html></html>").unwrap();
        let settings = SettingsModel {
            wallpaper_arrangement: WallpaperArrangement::duplicate,
            wallpaper_dir: Some(root.path().join("Library").to_string_lossy().into_owned()),
            ..Default::default()
        };
        let (sender, mut commands) = tokio::sync::mpsc::unbounded_channel();
        let mut wallpapers = Wallpapers::new(
            vec![display(1), display(2)],
            Box::<Layer>::default(),
            sender,
        );
        wallpapers
            .set(&paths, &settings, root.path(), "test-1", true)
            .unwrap();
        for _ in 0..2 {
            assert!(commands.try_recv().unwrap().get("create").is_some());
        }
        let mut refreshed = false;
        wallpapers
            .dispose(|| {
                for id in ["1", "2"] {
                    let command = commands.try_recv().unwrap();
                    assert_eq!(command["id"], id);
                    assert_eq!(command["msg"]["Type"], 5);
                }
                refreshed = true;
                Ok(())
            })
            .unwrap();
        assert!(refreshed);
        assert!(wallpapers.running.is_empty());
    }

    #[test]
    // WEB-20: the kept profile is per display, `Span` or `Duplicate`, only with the disk
    // cache on; otherwise the temporary one.
    fn web_profile_folders() {
        let paths = lively_common::CommonPaths::new("data", "temp");
        let temporary = PathBuf::from("fresh");
        let folder = |keep, arrangement, index| {
            web_profile(&paths, keep, arrangement, index, temporary.clone())
        };
        let base = Path::new("data")
            .join("WebView2")
            .join("Lively.Player.WebView2");
        assert_eq!(
            folder(true, WallpaperArrangement::per, 2),
            base.join("PerScreen").join("Monitor_2")
        );
        assert_eq!(
            folder(true, WallpaperArrangement::span, 2),
            base.join("Span")
        );
        assert_eq!(
            folder(true, WallpaperArrangement::duplicate, 2),
            base.join("Duplicate")
        );
        for arrangement in [
            WallpaperArrangement::per,
            WallpaperArrangement::span,
            WallpaperArrangement::duplicate,
        ] {
            assert_eq!(folder(false, arrangement, 2), temporary);
        }
        let first = temporary_profile(&paths);
        assert!(first.starts_with(&paths.cef_root_cache_dir));
    }
    #[test]
    // WEB-21: the display's scale is asked for only on several displays, outside windows.
    fn web_scale_only_on_several_displays_outside_windows() {
        assert_eq!(web_scale(true, false, || Some(1.5)), Some(1.5));
        assert_eq!(web_scale(true, false, || None), None);
        let never = || -> Option<f64> { panic!("not asked") };
        assert_eq!(web_scale(false, false, never), None);
        assert_eq!(web_scale(true, true, never), None);
    }
    #[test]
    // INP-02: the input window is searched for once, and again only when it is gone.
    fn input_window_is_resolved_once_per_window() {
        use std::cell::Cell;
        let window = HWND(std::ptr::dangling_mut());
        let widget = HWND(2 as *mut _);
        let cache = Cell::new(InputTarget::default());
        let lookups = Cell::new(0);
        let alive = Cell::new(true);
        let find = |_| {
            lookups.set(lookups.get() + 1);
            Some(widget)
        };
        for _ in 0..1000 {
            assert_eq!(
                input_window(Backend::Web, window, &cache, find, |_| alive.get()),
                widget
            );
        }
        assert_eq!(lookups.get(), 1);
        alive.set(false);
        input_window(Backend::Web, window, &cache, find, |_| alive.get());
        assert_eq!(lookups.get(), 2);
    }
    #[test]
    // INP-02: a page whose widget never appears falls back to its window and stops searching.
    fn input_search_is_bounded() {
        use std::cell::Cell;
        let window = HWND(std::ptr::dangling_mut());
        let cache = Cell::new(InputTarget::default());
        let lookups = Cell::new(0);
        let find = |_| {
            lookups.set(lookups.get() + 1);
            None
        };
        for _ in 0..100 {
            assert_eq!(
                input_window(Backend::Web, window, &cache, find, |_| true),
                window
            );
        }
        assert_eq!(lookups.get(), usize::from(INPUT_LOOKUPS));
    }
    #[test]
    // WEB-30/31: streams are online for the web player; CEF pop-ups load in the view.
    fn online_streams_and_cef_popups() {
        assert!(is_online(WallpaperType::url) && is_online(WallpaperType::videostream));
        assert!(!is_online(WallpaperType::web) && !is_online(WallpaperType::webaudio));
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("wallpaper");
        std::fs::create_dir(&folder).unwrap();
        lively_common::JsonStorage::store(
            folder.join("LivelyInfo.json"),
            &json!({"Type":1,"FileName":"index.html"}),
        )
        .unwrap();
        std::fs::write(folder.join("index.html"), "<html></html>").unwrap();
        let paths = lively_common::CommonPaths::new(root.path(), root.path());
        for (browser, expected) in [
            (LivelyWebBrowser::cef, true),
            (LivelyWebBrowser::webview2, false),
        ] {
            let settings = SettingsModel {
                web_browser: browser,
                wallpaper_dir: Some(root.path().join("Library").to_string_lossy().into_owned()),
                ..Default::default()
            };
            let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
            let mut wallpapers =
                Wallpapers::new(vec![display(1)], Box::new(Layer::default()), sender);
            wallpapers
                .set(&paths, &settings, &folder, "test-1", true)
                .unwrap();
            let create = receiver.try_recv().unwrap();
            assert_eq!(
                create["create"]["wallpaper_popups_in_view"] == true,
                expected
            );
            assert_eq!(create["create"]["wallpaper_type"], "local");
        }
    }
    #[test]
    // WEB-23 follow-up: what a web page or browser process reports does not end the
    // wallpaper; the host's own verdict and a native player's error do.
    fn web_console_errors_do_not_fail_the_wallpaper() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("wallpaper");
        std::fs::create_dir(&folder).unwrap();
        lively_common::JsonStorage::store(
            folder.join("LivelyInfo.json"),
            &json!({"Type":1,"FileName":"index.html"}),
        )
        .unwrap();
        std::fs::write(folder.join("index.html"), "<html></html>").unwrap();
        let paths = lively_common::CommonPaths::new(root.path(), root.path());
        let settings = SettingsModel {
            wallpaper_dir: Some(root.path().join("Library").to_string_lossy().into_owned()),
            ..Default::default()
        };
        let (sender, _receiver) = tokio::sync::mpsc::unbounded_channel();
        let mut wallpapers = Wallpapers::new(vec![display(1)], Box::new(Layer::default()), sender);
        wallpapers
            .set(&paths, &settings, &folder, "test-1", true)
            .unwrap();
        let arrangement = settings.wallpaper_arrangement;
        let page =
            json!({"id":"1","msg":{"Type":1,"Category":1,"Message":"WebView2 process failed"}});
        assert!(wallpapers.event(page, arrangement).is_ok());
        let host = json!({"id":"1","failed":true,"msg":{"Type":1,"Category":1,"Message":"web player restart limit reached"}});
        let error = wallpapers.event(host, arrangement).unwrap_err();
        assert!(error.to_string().contains("restart limit"));
    }
    #[test]
    // RPC-12, RPC-13, RPC-15, RPC-18, START-17: real library metadata, fake DesktopLayer.
    fn duplicate_instances_attach_message_close_and_layout_restore() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("wallpaper");
        std::fs::create_dir(&folder).unwrap();
        lively_common::JsonStorage::store(folder.join("LivelyInfo.json"),&json!({"Type":1,"FileName":"index.html","Arguments":r#"--system-information true --fps 30 --browser-flags "--use-angle=d3d11 --disable-gpu-vsync" --scale 1.25 --color-scheme Light --pause-event true --pause-media false --debug 9223"#})).unwrap();
        std::fs::write(folder.join("index.html"), "<html></html>").unwrap();
        let paths = lively_common::CommonPaths::new(root.path(), root.path());
        let settings = SettingsModel {
            wallpaper_arrangement: WallpaperArrangement::duplicate,
            wallpaper_dir: Some(root.path().join("Library").to_string_lossy().into_owned()),
            ..Default::default()
        };
        let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        let layer = Layer::default();
        let attached = layer.0.clone();
        let mut wallpapers = Wallpapers::new(vec![display(1), display(2)], Box::new(layer), sender);
        wallpapers
            .set(&paths, &settings, &folder, "test-1", true)
            .unwrap();
        assert_eq!(wallpapers.running.len(), 2);
        let first = receiver.try_recv().unwrap();
        let second = receiver.try_recv().unwrap();
        assert_ne!(first["id"], second["id"]);
        assert_eq!(first["create"]["fps"], 30);
        assert_eq!(
            first["create"]["browser_flags"],
            "--use-angle=d3d11 --disable-gpu-vsync"
        );
        assert_eq!(first["create"]["wallpaper_scale"], 1.25);
        assert_eq!(first["create"]["wallpaper_color_scheme"], "Light");
        assert_eq!(first["create"]["wallpaper_debug"], "9223");
        assert_eq!(first["create"]["wallpaper_pause_media"], false);
        assert_eq!(first["create"]["wallpaper_pause_event"], true);
        for id in ["1", "2"] {
            wallpapers
                .event(
                    json!({"id":id,"msg":{"Type":0,"Hwnd":100}}),
                    settings.wallpaper_arrangement,
                )
                .unwrap();
            assert!(
                wallpapers
                    .event(
                        json!({"id":id,"msg":{"Type":2}}),
                        settings.wallpaper_arrangement
                    )
                    .unwrap()
            );
        }
        assert_eq!(attached.borrow().len(), 2);
        assert!(wallpapers.running.values().all(|r| r.hardware && r.ready));
        wallpapers.message("test-1", "", json!({"Type":7})).unwrap();
        assert!(wallpapers.running["1"].paused);
        assert!(!wallpapers.running["2"].paused);
        // PAUSE-15: the copy that was paused alone is told how far the other one went.
        while receiver.try_recv().is_ok() {}
        std::thread::sleep(Duration::from_millis(30));
        wallpapers.message("test-1", "", json!({"Type":8})).unwrap();
        let resumed = receiver.try_recv().unwrap();
        assert_eq!(resumed["id"], "1");
        assert!(resumed["msg"]["Behind"].as_u64().unwrap() >= 30);
        // What nobody missed does not count: here both rest for 60 ms.
        let started = Instant::now();
        wallpapers.message("test-1", "", json!({"Type":7})).unwrap();
        wallpapers.message("test-2", "", json!({"Type":7})).unwrap();
        let alone = started.elapsed().as_millis() as u64;
        std::thread::sleep(Duration::from_millis(60));
        while receiver.try_recv().is_ok() {}
        wallpapers.message("", "", json!({"Type":8})).unwrap();
        let behind = |value: Value| value["msg"]["Behind"].as_u64().unwrap_or(0);
        assert!(behind(receiver.try_recv().unwrap()) <= alone);
        assert_eq!(behind(receiver.try_recv().unwrap()), 0);
        // A place both were sent to is the same one, whoever is paused.
        wallpapers.message("test-1", "", json!({"Type":7})).unwrap();
        std::thread::sleep(Duration::from_millis(60));
        let sought = Instant::now();
        wallpapers
            .seek(&["1".into(), "2".into()], 0.0, false)
            .unwrap();
        while receiver.try_recv().is_ok() {}
        wallpapers.message("test-1", "", json!({"Type":8})).unwrap();
        let since = sought.elapsed().as_millis() as u64;
        assert!(behind(receiver.try_recv().unwrap()) <= since);
        wallpapers.message("test-1", "", json!({"Type":7})).unwrap();
        while receiver.try_recv().is_ok() {}
        let layouts = wallpapers.layouts();
        lively_common::JsonStorage::store(&paths.wallpaper_layout_path, &layouts).unwrap();
        let loaded: Vec<WallpaperLayoutModel> =
            lively_common::JsonStorage::load(&paths.wallpaper_layout_path).unwrap();
        assert_eq!(loaded, layouts);
        wallpapers.close("1").unwrap();
        assert!(wallpapers.running.contains_key("2"));
        assert_eq!(
            attached.borrow().len(),
            2,
            "still on screen until confirmed"
        );
        wallpapers
            .event(
                json!({"id":"1","closed":true}),
                settings.wallpaper_arrangement,
            )
            .unwrap();
        assert_eq!(attached.borrow().len(), 1);
        wallpapers.close_all().unwrap();
        wallpapers
            .event(
                json!({"id":"2","closed":true}),
                settings.wallpaper_arrangement,
            )
            .unwrap();
        assert!(attached.borrow().is_empty());
    }

    #[test]
    // TYPE-14: in a packaged (MSIX) build a program wallpaper is refused as "not allowed" (error
    // category 5) before anything starts; unpackaged it is accepted.
    fn program_wallpapers_are_refused_when_packaged() {
        let root = tempfile::tempdir().unwrap();
        let paths = lively_common::CommonPaths::new(root.path(), root.path());
        let settings = SettingsModel {
            wallpaper_dir: Some(root.path().join("Library").to_string_lossy().into_owned()),
            ..Default::default()
        };
        let folder = root.path().join("program");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("game.exe"), "stand-in").unwrap();
        lively_common::JsonStorage::store(
            folder.join("LivelyInfo.json"),
            &json!({"Type": WallpaperType::app.0, "FileName": "game.exe"}),
        )
        .unwrap();
        let (web_tx, _web_rx) = tokio::sync::mpsc::unbounded_channel();
        let (native_tx, _native_rx) = tokio::sync::mpsc::unbounded_channel();
        let mut wallpapers = Wallpapers::new(vec![display(1)], Box::new(Placed::default()), web_tx);
        wallpapers.native_sender = Some(native_tx);
        let error = wallpapers
            .set_packaged(&paths, &settings, &folder, "test-1", true, true)
            .unwrap_err()
            .to_string();
        assert!(error.contains("not allowed"), "{error}");
        assert_eq!(crate::plugins::error_category(&error), 5);
        assert!(wallpapers.running.is_empty(), "nothing was started");
    }

    #[test]
    // TYPE-08: a videostream wallpaper goes to mpv when the streams setting applies, else to the web player,
    // decided by `Wallpapers::set`, the call every set-wallpaper command makes.
    fn videostream_routes_on_the_streams_setting() {
        let root = tempfile::tempdir().unwrap();
        let mpv = root.path().join("mpv.exe");
        std::fs::write(&mpv, "stand-in").unwrap();
        let _env = crate::native_factory::TestEnvGuard::set(&[("LIVELY_MPV", &mpv)]);
        let paths = lively_common::CommonPaths::new(root.path(), root.path());
        let folder = root.path().join("stream");
        std::fs::create_dir(&folder).unwrap();
        lively_common::JsonStorage::store(
            folder.join("LivelyInfo.json"),
            &json!({"Type": WallpaperType::videostream.0, "FileName": "https://example.com/stream"}),
        )
        .unwrap();
        for (streams_in_mpv, expected) in [(true, Backend::Mpv), (false, Backend::Web)] {
            let settings = SettingsModel {
                wallpaper_dir: Some(root.path().join("Library").to_string_lossy().into_owned()),
                is_video_player_for_streams: streams_in_mpv,
                ..Default::default()
            };
            let (web_tx, _web_rx) = tokio::sync::mpsc::unbounded_channel();
            let (native_tx, _native_rx) = tokio::sync::mpsc::unbounded_channel();
            let mut wallpapers =
                Wallpapers::new(vec![display(1)], Box::new(Placed::default()), web_tx);
            wallpapers.native_sender = Some(native_tx);
            wallpapers
                .set(&paths, &settings, &folder, "test-1", true)
                .unwrap();
            assert_eq!(
                wallpapers.running["1"].backend, expected,
                "is_video_player_for_streams = {streams_in_mpv}"
            );
        }
    }
    #[test]
    // MPV-21: mpv wallpapers expose no input handle and receive no forwarded mouse or keyboard input.
    fn mpv_wallpapers_receive_no_forwarded_input() {
        use lively_desktop::input::{InputContext, InputForwarder, RawEvent};
        use lively_models::InputForwardMode;

        for kind in [
            WallpaperType::video,
            WallpaperType::gif,
            WallpaperType::picture,
            WallpaperType::videostream,
        ] {
            assert!(
                !lively_common::factories::is_device_input_allowed(kind),
                "category {} should not allow device input",
                kind.0
            );
        }

        let root = tempfile::tempdir().unwrap();
        let mpv = root.path().join("mpv.exe");
        std::fs::write(&mpv, "stand-in").unwrap();
        let _env = crate::native_factory::TestEnvGuard::set(&[("LIVELY_MPV", &mpv)]);
        let paths = lively_common::CommonPaths::new(root.path(), root.path());
        let settings = SettingsModel {
            wallpaper_dir: Some(root.path().join("Library").to_string_lossy().into_owned()),
            video_player: LivelyMediaPlayer::mpv,
            gif_player: LivelyGifPlayer::mpv,
            picture_player: LivelyPicturePlayer::mpv,
            is_video_player_for_streams: true,
            ..Default::default()
        };

        let cases = [
            ("video", WallpaperType::video, "clip.mp4", Backend::Native),
            ("gif", WallpaperType::gif, "anim.gif", Backend::Native),
            (
                "picture",
                WallpaperType::picture,
                "still.png",
                Backend::Native,
            ),
            (
                "stream",
                WallpaperType::videostream,
                "https://example.com/stream",
                Backend::Mpv,
            ),
        ];
        for (name, kind, file_name, backend) in cases {
            let folder = root.path().join(name);
            std::fs::create_dir(&folder).unwrap();
            lively_common::JsonStorage::store(
                folder.join("LivelyInfo.json"),
                &json!({"Type": kind.0, "FileName": file_name}),
            )
            .unwrap();
            if backend == Backend::Native {
                std::fs::write(folder.join(file_name), "stand-in").unwrap();
            }
            #[derive(Default)]
            struct AttachedSurfaces(Rc<RefCell<Vec<WallpaperSurface>>>);
            impl DesktopLayer for AttachedSurfaces {
                fn attach(
                    &mut self,
                    surface: WallpaperSurface,
                    _: WallpaperArrangement,
                ) -> Result<(), LayerError> {
                    self.0.borrow_mut().push(surface);
                    Ok(())
                }
                fn detach(&mut self, _: WallpaperId) {}
                fn relayout(&mut self, _: WallpaperArrangement) -> Result<(), LayerError> {
                    Ok(())
                }
            }
            let (web_tx, _web_rx) = tokio::sync::mpsc::unbounded_channel();
            let (native_tx, _native_rx) = tokio::sync::mpsc::unbounded_channel();
            let layer = AttachedSurfaces::default();
            let attached = layer.0.clone();
            let mut wallpapers = Wallpapers::new(vec![display(1)], Box::new(layer), web_tx);
            wallpapers.native_sender = Some(native_tx);
            wallpapers
                .set(&paths, &settings, &folder, "test-1", true)
                .unwrap();
            assert_eq!(wallpapers.running["1"].backend, backend);
            wallpapers
                .event(
                    json!({"id":"1","msg":{"Type":0,"Hwnd":200}}),
                    settings.wallpaper_arrangement,
                )
                .unwrap();
            wallpapers
                .event(
                    json!({"id":"1","msg":{"Type":2}}),
                    settings.wallpaper_arrangement,
                )
                .unwrap();
            assert_eq!(attached.borrow().len(), 1);
            assert!(attached.borrow()[0].input.is_none(), "{name}");
            let surfaces = wallpapers.surfaces();
            assert_eq!(surfaces.len(), 1);
            assert!(surfaces[0].input.is_none(), "{name}");
            assert_eq!(surfaces[0].category, kind);

            let mut forwarder = InputForwarder::default();
            let source_display = display(1);
            let context = InputContext {
                mode: InputForwardMode::mousekeyboard,
                desktop: true,
                movement_always: true,
                arrangement: WallpaperArrangement::per,
                source_display: &source_display,
                virtual_bounds: source_display.bounds,
                surfaces: &surfaces,
            };
            forwarder
                .event(
                    RawEvent::Mouse {
                        x: 20,
                        y: 20,
                        buttons: 0,
                    },
                    &context,
                )
                .unwrap();
            forwarder
                .event(
                    RawEvent::Mouse {
                        x: 20,
                        y: 20,
                        buttons: 1,
                    },
                    &context,
                )
                .unwrap();
            forwarder
                .event(
                    RawEvent::Keyboard {
                        message: 0x0100,
                        key: 0x41,
                        scan_code: 0x1e,
                        flags: 0,
                    },
                    &context,
                )
                .unwrap();
            forwarder.frame(&surfaces).unwrap();
        }
    }

    #[test]
    // VLC-03: external VLC has no property copy, ignores seek, and accepts control/screenshot
    // calls without raising a user-facing error.
    fn external_vlc_controls_succeed_or_report_unsupported_without_error() {
        let root = tempfile::tempdir().unwrap();
        let vlc = root.path().join("vlc.exe");
        std::fs::write(&vlc, "stand-in").unwrap();
        let _env = crate::native_factory::TestEnvGuard::set(&[("LIVELY_VLC", &vlc)]);
        let folder = root.path().join("clip");
        std::fs::create_dir(&folder).unwrap();
        lively_common::JsonStorage::store(
            folder.join("LivelyInfo.json"),
            &json!({"Type": WallpaperType::video.0, "FileName": "clip.mp4"}),
        )
        .unwrap();
        std::fs::write(folder.join("clip.mp4"), "stand-in").unwrap();
        let original_props = r#"{"speed":{"type":"slider","value":1,"min":0,"max":5}}"#;
        std::fs::write(folder.join("LivelyProperties.json"), original_props).unwrap();

        let paths = lively_common::CommonPaths::new(root.path(), root.path());
        let settings = SettingsModel {
            wallpaper_dir: Some(root.path().join("Library").to_string_lossy().into_owned()),
            video_player: LivelyMediaPlayer::vlc,
            ..Default::default()
        };
        let (web_tx, _web_rx) = tokio::sync::mpsc::unbounded_channel();
        let (native_tx, mut native_rx) = tokio::sync::mpsc::unbounded_channel();
        let mut wallpapers = Wallpapers::new(vec![display(1)], Box::new(Layer::default()), web_tx);
        wallpapers.native_sender = Some(native_tx);
        wallpapers
            .set(&paths, &settings, &folder, "test-1", true)
            .unwrap();
        assert_eq!(wallpapers.running["1"].backend, Backend::Vlc);
        assert!(wallpapers.running["1"].property.is_empty());
        assert!(!root.path().join("Library/SaveData/wpdata").exists());
        assert!(matches!(
            native_rx.try_recv().unwrap(),
            crate::native_players::Command::Launch { .. }
        ));

        wallpapers
            .event(
                json!({"id":"1","msg":{"Type":0,"Hwnd":300}}),
                settings.wallpaper_arrangement,
            )
            .unwrap();
        wallpapers
            .event(
                json!({"id":"1","msg":{"Type":2}}),
                settings.wallpaper_arrangement,
            )
            .unwrap();
        while native_rx.try_recv().is_ok() {}

        wallpapers.seek(&["1".into()], 0.0, false).unwrap();
        wallpapers.seek(&["1".into()], 50.0, false).unwrap();
        wallpapers.seek(&["1".into()], 10.0, true).unwrap();
        assert!(
            native_rx.try_recv().is_err(),
            "seek must do nothing for VLC"
        );

        for payload in [
            json!({"Type":7}),
            json!({"Type":8}),
            json!({"Type":9,"Volume":30}),
            json!({"Type":12,"Name":"speed","Value":2.5,"Step":0.1}),
            json!({"Type":18,"Name":"mute","Value":true}),
        ] {
            wallpapers.message("test-1", "", payload).unwrap();
        }
        assert_eq!(
            std::fs::read_to_string(folder.join("LivelyProperties.json")).unwrap(),
            original_props
        );
        wallpapers.screenshot("1", r"C:\tmp\vlc.jpg").unwrap();
        assert!(
            !wallpapers
                .event(
                    json!({"id":"1","msg":{"Type":3,"FileName":"vlc.jpg","Success":false,"Message":"this player cannot take screenshots"}}),
                    settings.wallpaper_arrangement
                )
                .unwrap()
        );
    }

    #[test]
    // PLAY-14: shared web-host console errors without a wallpaper id, empty-id host errors, and
    // fatal native player console errors are all written to the core log.
    fn host_and_native_console_errors_are_logged() {
        let root = tempfile::tempdir().unwrap();
        let wmf = root.path().join("media.exe");
        std::fs::write(&wmf, "stand-in").unwrap();
        let _env = crate::native_factory::TestEnvGuard::set(&[("LIVELY_MEDIA_PLAYER", &wmf)]);

        let folder = root.path().join("clip");
        std::fs::create_dir(&folder).unwrap();
        lively_common::JsonStorage::store(
            folder.join("LivelyInfo.json"),
            &json!({"Type": WallpaperType::video.0, "FileName": "clip.mp4"}),
        )
        .unwrap();
        std::fs::write(folder.join("clip.mp4"), "stand-in").unwrap();

        let paths = lively_common::CommonPaths::new(root.path(), root.path());
        let settings = SettingsModel {
            wallpaper_dir: Some(root.path().join("Library").to_string_lossy().into_owned()),
            video_player: LivelyMediaPlayer::wmf,
            ..Default::default()
        };
        let (web_tx, _web_rx) = tokio::sync::mpsc::unbounded_channel();
        let (native_tx, _native_rx) = tokio::sync::mpsc::unbounded_channel();
        let mut wallpapers = Wallpapers::new(vec![display(1)], Box::new(Layer::default()), web_tx);
        wallpapers.native_sender = Some(native_tx);
        wallpapers
            .set(&paths, &settings, &folder, "test-1", true)
            .unwrap();

        let log = lively_shell::logging::RunLog::open(root.path(), "20261217_000000").unwrap();
        tracing::dispatcher::with_default(&log.dispatch(), || {
            // Shared web host panic envelope (no `id`).
            assert!(
                !wallpapers
                    .event(
                        json!({"msg":{"Type":1,"Category":1,"Message":"Unhandled error: web host panic"}}),
                        settings.wallpaper_arrangement,
                    )
                    .unwrap()
            );
            // Empty-id host error envelope.
            assert!(
                !wallpapers
                    .event(
                        json!({"id":"","failed":true,"msg":{"Type":1,"Category":1,"Message":"web player exited: exit code 101"}}),
                        settings.wallpaper_arrangement,
                    )
                    .unwrap()
            );
            // Native player fatal error console message.
            let err = wallpapers
                .event(
                    json!({"id":"1","msg":{"Type":1,"Category":1,"Message":"Unhandled error: media panic"}}),
                    settings.wallpaper_arrangement,
                )
                .unwrap_err();
            assert!(err.to_string().contains("media panic"));
        });

        let text = std::fs::read_to_string(log.path()).unwrap();
        assert!(text.contains("Unhandled error: web host panic"), "{text}");
        assert!(text.contains("web player exited: exit code 101"), "{text}");
        assert!(text.contains("Unhandled error: media panic"), "{text}");
    }

    #[test]
    // Every engine sees every player event (the host fans them out and open viewer windows get
    // them all), so each console message must still reach the log exactly once: a late message
    // of a closed wallpaper is logged by the engine that handed out its id, and a message without
    // an id by the primary engine alone.
    fn console_message_is_logged_once_with_secondary_engines() {
        let root = tempfile::tempdir().unwrap();
        let engine = |ids: Option<std::ops::Range<u64>>| {
            let (web_tx, _web_rx) = tokio::sync::mpsc::unbounded_channel();
            let mut engine = Wallpapers::new(vec![display(1)], Box::new(Layer::default()), web_tx);
            if let Some(ids) = ids {
                engine.start_ids_at(ids);
            }
            engine
        };
        let window = |index: u64| {
            let first = crate::viewer::FIRST_ID + index * (1 << 16);
            first..first + (1 << 16)
        };
        let mut engines = vec![
            engine(None),
            engine(Some(crate::screensaver::FIRST_ID..crate::preview::FIRST_ID)),
            engine(Some(crate::preview::FIRST_ID..crate::viewer::FIRST_ID)),
            engine(Some(window(0))),
            engine(Some(window(1))),
        ];
        // An id of each engine, then ids no engine can claim, then no id.
        let ids = [
            Some("5".to_owned()),
            Some((crate::screensaver::FIRST_ID + 3).to_string()),
            Some((crate::preview::FIRST_ID + 3).to_string()),
            Some((window(0).start + 3).to_string()),
            Some((window(1).start + 3).to_string()),
            Some("not-a-number".to_owned()),
            Some(String::new()),
            None,
        ];
        let log = lively_shell::logging::RunLog::open(root.path(), "20261217_000001").unwrap();
        tracing::dispatcher::with_default(&log.dispatch(), || {
            for (index, id) in ids.iter().enumerate() {
                for engine in &mut engines {
                    let mut event = json!({"msg":{"Type":1,"Category":0,"Message":format!("console line {index}")}});
                    if let Some(id) = id {
                        event["id"] = id.clone().into();
                    }
                    assert!(!engine.event(event, WallpaperArrangement::per).unwrap());
                }
            }
        });
        let text = std::fs::read_to_string(log.path()).unwrap();
        for (index, id) in ids.iter().enumerate() {
            let line = format!("console line {index}");
            assert_eq!(
                text.matches(&line).count(),
                1,
                "{line} ({id:?}) must be logged exactly once:\n{text}"
            );
        }
    }

    #[test]
    fn duplicate_native_video_launches_single_shared_player() {
        let root = tempfile::tempdir().unwrap();
        let fake_player = root.path().join("Lively.Player.Media.exe");
        std::fs::write(&fake_player, "stand-in").unwrap();
        let _guard =
            crate::native_factory::TestEnvGuard::set(&[("LIVELY_MEDIA_PLAYER", &fake_player)]);

        let folder = root.path().join("clip");
        std::fs::create_dir(&folder).unwrap();
        lively_common::JsonStorage::store(
            folder.join("LivelyInfo.json"),
            &json!({"Type": WallpaperType::video.0, "FileName": "clip.mp4"}),
        )
        .unwrap();
        std::fs::write(folder.join("clip.mp4"), "stand-in").unwrap();

        let paths = lively_common::CommonPaths::new(root.path(), root.path());
        let settings = SettingsModel {
            wallpaper_dir: Some(root.path().join("Library").to_string_lossy().into_owned()),
            wallpaper_arrangement: WallpaperArrangement::duplicate,
            video_player: LivelyMediaPlayer::mpv,
            audio_volume_global: 60,
            ..Default::default()
        };
        let (web_tx, _web_rx) = tokio::sync::mpsc::unbounded_channel();
        let (native_tx, mut native_rx) = tokio::sync::mpsc::unbounded_channel();
        let mut d1 = display(1);
        d1.is_primary = true;
        let mut d2 = display(2);
        d2.is_primary = false;
        let mut wallpapers = Wallpapers::new(vec![d1, d2], Box::new(Layer::default()), web_tx);
        wallpapers.native_sender = Some(native_tx);
        wallpapers
            .set(&paths, &settings, &folder, "test-1", true)
            .unwrap();

        assert_eq!(wallpapers.running.len(), 2);
        let cmd = native_rx.try_recv().expect("expected one launch");
        assert!(
            native_rx.try_recv().is_err(),
            "duplicate native video must launch only one player process"
        );
        let leader_id = match cmd {
            crate::native_players::Command::Launch {
                id,
                launch: crate::native_players::Launch::Process(process),
            } => {
                let pos = process
                    .args
                    .iter()
                    .position(|a| a == "--outputs")
                    .expect("--outputs arg");
                assert_eq!(process.args.get(pos + 1).map(String::as_str), Some("2"));
                id
            }
            other => panic!("unexpected launch command: {other:?}"),
        };

        // Two Hwnd messages attach to both displays.
        assert!(
            !wallpapers
                .event(
                    json!({"id": &leader_id, "msg": {"Type": 0, "Hwnd": 1001}}),
                    WallpaperArrangement::duplicate,
                )
                .unwrap()
        );
        assert!(
            !wallpapers
                .event(
                    json!({"id": &leader_id, "msg": {"Type": 0, "Hwnd": 1002}}),
                    WallpaperArrangement::duplicate,
                )
                .unwrap()
        );
        assert_eq!(
            wallpapers
                .running
                .values()
                .filter(|r| r.window.is_some())
                .count(),
            2
        );

        // One WallpaperLoaded marks both displays ready and sends audible volume once.
        assert!(
            wallpapers
                .event(
                    json!({"id": &leader_id, "msg": {"Type": 2, "Success": true}}),
                    WallpaperArrangement::duplicate,
                )
                .unwrap()
        );
        assert!(wallpapers.running.values().all(|r| r.ready));
        match native_rx.try_recv().unwrap() {
            crate::native_players::Command::Message {
                id,
                message: IpcMessage::LivelyVolumeCmd(v),
            } => {
                assert_eq!(id, leader_id);
                assert_eq!(v.volume, 60);
            }
            other => panic!("expected volume message, got {other:?}"),
        }

        // Pausing only display 1 sends a per-output Suspend for Output 0.
        wallpapers
            .message("test-1", "", json!({"Type": 7}))
            .unwrap();
        match native_rx.try_recv().unwrap() {
            crate::native_players::Command::Message {
                id,
                message: IpcMessage::LivelySuspendCmd(cmd),
            } => {
                assert_eq!(id, leader_id);
                assert_eq!(cmd.extra.get("Output").and_then(Value::as_u64), Some(0));
            }
            other => panic!("expected per-output suspend for output 0, got {other:?}"),
        }

        // Pausing display 2 sends a per-output Suspend for Output 1.
        wallpapers
            .message("test-2", "", json!({"Type": 7}))
            .unwrap();
        match native_rx.try_recv().unwrap() {
            crate::native_players::Command::Message {
                id,
                message: IpcMessage::LivelySuspendCmd(cmd),
            } => {
                assert_eq!(id, leader_id);
                assert_eq!(cmd.extra.get("Output").and_then(Value::as_u64), Some(1));
            }
            other => panic!("expected per-output suspend for output 1, got {other:?}"),
        }

        // Closing display 1 (the leader) sends per-output Close for Output 0 + updated volume,
        // and leaves display 2 mapped to the same actor_id for screenshots and final close.
        wallpapers.close(&leader_id).unwrap();
        match native_rx.try_recv().unwrap() {
            crate::native_players::Command::Message {
                id,
                message: IpcMessage::LivelyCloseCmd(cmd),
            } => {
                assert_eq!(id, leader_id);
                assert_eq!(cmd.extra.get("Output").and_then(Value::as_u64), Some(0));
            }
            other => panic!("expected per-output close for output 0, got {other:?}"),
        }
        match native_rx.try_recv().unwrap() {
            crate::native_players::Command::Message {
                id,
                message: IpcMessage::LivelyVolumeCmd(v),
            } => {
                assert_eq!(id, leader_id);
                assert_eq!(v.volume, 0);
            }
            other => panic!("expected muted volume update after leader close, got {other:?}"),
        }
        let remaining_id = wallpapers.running.keys().next().unwrap().clone();
        assert_ne!(remaining_id, leader_id);
        assert_eq!(wallpapers.actor_id(&remaining_id), leader_id);

        // Closing the last remaining display sends a full LivelyCloseCmd to the actor.
        wallpapers.close_all().unwrap();
        match native_rx.try_recv().unwrap() {
            crate::native_players::Command::Message {
                id,
                message: IpcMessage::LivelyCloseCmd(cmd),
            } => {
                assert_eq!(id, leader_id);
                assert!(cmd.extra.get("Output").is_none());
            }
            other => panic!("expected final close command, got {other:?}"),
        }
        assert!(native_rx.try_recv().is_err());
    }

    #[test]
    fn duplicate_native_video_preserves_mpv_fallback_and_hands_off_all_displays() {
        let root = tempfile::tempdir().unwrap();
        let fake_player = root.path().join("Lively.Player.Media.exe");
        let fake_mpv = root.path().join("mpv.exe");
        std::fs::write(&fake_player, "stand-in").unwrap();
        std::fs::write(&fake_mpv, "stand-in").unwrap();
        let _guard = crate::native_factory::TestEnvGuard::set(&[
            ("LIVELY_MEDIA_PLAYER", &fake_player),
            ("LIVELY_MPV", &fake_mpv),
        ]);

        let folder = root.path().join("clip-sub");
        std::fs::create_dir(&folder).unwrap();
        lively_common::JsonStorage::store(
            folder.join("LivelyInfo.json"),
            &json!({"Type": WallpaperType::video.0, "FileName": "clip.mp4"}),
        )
        .unwrap();
        std::fs::write(folder.join("clip.mp4"), "stand-in").unwrap();

        let paths = lively_common::CommonPaths::new(root.path(), root.path());
        let settings = SettingsModel {
            wallpaper_dir: Some(root.path().join("Library").to_string_lossy().into_owned()),
            wallpaper_arrangement: WallpaperArrangement::duplicate,
            video_player: LivelyMediaPlayer::mpv,
            audio_volume_global: 55,
            ..Default::default()
        };
        let (web_tx, _web_rx) = tokio::sync::mpsc::unbounded_channel();
        let (native_tx, mut native_rx) = tokio::sync::mpsc::unbounded_channel();
        let mut d1 = display(1);
        d1.is_primary = true;
        let mut d2 = display(2);
        d2.is_primary = false;
        let mut wallpapers = Wallpapers::new(vec![d1, d2], Box::new(Layer::default()), web_tx);
        wallpapers.native_sender = Some(native_tx);
        wallpapers
            .set(&paths, &settings, &folder, "test-1", true)
            .unwrap();

        let leader_id = match native_rx.try_recv().expect("expected shared launch") {
            crate::native_players::Command::Launch {
                id,
                launch: crate::native_players::Launch::Process(process),
            } => {
                assert!(
                    process
                        .args
                        .iter()
                        .any(|a| a == lively_player_media::launch::SUBTITLES_BY_MPV),
                    "shared native launch must preserve SUBTITLES_BY_MPV"
                );
                let policy = process.native.as_ref().expect("native policy");
                assert!(
                    policy.fallback.is_some(),
                    "shared native launch must preserve mpv fallback"
                );
                id
            }
            other => panic!("unexpected launch: {other:?}"),
        };
        assert!(native_rx.try_recv().is_err());

        // When the shared native actor falls back to mpv, every display gets its own mpv player.
        assert!(
            wallpapers
                .event(
                    json!({"id": &leader_id, "fallback_mpv": true, "reason": "subtitles"}),
                    WallpaperArrangement::duplicate,
                )
                .unwrap()
        );
        let mut launched_ids = BTreeSet::new();
        for _ in 0..2 {
            match native_rx
                .try_recv()
                .expect("expected independent mpv launch")
            {
                crate::native_players::Command::Launch {
                    id,
                    launch: crate::native_players::Launch::Mpv(opts, _),
                } => {
                    assert_eq!(opts.executable, fake_mpv);
                    launched_ids.insert(id);
                }
                other => panic!("expected Launch::Mpv, got {other:?}"),
            }
        }
        assert_eq!(launched_ids.len(), 2);
        assert!(native_rx.try_recv().is_err());
        assert!(
            wallpapers
                .running
                .values()
                .all(|r| r.shared_actor.is_none())
        );
        assert!(wallpapers.sync_pending);
    }
}
