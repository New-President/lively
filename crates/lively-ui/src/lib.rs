//! UI-independent state and commands. No Slint types cross this boundary.
pub mod app_rules;
pub mod apps;
pub mod changelog_webview;
pub mod core_commands;
pub mod events;
pub mod eyedropper;
pub mod gallery;
pub mod imports;
pub mod library;
pub mod live_preview;
pub mod localization;
pub mod music_exclusion;
pub mod pickers;
pub mod preview;
pub mod property_target;
pub mod screensaver;
pub mod settings_controls;
pub mod settings_effects;
pub mod settings_environment;
pub mod shell;
pub mod shell_image;
pub mod themes;
pub mod thumbnails;
#[cfg(windows)]
pub mod title_bar;
pub mod wallpaper_dir;
pub mod webview;
pub mod worker;
use lively_models::{ControlModel, LivelyProperties, SettingsModel};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

/// The folders of the running product: `explicit`, else `LIVELY_DATA_DIR`, else
/// the identity's own profile. An isolated folder keeps its cache inside itself.
pub fn profile_paths(explicit: Option<&Path>) -> Result<lively_common::CommonPaths, UiError> {
    lively_common::Profile::resolve(explicit)
        .map(|profile| profile.paths())
        .map_err(|error| UiError(error.to_string()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiError(pub String);
impl From<serde_json::Error> for UiError {
    fn from(value: serde_json::Error) -> Self {
        Self(value.to_string())
    }
}
/// A synchronous boundary invoked on the IPC worker, never on the UI thread.
pub trait CoreConnection {
    fn settings(&mut self) -> Result<SettingsModel, UiError>;
    fn save_settings(&mut self, value: &SettingsModel) -> Result<(), UiError>;
    fn property(&mut self, wallpaper: &str, display: &str, message: Value) -> Result<(), UiError>;
}
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LibraryEntry {
    pub id: String,
    pub title: String,
    pub author: String,
    pub description: String,
    pub tags: Vec<String>,
    pub thumbnail: Option<String>,
    /// The animated preview clip, when the wallpaper ships one.
    pub preview: Option<String>,
    /// `LivelyInfo.Type`.
    pub kind: i32,
    pub website: String,
    /// The main file, or the link of a web item.
    pub file: String,
    pub customisable: bool,
    /// The files live outside the library (`IsAbsolutePath`).
    pub external: bool,
    /// The gallery `Id`; not empty marks a subscription.
    pub gallery_id: String,
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum SortOrder {
    #[default]
    Title,
    Author,
}
/// The line under a wallpaper's title: what it is about, or who made it.
pub fn note(entry: &LibraryEntry) -> &str {
    entry
        .description
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or(entry.author.trim())
}
/// The kinds of wallpaper the library can be narrowed to, in the order they are offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Category {
    Video,
    Website,
    Picture,
    Application,
}
impl Category {
    pub fn of(kind: i32) -> Self {
        use lively_models::WallpaperType as Type;
        match Type(kind) {
            Type::video | Type::videostream => Self::Video,
            Type::web | Type::webaudio | Type::url => Self::Website,
            Type::picture | Type::gif => Self::Picture,
            _ => Self::Application,
        }
    }
    /// The text of the upstream catalogue that names it.
    pub fn resource(self) -> &'static str {
        match self {
            Self::Video => "TextVideo",
            Self::Website => "Website.Header",
            Self::Picture => "TextPicture",
            Self::Application => "Application.Text",
        }
    }
}
#[derive(Debug, Default)]
pub struct LibraryViewModel {
    pub entries: Vec<LibraryEntry>,
    pub query: String,
    pub sort: SortOrder,
    /// Only this kind; `None`: all.
    pub category: Option<Category>,
}
impl LibraryViewModel {
    /// The kinds the library holds, each with its number of items.
    pub fn categories(&self) -> std::collections::BTreeMap<Category, usize> {
        let mut found = std::collections::BTreeMap::new();
        for entry in &self.entries {
            *found.entry(Category::of(entry.kind)).or_default() += 1;
        }
        found
    }
    pub fn filtered(&self) -> Vec<&LibraryEntry> {
        let query = self.query.to_lowercase();
        // A kind the library has no more of is no filter.
        let chosen = self
            .category
            .filter(|kind| self.entries.iter().any(|e| *kind == Category::of(e.kind)));
        let mut entries: Vec<_> = self
            .entries
            .iter()
            .filter(|e| chosen.is_none_or(|kind| kind == Category::of(e.kind)))
            .filter(|e| {
                query.trim().is_empty()
                    || e.title.to_lowercase().contains(&query)
                    || e.description.to_lowercase().contains(&query)
                    || e.tags.iter().any(|tag| tag.to_lowercase().contains(&query))
            })
            .collect();
        match self.sort {
            SortOrder::Title => {
                entries.sort_by(|left, right| compare_library_text(&left.title, &right.title));
            }
            SortOrder::Author => {
                entries.sort_by_cached_key(|entry| (entry.author.to_lowercase(), entry.id.clone()));
            }
        }
        entries
    }
}
/// The upstream collection compares strings in the current culture.
#[cfg(windows)]
fn compare_library_text(left: &str, right: &str) -> std::cmp::Ordering {
    use windows::Win32::Globalization::{
        COMPARE_STRING_FLAGS, CSTR_EQUAL, CSTR_GREATER_THAN, CSTR_LESS_THAN, CompareStringEx,
    };
    let wide = |text: &str| text.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    // SAFETY: the strings outlive the call, null locale selects the user's default,
    // and no optional version, reserved pointer or handle is used.
    match unsafe {
        CompareStringEx(
            windows::core::PCWSTR::null(),
            COMPARE_STRING_FLAGS(0),
            &wide(left),
            &wide(right),
            None,
            None,
            None,
        )
    } {
        CSTR_LESS_THAN => std::cmp::Ordering::Less,
        CSTR_EQUAL => std::cmp::Ordering::Equal,
        CSTR_GREATER_THAN => std::cmp::Ordering::Greater,
        _ => left.cmp(right),
    }
}

#[cfg(not(windows))]
fn compare_library_text(left: &str, right: &str) -> std::cmp::Ordering {
    left.to_lowercase().cmp(&right.to_lowercase())
}

pub struct SettingsViewModel<C> {
    pub core: C,
    pub settings: SettingsModel,
}
impl<C: CoreConnection> SettingsViewModel<C> {
    pub fn load(mut core: C) -> Result<Self, UiError> {
        let settings = core.settings()?;
        Ok(Self { core, settings })
    }
    /// Validate and persist a complete candidate before changing local state.
    pub fn edit(&mut self, key: &str, value: Value) -> Result<(), UiError> {
        let mut candidate = serde_json::to_value(&self.settings)?;
        if candidate.get(key).is_none() {
            return Err(UiError(format!("Unknown settings field: {key}")));
        }
        candidate[key] = value;
        let candidate = serde_json::from_value(candidate)?;
        self.core.save_settings(&candidate)?;
        self.settings = candidate;
        Ok(())
    }
}
/// The selection that follows deleting a file of a folder control.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileDeletion {
    /// Another file was deleted; the selection stays.
    Keep,
    /// The selected file was deleted; this one takes its place.
    Select(String),
    /// The selected file was the only one; nothing is selected.
    Clear,
}
/// Ordered property controls, with independent per-display state.
#[derive(Debug, Clone)]
pub struct CustomiseViewModel {
    pub wallpaper: String,
    pub display: String,
    pub controls: LivelyProperties,
    pub folder_items: BTreeMap<String, Vec<String>>,
    /// `controls` with the texts of the UI language; empty until `localize`.
    pub shown: LivelyProperties,
    /// Picture of each folder control's selected file.
    pub folder_previews: BTreeMap<String, thumbnails::Thumbnail>,
    defaults: LivelyProperties,
    copy_path: Option<std::path::PathBuf>,
}
impl CustomiseViewModel {
    pub fn new(wallpaper: String, display: String, controls: LivelyProperties) -> Self {
        Self {
            wallpaper,
            display,
            defaults: controls.clone(),
            copy_path: None,
            controls,
            folder_items: BTreeMap::new(),
            shown: Default::default(),
            folder_previews: BTreeMap::new(),
        }
    }
    /// Read the translations in `localization` for `code` (PROP-14): the
    /// wallpaper's own `LivelyProperties.loc.json`, or the default media
    /// controls' for a video, gif or picture. Only the shown texts change;
    /// values and the stored copy stay as they are.
    pub fn localize(&mut self, localization: &Path, code: &str) {
        self.shown = self.controls.clone();
        lively_common::properties::localize_controls_from_file(&mut self.shown, localization, code);
    }
    /// Folder controls whose saved file is gone, with the file that takes its
    /// place (PROP-32).
    pub fn missing_selections(&self) -> Vec<(String, String)> {
        self.controls
            .iter()
            .filter_map(|(name, control)| {
                let ControlModel::FolderDropdownModel(folder) = control else {
                    return None;
                };
                let selected = folder.value.as_ref()?;
                let files = self.folder_items.get(name)?;
                let first = files.first()?;
                (!files.contains(selected)).then(|| (name.clone(), first.clone()))
            })
            .collect()
    }
    /// The selected file of a folder control, and the one to select when it
    /// is deleted: the next, else the previous (PROP-35).
    pub fn selected_file(
        &self,
        name: &str,
    ) -> Result<(std::path::PathBuf, Option<String>), UiError> {
        let Some(ControlModel::FolderDropdownModel(folder)) = self.controls.get(name) else {
            return Err(UiError("Not a folder control".into()));
        };
        let selected = folder
            .value
            .clone()
            .ok_or_else(|| UiError("No file is selected".into()))?;
        match self.deletion(name, &selected)? {
            (path, FileDeletion::Select(file)) => Ok((path, Some(file))),
            (path, _) => Ok((path, None)),
        }
    }
    /// What deleting `file` of a folder control does (PROP-35). Any file in the
    /// list can go, as upstream's button on each row. Deleting the selected file
    /// selects the next one, else the previous one, else none; deleting another
    /// file leaves the selection alone. A name that is not in the list is refused.
    pub fn deletion(
        &self,
        name: &str,
        file: &str,
    ) -> Result<(std::path::PathBuf, FileDeletion), UiError> {
        let Some(ControlModel::FolderDropdownModel(folder)) = self.controls.get(name) else {
            return Err(UiError("Not a folder control".into()));
        };
        let files = self.folder_items.get(name).map_or(&[][..], Vec::as_slice);
        let index = files
            .iter()
            .position(|listed| listed == file)
            .ok_or_else(|| UiError(format!("{file} is not in the folder list")))?;
        let after = if folder.value.as_deref() != Some(file) {
            FileDeletion::Keep
        } else {
            files
                .get(index + 1)
                .or_else(|| index.checked_sub(1).and_then(|i| files.get(i)))
                .map_or(FileDeletion::Clear, |next| {
                    FileDeletion::Select(next.clone())
                })
        };
        let path = property_asset_directory(
            Path::new(&self.wallpaper),
            folder.folder.as_deref().unwrap_or_default(),
        )?
        .join(&files[index]);
        lively_common::file_util::reject_link(&path).map_err(|e| UiError(e.to_string()))?;
        Ok((path, after))
    }
    /// Forget a folder control's selection and store the copy.
    pub fn clear_selection(&mut self, name: &str) -> Result<(), UiError> {
        if let Some(ControlModel::FolderDropdownModel(folder)) = self.controls.get_mut(name) {
            folder.value = None;
        }
        if let Some(path) = &self.copy_path {
            lively_common::JsonStorage::store(path, &self.controls)
                .map_err(|e| UiError(e.to_string()))?;
        }
        Ok(())
    }
    /// Shell pictures of the selected files (PROP-31). Pictures and GIFs are
    /// decoded directly; other files (such as videos) load a shell thumbnail
    /// and cache it under `temp\folderDropdown\<key>\<file>.png` keyed by both
    /// wallpaper and source file path when a temp directory is provided.
    pub fn refresh_previews_in(&mut self, temp_dir: Option<&Path>) {
        let wallpaper = self.wallpaper.as_str();
        self.folder_previews = self
            .controls
            .keys()
            .filter_map(|name| {
                let (path, _) = self.selected_file(name).ok()?;
                let picture = folder_entry_preview(&path, temp_dir, wallpaper)?;
                Some((name.clone(), picture))
            })
            .collect();
    }
    /// Load the exact running copy, or a core-compatible index/span/duplicate copy.
    pub fn load_at(
        wallpaper: String,
        display: String,
        source: &Path,
        path: &Path,
    ) -> Result<Self, UiError> {
        let defaults: LivelyProperties =
            lively_common::JsonStorage::load(source).map_err(|e| UiError(e.to_string()))?;
        let same_file = source == path
            || (path.exists()
                && std::fs::canonicalize(source).ok() == std::fs::canonicalize(path).ok());
        if same_file {
            return Err(UiError(
                "Property copy must differ from the original source".into(),
            ));
        }
        let controls: LivelyProperties = if path.exists() {
            lively_common::JsonStorage::load(path).map_err(|e| UiError(e.to_string()))?
        } else {
            lively_common::JsonStorage::store(path, &defaults)
                .map_err(|e| UiError(e.to_string()))?;
            defaults.clone()
        };
        // One unknown type fails the whole file, with the converter's message
        // (LivelyControlModelConverter.cs:34).
        if let Some(ControlModel::Unknown(control)) = defaults
            .values()
            .chain(controls.values())
            .find(|control| matches!(control, ControlModel::Unknown(_)))
        {
            let kind = control.get("type").and_then(Value::as_str).unwrap_or("");
            return Err(UiError(format!("Control type '{kind}' is not supported.")));
        }
        Ok(Self {
            wallpaper,
            display,
            controls,
            defaults,
            copy_path: Some(path.to_path_buf()),
            folder_items: BTreeMap::new(),
            shown: Default::default(),
            folder_previews: BTreeMap::new(),
        })
    }
    pub fn change(
        &mut self,
        core: &mut impl CoreConnection,
        name: &str,
        value: Value,
    ) -> Result<(), UiError> {
        let control = self
            .controls
            .get(name)
            .ok_or_else(|| UiError(format!("Unknown property: {name}")))?;
        let mut candidate = serde_json::to_value(control)?;
        candidate["value"] = value.clone();
        let candidate: ControlModel = serde_json::from_value(candidate)?;
        if &candidate == control && !matches!(candidate, ControlModel::ButtonModel(_)) {
            return Ok(());
        }
        let kind = match &candidate {
            ControlModel::SliderModel(v) => {
                if !v.value.is_finite() || v.value < v.min || v.value > v.max {
                    return Err(UiError("Slider outside bounds".into()));
                }
                12
            }
            ControlModel::TextboxModel(_) => 13,
            ControlModel::DropdownModel(v) => {
                validate_index(v.value, v.items.as_deref())?;
                14
            }
            ControlModel::FolderDropdownModel(v) => {
                let file = v
                    .value
                    .as_deref()
                    .ok_or_else(|| UiError("Missing folder selection".into()))?;
                let folder = v.folder.as_deref().unwrap_or_default();
                lively_common::archive::safe_relative_path(
                    format!("{folder}/{file}").trim_start_matches('/'),
                )
                .map_err(|e| UiError(e.to_string()))?;
                15
            }
            ControlModel::ButtonModel(_) => 16,
            ControlModel::ColorPickerModel(v) => {
                let hex = v
                    .value
                    .as_deref()
                    .unwrap_or_default()
                    .strip_prefix('#')
                    .unwrap_or_default();
                if ![6, 8].contains(&hex.len()) || !hex.bytes().all(|byte| byte.is_ascii_hexdigit())
                {
                    return Err(UiError("Use a color in #RRGGBB or #AARRGGBB format".into()));
                }
                17
            }
            ControlModel::CheckboxModel(_) => 18,
            ControlModel::ScalerDropdownModel(v) => {
                validate_index(v.value, v.items.as_deref())?;
                19
            }
            ControlModel::LabelModel(_) => return Err(UiError("Labels are read only".into())),
            ControlModel::Unknown(_) => return Err(UiError("Unsupported property control".into())),
        };
        let mut message = json!({"Type":kind,"Name":name});
        if kind != 16 {
            message["Value"] = if let ControlModel::FolderDropdownModel(v) = &candidate {
                json!(
                    format!(
                        "{}/{}",
                        v.folder.as_deref().unwrap_or_default(),
                        v.value.as_deref().unwrap_or_default()
                    )
                    .trim_start_matches('/')
                    .replace('/', "\\")
                )
            } else {
                value
            };
        }
        if let ControlModel::SliderModel(v) = &candidate {
            message["Step"] = json!(v.step);
        }
        if kind == 16 {
            message["IsDefault"] = json!(false);
        }
        core.property(&self.wallpaper, &self.display, message)?;
        let mut controls = self.controls.clone();
        controls.insert(name.into(), candidate);
        if let Some(path) = &self.copy_path {
            lively_common::JsonStorage::store(path, &controls)
                .map_err(|e| UiError(e.to_string()))?;
        }
        self.controls = controls;
        Ok(())
    }
    pub fn reset(&mut self, core: &mut impl CoreConnection) -> Result<(), UiError> {
        core.property(
            &self.wallpaper,
            &self.display,
            json!({"Type":16,"Name":"lively_default_settings_reload","IsDefault":true}),
        )?;
        if let Some(path) = &self.copy_path {
            lively_common::JsonStorage::store(path, &self.defaults)
                .map_err(|e| UiError(e.to_string()))?;
        }
        self.controls = self.defaults.clone();
        Ok(())
    }
    pub fn refresh_folder_items(&mut self) -> Result<(), UiError> {
        self.folder_items.clear();
        for (name, control) in &self.controls {
            if let ControlModel::FolderDropdownModel(folder) = control {
                let directory = property_asset_directory(
                    Path::new(&self.wallpaper),
                    folder.folder.as_deref().unwrap_or_default(),
                )?;
                let mut files = Vec::new();
                // A missing folder is created, so that files can be added.
                if !directory.exists() && Path::new(&self.wallpaper).is_dir() {
                    std::fs::create_dir_all(&directory).map_err(|e| UiError(e.to_string()))?;
                }
                if directory.exists() {
                    lively_common::file_util::reject_link(&directory)
                        .map_err(|e| UiError(e.to_string()))?;
                    for entry in
                        std::fs::read_dir(&directory).map_err(|e| UiError(e.to_string()))?
                    {
                        let path = entry.map_err(|e| UiError(e.to_string()))?.path();
                        if path.is_file()
                            && matches_filter(&path, folder.filter.as_deref().unwrap_or("*"))
                        {
                            lively_common::file_util::reject_link(&path)
                                .map_err(|e| UiError(e.to_string()))?;
                            files.push(
                                path.file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .into_owned(),
                            );
                        }
                    }
                }
                files.sort_by_key(|file| file.to_lowercase());
                self.folder_items.insert(name.clone(), files);
            }
        }
        Ok(())
    }
    /// Copy selected assets into this wallpaper, reserving names without overwrite.
    pub fn import_folder_files(
        &mut self,
        name: &str,
        sources: &[std::path::PathBuf],
    ) -> Result<Option<String>, UiError> {
        let Some(ControlModel::FolderDropdownModel(control)) = self.controls.get(name) else {
            return Err(UiError("Not a folder control".into()));
        };
        let selected = control.value.clone();
        let destination = property_asset_directory(
            Path::new(&self.wallpaper),
            control.folder.as_deref().unwrap_or_default(),
        )?;
        std::fs::create_dir_all(&destination).map_err(|e| UiError(e.to_string()))?;
        lively_common::file_util::reject_link(&destination).map_err(|e| UiError(e.to_string()))?;
        let mut copied = Vec::new();
        for source in sources {
            if !matches_filter(source, control.filter.as_deref().unwrap_or("*")) {
                return Err(UiError(format!(
                    "File does not match this control's filter: {}",
                    source.display()
                )));
            }
            let name = source
                .file_name()
                .ok_or_else(|| UiError("File has no name".into()))?;
            let target = lively_common::file_util::next_available_filename(&destination.join(name));
            let mut input = std::fs::File::open(source).map_err(|e| UiError(e.to_string()))?;
            let mut output = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&target)
                .map_err(|e| UiError(e.to_string()))?;
            std::io::copy(&mut input, &mut output).map_err(|e| UiError(e.to_string()))?;
            copied.push(
                target
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            );
        }
        self.refresh_folder_items()?;
        Ok(if sources.len() == 1 || selected.is_none() {
            copied.pop()
        } else {
            selected
        })
    }
}
fn property_asset_directory(wallpaper: &Path, folder: &str) -> Result<std::path::PathBuf, UiError> {
    let relative =
        lively_common::archive::safe_relative_path(folder).map_err(|e| UiError(e.to_string()))?;
    let path = wallpaper.join(relative);
    for ancestor in path.ancestors() {
        if ancestor.exists() {
            lively_common::file_util::reject_link(ancestor).map_err(|e| UiError(e.to_string()))?;
        }
    }
    Ok(path)
}
fn matches_filter(path: &Path, filter: &str) -> bool {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    filter.split('|').any(|pattern| {
        let pattern = pattern.trim().to_lowercase();
        pattern == "*"
            || pattern == "*.*"
            || pattern
                .strip_prefix('*')
                .map_or(name == pattern, |suffix| name.ends_with(suffix))
    })
}
fn validate_index(value: i32, items: Option<&[String]>) -> Result<(), UiError> {
    if value < 0 || items.is_some_and(|items| value as usize >= items.len()) {
        return Err(UiError("Invalid selection".into()));
    }
    Ok(())
}
/// Loads English plus one culture. No other language dictionaries are retained.
#[derive(Clone, Debug)]
pub struct Resources {
    pub right_to_left: bool,
    english: BTreeMap<String, String>,
    active: BTreeMap<String, String>,
}
impl Resources {
    pub fn load(directory: &Path, culture: &str) -> Result<Self, UiError> {
        if !culture
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err(UiError("Invalid culture".into()));
        }
        let read = |path: &Path| -> Result<_, UiError> {
            let bytes = std::fs::read(path).map_err(|e| UiError(e.to_string()))?;
            Ok(serde_json::from_slice(&bytes)?)
        };
        let english = read(&directory.join("en-US.json"))?;
        let path = directory.join(format!("{culture}.json"));
        let active = if culture != "en-US" && path.exists() {
            read(&path)?
        } else {
            BTreeMap::new()
        };
        let language = culture.split('-').next().unwrap_or_default();
        Ok(Self {
            right_to_left: matches!(
                language.to_ascii_lowercase().as_str(),
                "ar" | "fa" | "he" | "ur"
            ),
            english,
            active,
        })
    }
    pub fn get<'a>(&'a self, key: &'a str) -> &'a str {
        self.active
            .get(key)
            .filter(|s| !s.is_empty())
            .or_else(|| self.english.get(key))
            .map_or(key, String::as_str)
    }
    pub fn contains(&self, key: &str) -> bool {
        self.english.contains_key(key)
    }
}
#[derive(Debug, Default, PartialEq, Eq)]
pub struct StartArgs {
    pub tray_widget: bool,
    pub app_update: bool,
}
impl StartArgs {
    /// The page the window opens on (App.xaml.cs:88-119): the tray widget's flag wins over
    /// the update flag, opening directly into standalone Customise; neither leaves the library.
    pub fn start_page(&self) -> Option<&'static str> {
        if self.tray_widget {
            Some("Customise")
        } else if self.app_update {
            Some("Updates")
        } else {
            None
        }
    }
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, UiError> {
        let mut result = Self::default();
        let mut args = args.into_iter().peekable();
        while let Some(arg) = args.next() {
            let target = match arg.as_str() {
                "--trayWidget" => &mut result.tray_widget,
                "--appUpdate" => &mut result.app_update,
                _ => return Err(UiError(format!("Unknown argument: {arg}"))),
            };
            *target = match args.peek().map(String::as_str) {
                Some("true") => {
                    args.next();
                    true
                }
                Some("false") => {
                    args.next();
                    false
                }
                _ => true,
            };
        }
        Ok(result)
    }
}

