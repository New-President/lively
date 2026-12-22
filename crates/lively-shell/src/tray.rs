//! Pure tray model: menu items, icon state, notifications and the random
//! wallpaper choice behind "Change wallpaper". No Win32 here; see
//! `native::menu` for the drawing and `native::icon` for `Shell_NotifyIconW`.
//! Upstream: `src/Lively/Lively/Services/Systray.cs`.
use std::{
    hash::{BuildHasher, RandomState},
    io,
    path::{Path, PathBuf},
};

use lively_common::{CommonPaths, constants, factories::WallpaperLibraryFactory};
use lively_models::{AppUpdateStatus, WallpaperArrangement};

/// Tooltip of the notification icon.
pub const TOOLTIP: &str = "Lively Wallpaper";
/// Duration of every balloon upstream shows.
pub const BALLOON_MILLISECONDS: u32 = 4000;
/// Upstream shows this literal, untranslated, when the build is newer than the
/// latest release.
pub const NEWER_VERSION_LABEL: &str = "Fancy~";

/// What the user asked for. The shell never performs these itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub enum Action {
    Open = 1,
    Close,
    TogglePause,
    Change,
    Customise,
    Update,
    ReportBug,
    Exit,
}

/// How to reach the UI for an action, as `RunnerService` does it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UiRequest {
    /// Arguments when the UI has to be started.
    pub launch_args: &'static [&'static str],
    /// Line written to the stdin of a UI that is already running.
    pub running_line: &'static str,
}

impl Action {
    pub const ALL: [Self; 8] = [
        Self::Open,
        Self::Close,
        Self::TogglePause,
        Self::Change,
        Self::Customise,
        Self::Update,
        Self::ReportBug,
        Self::Exit,
    ];

    pub fn from_id(id: u16) -> Option<Self> {
        Self::ALL.into_iter().find(|action| *action as u16 == id)
    }

    /// `None` for actions the core handles without the UI.
    pub fn ui_request(self) -> Option<UiRequest> {
        let (launch_args, running_line): (&[&str], &str) = match self {
            Self::Open => (&[], "WM SHOW"),
            Self::Customise => (&["--trayWidget", "true"], "LM SHOWCUSTOMISEPANEL"),
            Self::Update => (&["--appUpdate", "true"], "LM SHOWAPPUPDATEPAGE"),
            _ => return None,
        };
        Some(UiRequest {
            launch_args,
            running_line,
        })
    }
}

/// One row of the menu. A separator has no action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub action: Option<Action>,
    /// RESX key, except for [`NEWER_VERSION_LABEL`].
    pub text_key: &'static str,
    pub enabled: bool,
    pub checked: bool,
}

impl Item {
    const SEPARATOR: Self = Self {
        action: None,
        text_key: "",
        enabled: false,
        checked: false,
    };

    fn new(action: Action, text_key: &'static str) -> Self {
        Self {
            action: Some(action),
            text_key,
            enabled: true,
            checked: false,
        }
    }

    /// The text to draw, looked up with the caller's resources.
    pub fn label(&self, text: impl Fn(&str) -> String) -> String {
        if self.text_key == NEWER_VERSION_LABEL {
            NEWER_VERSION_LABEL.into()
        } else {
            text(self.text_key)
        }
    }
}

/// Everything that decides what the menu looks like.
#[derive(Clone, Debug)]
pub struct Menu {
    pub packaged: bool,
    /// The playback policy is "always paused".
    pub paused: bool,
    /// A running wallpaper has a property file.
    pub has_properties: bool,
    pub update: AppUpdateStatus,
}

impl Menu {
    pub fn new(packaged: bool) -> Self {
        Self {
            packaged,
            paused: false,
            has_properties: false,
            update: AppUpdateStatus::notchecked,
        }
    }

    pub fn items(&self) -> Vec<Item> {
        let mut items = vec![
            Item::new(Action::Open, "TextOpenLively"),
            Item::SEPARATOR,
            Item::new(Action::Close, "TextCloseWallpapers"),
            Item {
                checked: self.paused,
                ..Item::new(Action::TogglePause, "TextPauseWallpapers")
            },
            Item::new(Action::Change, "TextChangeWallpaper"),
            Item {
                enabled: self.has_properties,
                ..Item::new(Action::Customise, "TextCustomiseWallpaper")
            },
        ];
        if !self.packaged {
            let (key, enabled) = match self.update {
                AppUpdateStatus::uptodate => ("TextUpdateUptodate", false),
                AppUpdateStatus::available => ("TextUpdateAvailable", true),
                AppUpdateStatus::invalid => (NEWER_VERSION_LABEL, false),
                AppUpdateStatus::error => ("TextupdateCheckFail", true),
                _ => ("TextUpdateChecking", false),
            };
            items.push(Item::SEPARATOR);
            items.push(Item {
                enabled,
                ..Item::new(Action::Update, key)
            });
        }
        items.extend([
            Item::SEPARATOR,
            Item::new(Action::ReportBug, "ReportBug.Header"),
            Item::SEPARATOR,
            Item::new(Action::Exit, "TextExit"),
        ]);
        items
    }

    /// True when the action is currently a clickable item.
    pub fn allows(&self, action: Action) -> bool {
        self.items()
            .iter()
            .any(|item| item.action == Some(action) && item.enabled)
    }
}

/// The notification-area icon. `native::icon::WinIcon` is the real one.
pub trait NotificationIcon {
    /// Make the icon match; must also re-create an icon Explorer forgot.
    fn set(&mut self, visible: bool, paused: bool) -> io::Result<()>;
    /// Ignored while the icon is hidden.
    fn balloon(&mut self, title: &str, message: &str, milliseconds: u32) -> io::Result<()>;
}

impl<T: NotificationIcon + ?Sized> NotificationIcon for Box<T> {
    fn set(&mut self, visible: bool, paused: bool) -> io::Result<()> {
        (**self).set(visible, paused)
    }
    fn balloon(&mut self, title: &str, message: &str, milliseconds: u32) -> io::Result<()> {
        (**self).balloon(title, message, milliseconds)
    }
}

/// Icon plus menu state. Dropping it removes the icon.
pub struct Tray<I: NotificationIcon> {
    menu: Menu,
    icon: I,
    visible: bool,
    busy: bool,
    update_notified: bool,
}

impl<I: NotificationIcon> Tray<I> {
    /// Call [`Self::refresh`] afterwards to show the icon.
    pub fn new(icon: I, packaged: bool, visible: bool) -> Self {
        Self {
            menu: Menu::new(packaged),
            icon,
            visible,
            busy: false,
            update_notified: false,
        }
    }

    pub fn menu(&self) -> &Menu {
        &self.menu
    }

    /// Push the current state to the icon, re-adding it after Explorer restarts.
    pub fn refresh(&mut self) -> io::Result<()> {
        self.icon.set(self.visible, self.menu.paused || self.busy)
    }

    pub fn set_visible(&mut self, visible: bool) -> io::Result<()> {
        self.visible = visible;
        self.refresh()
    }

    /// Call for every change of the playback policy, whatever changed it.
    pub fn set_paused(&mut self, paused: bool) -> io::Result<()> {
        self.menu.paused = paused;
        self.refresh()
    }

    /// LIB-29: show the tray icon as busy while an import preview dialog is running.
    pub fn set_busy(&mut self, busy: bool) -> io::Result<()> {
        self.busy = busy;
        self.refresh()
    }