/// Notifications preserve the core's error category and diagnostic detail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    pub category: i32,
    pub title: &'static str,
    pub detail: String,
    pub help: Option<&'static str>,
}
impl Notification {
    pub fn core(category: i32, detail: String) -> Self {
        let (title, help) = match category {
            0 => (
                "Failed to set desktop wallpaper",
                Some("https://github.com/rocksdanister/lively/wiki/Common-Problems"),
            ),
            1 => ("Wallpaper not found", None),
            2 => ("Wallpaper player failed", None),
            3 => ("Wallpaper player not found", None),
            4 => (
                "Media codec missing",
                Some("https://github.com/rocksdanister/lively/wiki/Video-Guide"),
            ),
            5 => ("Wallpaper is not allowed", None),
            6 => ("Display not found", None),
            8 => (
                "Microsoft Edge WebView2 is required",
                Some("https://developer.microsoft.com/microsoft-edge/webview2/"),
            ),
            9 => ("Wallpaper file error", None),
            _ => ("Something went wrong", None),
        };
        Self {
            category,
            title,
            detail,
            help,
        }
    }
}

/// Independent property selections for each display. Switching never aliases data.
#[derive(Default)]
pub struct DisplayProperties {
    pub copies: BTreeMap<String, LivelyProperties>,
}
impl DisplayProperties {
    pub fn select(&mut self, display: &str, original: &LivelyProperties) -> &mut LivelyProperties {
        self.copies
            .entry(display.into())
            .or_insert_with(|| original.clone())
    }
}