    /// Pass the property-file path of every running wallpaper.
    pub fn wallpapers_changed<'a>(
        &mut self,
        property_paths: impl IntoIterator<Item = Option<&'a str>>,
    ) {
        self.menu.has_properties = property_paths.into_iter().any(|path| path.is_some());
    }

    /// Balloon for a wallpaper error, only while the UI window is hidden.
    pub fn wallpaper_error(
        &mut self,
        ui_visible: bool,
        title: &str,
        message: &str,
    ) -> io::Result<()> {
        if ui_visible {
            return Ok(());
        }
        self.icon.balloon(title, message, BALLOON_MILLISECONDS)
    }

    /// Update the menu item and show "update available" at most once per run.
    /// A visible UI shows it itself and still uses up the one notification.
    pub fn update_checked(
        &mut self,
        status: AppUpdateStatus,
        ui_visible: bool,
        message: &str,
    ) -> io::Result<()> {
        self.menu.update = status;
        if status != AppUpdateStatus::available || self.update_notified {
            return Ok(());
        }
        self.update_notified = true;
        if ui_visible {
            return Ok(());
        }
        self.icon.balloon(TOOLTIP, message, BALLOON_MILLISECONDS)
    }

    /// Remove the icon; safe to call more than once.
    pub fn remove(&mut self) -> io::Result<()> {
        self.set_visible(false)
    }
}

impl<I: NotificationIcon> Drop for Tray<I> {
    fn drop(&mut self) {
        if self.visible
            && let Err(error) = self.remove()
        {
            tracing::error!(%error, "failed to remove the tray icon");
        }
    }
}

/// Every folder of both library directories. Unreadable directories are skipped.
pub fn library_folders(wallpaper_dir: &Path) -> Vec<PathBuf> {
    let mut folders = Vec::new();
    for part in [
        constants::WALLPAPER_INSTALL_DIR,
        constants::WALLPAPER_INSTALL_TEMP_DIR,
    ] {
        let directory = wallpaper_dir.join(part);
        match std::fs::read_dir(&directory) {
            Ok(entries) => folders.extend(
                entries
                    .flatten()
                    .filter(|entry| entry.path().is_dir())
                    .map(|entry| entry.path()),
            ),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                tracing::warn!(%error, path = %directory.display(), "cannot read the library")
            }
        }
    }
    folders
}

/// Shuffle the library and return the first `limit` folders `validate` accepts.
/// `below(n)` returns a number in `0..n`; see [`random_below`].
pub fn random_wallpapers<T>(
    wallpaper_dir: &Path,
    limit: usize,
    validate: impl FnMut(&Path) -> Option<T>,
    mut below: impl FnMut(usize) -> usize,
) -> Vec<T> {
    let mut folders = library_folders(wallpaper_dir);
    for last in (1..folders.len()).rev() {
        folders.swap(last, below(last + 1) % (last + 1));
    }
    folders
        .iter()
        .map(PathBuf::as_path)
        .filter_map(validate)
        .take(limit)
        .collect()
}

/// A non-cryptographic random source for [`random_wallpapers`].
pub fn random_below() -> impl FnMut(usize) -> usize {
    let state = RandomState::new();
    let mut counter = 0u64;
    move |n| {
        counter += 1;
        (state.hash_one(counter) % n.max(1) as u64) as usize
    }
}

/// The default validator: keeps folders the library factory can load.
pub fn library_wallpaper(paths: CommonPaths) -> impl FnMut(&Path) -> Option<PathBuf> {
    let factory = WallpaperLibraryFactory { paths };
    move |folder| {
        factory
            .create_from_directory(folder)
            .map(|_| folder.to_path_buf())
            .ok()
    }
}

/// Where one chosen wallpaper goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Primary,
    /// Index into the caller's display list.
    Display(usize),
}

/// The "Change wallpaper" item: what to set where. Empty means do nothing.
pub fn change_wallpaper<T: Clone>(
    wallpaper_dir: &Path,
    arrangement: WallpaperArrangement,
    displays: usize,
    validate: impl FnMut(&Path) -> Option<T>,
    below: impl FnMut(usize) -> usize,
) -> Vec<(Target, T)> {
    let per_display = arrangement == WallpaperArrangement::per;
    let single = matches!(
        arrangement,
        WallpaperArrangement::span | WallpaperArrangement::duplicate
    );
    let limit = if per_display {
        displays
    } else {
        usize::from(single)
    };
    let chosen = random_wallpapers(wallpaper_dir, limit, validate, below);
    if chosen.is_empty() {
        Vec::new()
    } else if per_display {
        // With fewer wallpapers than displays the first one is repeated.
        (0..displays)
            .map(|index| {
                let wallpaper = chosen.get(index).unwrap_or(&chosen[0]);
                (Target::Display(index), wallpaper.clone())
            })
            .collect()
    } else {
        vec![(Target::Primary, chosen[0].clone())]
    }
}