/// Release resources sit beside the executable. Development may use the source tree.
pub fn resource_directory() -> Result<std::path::PathBuf, UiError> {
    let directory = std::env::current_exe()
        .map_err(|e| UiError(e.to_string()))?
        .parent()
        .ok_or_else(|| UiError("Executable has no parent directory".into()))?
        .join("resources");
    if directory.is_dir() {
        return Ok(directory);
    }
    #[cfg(debug_assertions)]
    {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources");
        if source.is_dir() {
            return Ok(source);
        }
    }
    Err(UiError(format!(
        "Missing resource directory: {}",
        directory.display()
    )))
}

/// Compute a stable cache path under `temp\folderDropdown\` keyed by both the wallpaper path and
/// the source file path so per-display property copies (e.g. `...\1\LivelyProperties.json`) and
/// identical filenames across wallpapers never collide (`PROP-31`).
pub fn folder_dropdown_cache_path(
    temp_dir: &Path,
    wallpaper: &str,
    path: &Path,
) -> Option<std::path::PathBuf> {
    let name = path.file_name()?.to_str()?;
    let wp_path = Path::new(wallpaper);
    let wp_label = wp_path
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("wallpaper");
    let canonical_wp = std::fs::canonicalize(wp_path)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| wallpaper.to_owned());
    let canonical_file = std::fs::canonicalize(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .into_owned();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in canonical_wp
        .bytes()
        .chain([0])
        .chain(canonical_file.bytes())
    {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    Some(
        temp_dir
            .join("folderDropdown")
            .join(format!("{wp_label}-{hash:016x}"))
            .join(format!("{name}.png")),
    )
}

fn folder_dropdown_sig_path(cache_path: &Path) -> std::path::PathBuf {
    let mut name = cache_path.as_os_str().to_os_string();
    name.push(".sig");
    std::path::PathBuf::from(name)
}

fn folder_dropdown_source_sig(path: &Path) -> Option<String> {
    use std::io::Read;
    let meta = std::fs::metadata(path).ok()?;
    let mtime_nanos = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0u128, |d| d.as_nanos());
    let mut head = [0u8; 4096];
    let n = std::fs::File::open(path)
        .ok()
        .and_then(|mut f| f.read(&mut head).ok())
        .unwrap_or(0);
    // FNV-1a 64-bit over the first 4 KiB catches same-size, same-tick replacements.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in &head[..n] {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    Some(format!("{}:{mtime_nanos}:{hash:016x}", meta.len()))
}

/// Remove any cached folder-dropdown thumbnail (and its freshness signature) for `path`.
pub fn invalidate_folder_dropdown_cache(temp_dir: Option<&Path>, wallpaper: &str, path: &Path) {
    if let Some(cache_path) = temp_dir.and_then(|t| folder_dropdown_cache_path(t, wallpaper, path))
    {
        let _ = std::fs::remove_file(&cache_path);
        let _ = std::fs::remove_file(folder_dropdown_sig_path(&cache_path));
    }
}

/// PROP-31: folder dropdown preview — pictures/GIFs decode directly; other files
/// (such as videos) load a Windows shell thumbnail and cache it under
/// `temp\folderDropdown\<wallpaper>-<hash>\<file>.png`, invalidating the cache
/// whenever the source file changes.
fn folder_entry_preview(
    path: &Path,
    temp_dir: Option<&Path>,
    wallpaper: &str,
) -> Option<thumbnails::Thumbnail> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    let is_image = matches!(
        ext.as_deref(),
        Some("png" | "jpg" | "jpeg" | "bmp" | "gif" | "webp" | "ico" | "tif" | "tiff")
    );
    if is_image {
        return thumbnails::decode(path, 96, 96)
            .ok()
            .or_else(|| shell_image::load(path, 96, false).ok());
    }
    let cache_path = temp_dir.and_then(|temp| folder_dropdown_cache_path(temp, wallpaper, path));
    let source_sig = folder_dropdown_source_sig(path);
    if let Some(cached) = cache_path.as_deref().filter(|p| p.is_file()) {
        let sig_path = folder_dropdown_sig_path(cached);
        let fresh = match (
            source_sig.as_deref(),
            std::fs::read_to_string(&sig_path).ok(),
        ) {
            (Some(current), Some(stored)) => stored.trim() == current,
            _ => {
                // Legacy cache without a .sig sidecar: treat as fresh only if cached >= source mtime.
                match (
                    std::fs::metadata(cached).and_then(|m| m.modified()),
                    std::fs::metadata(path).and_then(|m| m.modified()),
                ) {
                    (Ok(c_t), Ok(s_t)) => c_t >= s_t,
                    _ => false,
                }
            }
        };
        if fresh {
            if let Ok(thumb) = thumbnails::decode(cached, 96, 96) {
                return Some(thumb);
            }
        } else {
            let _ = std::fs::remove_file(cached);
            let _ = std::fs::remove_file(&sig_path);
        }
    }
    let thumb = shell_image::load(path, 96, false).ok()?;
    if let Some(dest) = cache_path
        && let Some(parent) = dest.parent()
        && std::fs::create_dir_all(parent).is_ok()
        && let Some(img) =
            image::RgbaImage::from_raw(thumb.width, thumb.height, thumb.rgba.to_vec())
        && img.save(&dest).is_ok()
        && let Some(sig) = source_sig
    {
        let _ = std::fs::write(folder_dropdown_sig_path(&dest), sig);
    }
    Some(thumb)
}