/// Which corner of the menu sits at the cursor, as `(align_right, align_bottom)`,
/// so that the menu opens away from the nearest screen corner.
/// `bounds` is the cursor's monitor as `(x, y, width, height)`.
pub fn popup_alignment(
    cursor: (i32, i32),
    bounds: (i32, i32, i32, i32),
    multiple_monitors: bool,
) -> (bool, bool) {
    if !multiple_monitors {
        return (true, true);
    }
    (
        // Upstream: left when `x < width * 0.5`, so odd sizes round up, not down.
        (cursor.0 - bounds.0) * 2 >= bounds.2,
        (cursor.1 - bounds.1) * 2 >= bounds.3,
    )
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use super::*;

    fn actions(menu: &Menu) -> Vec<Option<Action>> {
        menu.items().iter().map(|item| item.action).collect()
    }

    fn item(menu: &Menu, action: Action) -> Item {
        menu.items()
            .into_iter()
            .find(|item| item.action == Some(action))
            .unwrap()
    }

    #[test]
    fn menu_order_matches_upstream() {
        use Action::*;
        assert_eq!(
            actions(&Menu::new(false)),
            [
                Some(Open),
                None,
                Some(Close),
                Some(TogglePause),
                Some(Change),
                Some(Customise),
                None,
                Some(Update),
                None,
                Some(ReportBug),
                None,
                Some(Exit)
            ]
        );
    }

    #[test]
    fn packaged_menu_has_no_update_item_or_separator() {
        use Action::*;
        assert_eq!(
            actions(&Menu::new(true)),
            [
                Some(Open),
                None,
                Some(Close),
                Some(TogglePause),
                Some(Change),
                Some(Customise),
                None,
                Some(ReportBug),
                None,
                Some(Exit)
            ]
        );
    }

    #[test]
    fn update_status_decides_text_and_enabled_state() {
        let mut menu = Menu::new(false);
        assert_eq!(item(&menu, Action::Update).text_key, "TextUpdateChecking");
        assert!(!menu.allows(Action::Update));
        for (status, key, enabled) in [
            (AppUpdateStatus::notchecked, "TextUpdateChecking", false),
            (AppUpdateStatus::uptodate, "TextUpdateUptodate", false),
            (AppUpdateStatus::available, "TextUpdateAvailable", true),
            (AppUpdateStatus::invalid, "Fancy~", false),
            (AppUpdateStatus::error, "TextupdateCheckFail", true),
        ] {
            menu.update = status;
            let update = item(&menu, Action::Update);
            assert_eq!((update.text_key, update.enabled), (key, enabled));
        }
    }

    #[test]
    fn labels_are_looked_up_except_the_literal() {
        let mut menu = Menu::new(false);
        let lookup = |key: &str| format!("<{key}>");
        assert_eq!(item(&menu, Action::Exit).label(lookup), "<TextExit>");
        menu.update = AppUpdateStatus::invalid;
        assert_eq!(item(&menu, Action::Update).label(lookup), "Fancy~");
    }

    #[test]
    fn every_text_key_exists_in_upstream_resources() {
        let resx = include_str!("../../../src/Lively/Lively/Properties/Resources.resx");
        let mut menu = Menu::new(false);
        let mut keys = vec!["TextError"];
        for status in 0..5 {
            menu.update = AppUpdateStatus(status);
            keys.extend(menu.items().iter().map(|item| item.text_key));
        }
        for key in keys {
            if !key.is_empty() && key != NEWER_VERSION_LABEL {
                assert!(resx.contains(&format!("name=\"{key}\"")), "{key}");
            }
        }
    }

    #[test]
    fn ids_round_trip_and_ui_requests_match_the_runner() {
        for action in Action::ALL {
            assert_eq!(Action::from_id(action as u16), Some(action));
        }
        assert_eq!(Action::from_id(0), None);
        assert_eq!(
            Action::Customise.ui_request().unwrap(),
            UiRequest {
                launch_args: &["--trayWidget", "true"],
                running_line: "LM SHOWCUSTOMISEPANEL"
            }
        );
        assert_eq!(Action::Open.ui_request().unwrap().running_line, "WM SHOW");
        assert_eq!(
            Action::Update.ui_request().unwrap().launch_args,
            ["--appUpdate", "true"]
        );
        assert_eq!(Action::Exit.ui_request(), None);
    }

    #[derive(Clone, Default)]
    struct Fake(Rc<RefCell<Vec<String>>>);

    impl NotificationIcon for Fake {
        fn set(&mut self, visible: bool, paused: bool) -> io::Result<()> {
            self.0
                .borrow_mut()
                .push(format!("set visible={visible} grey={paused}"));
            Ok(())
        }
        fn balloon(&mut self, title: &str, message: &str, ms: u32) -> io::Result<()> {
            self.0
                .borrow_mut()
                .push(format!("balloon {title}: {message} {ms}"));
            Ok(())
        }
    }

    impl Fake {
        fn take(&self) -> Vec<String> {
            std::mem::take(&mut self.0.borrow_mut())
        }
    }

    #[test]
    fn pause_state_checks_the_item_and_greys_the_icon() {
        let fake = Fake::default();
        let mut tray = Tray::new(fake.clone(), false, true);
        tray.refresh().unwrap();
        tray.set_paused(true).unwrap();
        assert!(item(tray.menu(), Action::TogglePause).checked);
        tray.set_paused(false).unwrap();
        assert!(!item(tray.menu(), Action::TogglePause).checked);
        assert_eq!(
            fake.take(),
            [
                "set visible=true grey=false",
                "set visible=true grey=true",
                "set visible=true grey=false"
            ]
        );
    }

    #[test]
    fn visibility_follows_the_setting_and_drop_removes_the_icon() {
        let fake = Fake::default();
        {
            let mut tray = Tray::new(fake.clone(), false, false);
            tray.refresh().unwrap();
            tray.set_visible(true).unwrap();
            tray.refresh().unwrap();
        }
        assert_eq!(
            fake.take(),
            [
                "set visible=false grey=false",
                "set visible=true grey=false",
                "set visible=true grey=false",
                "set visible=false grey=false"
            ]
        );
    }

    #[test]
    fn customise_is_enabled_only_with_a_property_file() {
        let mut tray = Tray::new(Fake::default(), false, false);
        assert!(!tray.menu().allows(Action::Customise));
        tray.wallpapers_changed([None, Some("LivelyProperties.json")]);
        assert!(tray.menu().allows(Action::Customise));
        tray.wallpapers_changed([None, None]);
        assert!(!tray.menu().allows(Action::Customise));
        tray.wallpapers_changed([]);
        assert!(!tray.menu().allows(Action::Customise));
    }

    #[test]
    fn wallpaper_errors_show_only_while_the_ui_is_hidden() {
        let fake = Fake::default();
        let mut tray = Tray::new(fake.clone(), false, true);
        tray.wallpaper_error(true, "Error", "gone").unwrap();
        assert!(fake.take().is_empty());
        tray.wallpaper_error(false, "Error", "gone").unwrap();
        assert_eq!(fake.take(), ["balloon Error: gone 4000"]);
    }

    #[test]
    fn update_balloon_shows_once_per_run() {
        let fake = Fake::default();
        let mut tray = Tray::new(fake.clone(), false, true);
        tray.update_checked(AppUpdateStatus::uptodate, false, "new")
            .unwrap();
        tray.update_checked(AppUpdateStatus::available, false, "new")
            .unwrap();
        tray.update_checked(AppUpdateStatus::available, false, "new")
            .unwrap();
        assert_eq!(fake.take(), ["balloon Lively Wallpaper: new 4000"]);
    }

    #[test]
    fn update_seen_in_the_ui_uses_up_the_balloon() {
        let fake = Fake::default();
        let mut tray = Tray::new(fake.clone(), false, true);
        tray.update_checked(AppUpdateStatus::available, true, "new")
            .unwrap();
        tray.update_checked(AppUpdateStatus::available, false, "new")
            .unwrap();
        assert!(fake.take().is_empty());
    }

    fn library(folders: &[&str]) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        for folder in folders {
            std::fs::create_dir_all(root.path().join(folder)).unwrap();
        }
        root
    }

    fn keep(folder: &Path) -> Option<String> {
        let name = folder.file_name().unwrap().to_string_lossy().into_owned();
        (name != "broken").then_some(name)
    }

    #[test]
    fn random_choice_uses_both_folders_and_skips_broken_ones() {
        let root = library(&["wallpapers/a", "wallpapers/broken", "SaveData/wptmp/b"]);
        std::fs::write(root.path().join("wallpapers/file.txt"), "not a folder").unwrap();
        let mut chosen = random_wallpapers(root.path(), 10, keep, random_below());
        chosen.sort();
        assert_eq!(chosen, ["a", "b"]);
        assert_eq!(
            random_wallpapers(root.path(), 1, keep, random_below()).len(),
            1
        );
    }

    #[test]
    fn default_validator_loads_only_real_wallpaper_folders() {
        let root = library(&["wallpapers/good", "wallpapers/empty"]);
        std::fs::write(
            root.path().join("wallpapers/good/LivelyInfo.json"),
            r#"{"Title":"t","FileName":"index.html","Type":1}"#,
        )
        .unwrap();
        let paths = CommonPaths::new(root.path().join("profile"), root.path());
        let chosen = random_wallpapers(root.path(), 9, library_wallpaper(paths), random_below());
        assert_eq!(chosen, [root.path().join("wallpapers").join("good")]);
    }

    #[test]
    fn per_display_gives_different_wallpapers_and_repeats_the_first() {
        let root = library(&["wallpapers/a", "wallpapers/b"]);
        let set = change_wallpaper(
            root.path(),
            WallpaperArrangement::per,
            4,
            keep,
            random_below(),
        );
        let targets: Vec<_> = set.iter().map(|(target, _)| *target).collect();
        assert_eq!(targets, [0, 1, 2, 3].map(Target::Display));
        assert_ne!(set[0].1, set[1].1);
        assert_eq!(set[2].1, set[0].1);
        assert_eq!(set[3].1, set[0].1);
    }

    #[test]
    fn span_and_duplicate_set_one_wallpaper_or_nothing() {
        let root = library(&["wallpapers/a", "wallpapers/b"]);
        let empty = library(&[]);
        for arrangement in [WallpaperArrangement::span, WallpaperArrangement::duplicate] {
            let set = change_wallpaper(root.path(), arrangement, 3, keep, random_below());
            assert_eq!(set.len(), 1);
            assert_eq!(set[0].0, Target::Primary);
            assert!(
                change_wallpaper(empty.path(), arrangement, 3, keep, random_below()).is_empty()
            );
        }
    }

    #[test]
    fn menu_opens_away_from_the_nearest_corner() {
        let left_monitor = (-1920, 0, 1920, 1080);
        assert_eq!(
            popup_alignment((-10, 900), left_monitor, true),
            (true, true)
        );
        assert_eq!(
            popup_alignment((-1900, 10), left_monitor, true),
            (false, false)
        );
        assert_eq!(
            popup_alignment((-10, 10), left_monitor, true),
            (true, false)
        );
        assert_eq!(
            popup_alignment((-1900, 900), left_monitor, true),
            (false, true)
        );
        assert_eq!(
            popup_alignment((5, 5), (0, 0, 100, 100), false),
            (true, true)
        );
        // The middle itself counts as the right and bottom half; on an odd size
        // the middle is between two pixels (`x < 960.5` is left).
        assert_eq!(
            popup_alignment((-960, 540), left_monitor, true),
            (true, true)
        );
        assert_eq!(
            popup_alignment((-961, 539), left_monitor, true),
            (false, false)
        );
        assert_eq!(
            popup_alignment((960, 540), (0, 0, 1921, 1081), true),
            (false, false)
        );
        assert_eq!(
            popup_alignment((961, 541), (0, 0, 1921, 1081), true),
            (true, true)
        );
    }
}