/// UI-26: customise dialog title cut to 35 characters with ellipsis (`DialogService.cs:149`).
pub fn customise_title(title: &str) -> String {
    if title.chars().count() > 35 {
        let prefix: String = title.chars().take(35).collect();
        format!("{prefix}...")
    } else {
        title.to_owned()
    }
}

/// UI-03: persisted main-window bounds stored under `<data_root>/ui_bounds.json`.
pub const UI_BOUNDS_FILE: &str = "ui_bounds.json";

/// UI-03: load previously saved window bounds from `data_root/ui_bounds.json`, ignoring invalid
/// or zero-sized entries.
pub fn load_ui_bounds(data_root: &Path) -> Option<lively_models::Rectangle> {
    let path = data_root.join(UI_BOUNDS_FILE);
    let value: Value = std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())?;
    let x = value.get("x")?.as_i64()? as i32;
    let y = value.get("y")?.as_i64()? as i32;
    let width = value.get("width")?.as_i64()? as i32;
    let height = value.get("height")?.as_i64()? as i32;
    if width < 700 || height < 700 {
        return None;
    }
    Some(lively_models::Rectangle::new(x, y, width, height))
}

/// UI-03: persist main-window bounds to `data_root/ui_bounds.json`.
pub fn save_ui_bounds(data_root: &Path, rect: lively_models::Rectangle) -> Result<(), UiError> {
    if rect.width < 700 || rect.height < 700 {
        return Ok(());
    }
    std::fs::create_dir_all(data_root).map_err(|e| UiError(e.to_string()))?;
    let path = data_root.join(UI_BOUNDS_FILE);
    let body = serde_json::to_string_pretty(&json!({
        "x": rect.x,
        "y": rect.y,
        "width": rect.width,
        "height": rect.height,
    }))?;
    std::fs::write(path, body).map_err(|e| UiError(e.to_string()))
}

/// UI-23: record unhandled UI panics in the profile's `UI` log directory (`log_dir_ui`),
/// which `lively_common::logging::extract_log_files` includes in exported diagnostics.
pub fn install_panic_log(log_dir: std::path::PathBuf) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if std::fs::create_dir_all(&log_dir).is_ok() {
            let file = log_dir.join("lively_ui_panic.txt");
            if let Ok(mut out) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&file)
            {
                use std::io::Write;
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs());
                let _ = writeln!(out, "[unix:{now}] FATAL|Lively.UI|Unhandled panic: {info}");
                let _ = out.flush();
            }
        }
        previous(info);
    }));
}

#[cfg(test)]
mod ui_bounds_tests {
    use super::*;
    use lively_models::Rectangle;

    #[test]
    // UI-03: persist and restore window bounds across restarts in an isolated profile,
    // ignoring invalid or below-minimum sizes.
    fn ui_bounds_roundtrip_and_min_size_guard() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load_ui_bounds(dir.path()), None);

        save_ui_bounds(dir.path(), Rectangle::new(120, 80, 500, 400)).unwrap();
        assert!(
            !dir.path().join(UI_BOUNDS_FILE).exists(),
            "below-minimum sizes must not be saved"
        );

        let expected = Rectangle::new(140, 95, 1024, 768);
        save_ui_bounds(dir.path(), expected).unwrap();
        assert_eq!(load_ui_bounds(dir.path()), Some(expected));

        std::fs::write(
            dir.path().join(UI_BOUNDS_FILE),
            r#"{"x":0,"y":0,"width":200,"height":200}"#,
        )
        .unwrap();
        assert_eq!(load_ui_bounds(dir.path()), None);
    }
}
