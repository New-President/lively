//! Wallpaper library and application model construction.
use crate::{CommonPaths, Error, JsonStorage, Result, file_util, links};
use lively_models::*;
use std::path::{Path, PathBuf};
fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}
fn existing(path: Option<PathBuf>) -> Option<String> {
    path.filter(|p| p.is_file()).as_deref().map(text)
}
fn display(value: &Option<String>) -> Option<String> {
    Some(
        value
            .as_ref()
            .filter(|s| !s.trim().is_empty())
            .cloned()
            .unwrap_or_else(|| "---".into()),
    )
}
/// Whether a wallpaper runs from an online URL rather than a local project.
pub fn is_online(kind: WallpaperType) -> bool {
    kind == WallpaperType::url || kind == WallpaperType::videostream
}
/// Whether a wallpaper uses a media player or image renderer.
pub fn is_media(kind: WallpaperType) -> bool {
    [
        WallpaperType::video,
        WallpaperType::gif,
        WallpaperType::picture,
        WallpaperType::videostream,
    ]
    .contains(&kind)
}
/// Whether the wallpaper takes forwarded mouse and keyboard input
/// (`WallpaperExtensions.IsDeviceInputAllowed`).
pub fn is_device_input_allowed(kind: WallpaperType) -> bool {
    [
        WallpaperType::app,
        WallpaperType::web,
        WallpaperType::webaudio,
        WallpaperType::url,
        WallpaperType::bizhawk,
        WallpaperType::unity,
        WallpaperType::godot,
        WallpaperType::unityaudio,
    ]
    .contains(&kind)
}
/// Whether packaging requires the entire project directory.
pub fn is_directory_project(kind: WallpaperType) -> bool {
    [
        WallpaperType::app,
        WallpaperType::web,
        WallpaperType::webaudio,
        WallpaperType::bizhawk,
        WallpaperType::unity,
        WallpaperType::unityaudio,
        WallpaperType::godot,
    ]
    .contains(&kind)
}
/// Library factory with injected cache/default-property paths.
pub struct WallpaperLibraryFactory {
    pub paths: CommonPaths,
}
impl WallpaperLibraryFactory {
    /// Read LivelyInfo.json from the supplied wallpaper directory.
    pub fn get_metadata(&self, folder: &Path) -> Result<LivelyInfoModel> {
        let path = folder.join("LivelyInfo.json");
        if !path.is_file() {
            return Err(Error::WallpaperFile("LivelyInfo.json not found".into()));
        }
        match JsonStorage::load(path) {
            Err(Error::Json(_)) => Err(Error::WallpaperFile("Corrupted wallpaper metadata".into())),
            result => result,
        }
    }
    /// Resolve library paths and default media properties from on-disk metadata.
    pub fn create_from_directory(&self, folder: &Path) -> Result<LibraryModel> {
        let info = self.get_metadata(folder)?;
        let main = info
            .file_name
            .as_deref()
            .ok_or_else(|| Error::WallpaperFile("FileName is null".into()))?;
        let mut model = self.create_from_metadata(info.clone());
        model.lively_info_folder_path = Some(text(folder));
        model.lively_info_localization_path = Some(text(&folder.join("LivelyInfo.loc.json")));
        model.lively_property_localization_path =
            Some(text(&folder.join("LivelyProperties.loc.json")));
        model.is_subscribed = info.id.as_ref().is_some_and(|s| !s.is_empty());
        let preview = info.preview.as_deref().map(Path::new);
        let thumbnail = info.thumbnail.as_deref().map(Path::new);
        let properties;
        if info.is_absolute_path {
            model.file_path = Some(main.into());
            model.preview_clip_path =
                existing(preview.and_then(Path::file_name).map(|p| folder.join(p)));
            model.thumbnail_path =
                existing(thumbnail.and_then(Path::file_name).map(|p| folder.join(p)));
            properties = Path::new(main)
                .parent()
                .map(|p| p.join("LivelyProperties.json"));
        } else {
            model.file_path = Some(if is_online(info.kind) {
                main.into()
            } else {
                text(&folder.join(main))
            });
            properties = (!is_online(info.kind)).then(|| folder.join("LivelyProperties.json"));
            model.preview_clip_path = existing(preview.map(|p| folder.join(p)));
            model.thumbnail_path = existing(thumbnail.map(|p| folder.join(p)));
        }
        model.image_path = model
            .preview_clip_path
            .clone()
            .or_else(|| model.thumbnail_path.clone());
        model.lively_property_path = existing(properties);
        if is_media(info.kind) {
            if model.lively_property_path.is_none() {
                model.lively_property_path = Some(text(
                    &self.paths.temp_video_dir.join("LivelyProperties.json"),
                ))
            }
            if !folder.join("LivelyProperties.loc.json").is_file() {
                model.lively_property_localization_path = Some(text(
                    &self.paths.temp_video_dir.join("LivelyProperties.loc.json"),
                ))
            }
        }
        Ok(model)
    }
    /// Create a library tile with upstream blank-text placeholders.
    pub fn create_from_metadata(&self, info: LivelyInfoModel) -> LibraryModel {
        LibraryModel {
            title: display(&info.title),
            author: display(&info.author),
            desc: display(&info.desc),
            image_path: info
                .preview
                .as_ref()
                .filter(|p| Path::new(p).is_file())
                .cloned()
                .or_else(|| info.thumbnail.clone()),
            lively_info: Some(info),
            ..Default::default()
        }
    }
    /// Create absolute-path metadata without moving or copying the source project.
    pub fn create_wallpaper_package(
        &self,
        file: &str,
        destination: &Path,
        kind: WallpaperType,
        arguments: Option<String>,
    ) -> Result<LivelyInfoModel> {
        if is_directory_project(kind)
            && Path::new(file)
                .parent()
                .is_some_and(|p| p.join("LivelyInfo.json").exists())
        {
            return Err(Error::WallpaperFile("project is already packaged".into()));
        }
        let title = if is_online(kind) {
            links::last_segment_url(file)
        } else {
            Path::new(file)
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        };
        let info = LivelyInfoModel {
            title: Some(title),
            kind,
            is_absolute_path: true,
            file_name: Some(file.into()),
            contact: Some(if is_online(kind) {
                file.into()
            } else {
                String::new()
            }),
            preview: Some(String::new()),
            thumbnail: Some(String::new()),
            arguments,
            ..Default::default()
        };
        std::fs::create_dir_all(destination)?;
        JsonStorage::store(destination.join("LivelyInfo.json"), &info)?;
        Ok(info)
    }
    /// Copy the source into the package, then atomically save relative metadata.
    pub fn convert_absolute_to_relative(
        &self,
        info: &mut LivelyInfoModel,
        folder: &Path,
    ) -> Result<()> {
        if !info.is_absolute_path {
            return Ok(());
        }
        let mut updated = info.clone();
        let file = info
            .file_name
            .as_deref()
            .ok_or_else(|| Error::WallpaperFile("missing FileName".into()))?;
        if !is_online(info.kind) {
            let source = Path::new(file);
            let name = source
                .file_name()
                .ok_or_else(|| Error::WallpaperFile("invalid filename".into()))?;
            if is_directory_project(info.kind) {
                file_util::directory_copy(
                    source
                        .parent()
                        .ok_or_else(|| Error::WallpaperFile("no parent directory".into()))?,
                    folder,
                    true,
                )?;
            } else {
                file_util::copy_new(source, &folder.join(name))?;
            }
            updated.file_name = Some(name.to_string_lossy().into_owned());
        }
        updated.thumbnail = existing(info.thumbnail.as_deref().map(PathBuf::from)).and_then(|p| {
            Path::new(&p)
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
        });
        updated.preview = existing(info.preview.as_deref().map(PathBuf::from)).and_then(|p| {
            Path::new(&p)
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
        });
        updated.is_absolute_path = false;
        JsonStorage::store(folder.join("LivelyInfo.json"), &updated)?;
        *info = updated;
        Ok(())
    }
}
impl WallpaperLibraryFactory {
    /// Write a library item to a `.zip` package that imports on another machine
    /// (`LibraryViewModel.WallpaperExport`). `.zip` is added when missing and the
    /// written path is returned.
    ///
    /// Installed items are their whole folder. Links and streams are metadata,
    /// thumbnail and preview. Items that point at files elsewhere also carry the
    /// media file, or the project's whole folder, with relative metadata.
    pub fn export(&self, item: &LibraryModel, destination: &Path) -> Result<PathBuf> {
        let mut destination = destination.to_path_buf();
        if !file_util::is_package_extension(&destination) {
            destination.as_mut_os_string().push(".zip");
        }
        let info = item
            .lively_info
            .as_ref()
            .ok_or_else(|| Error::WallpaperFile("item has no metadata".into()))?;
        if !is_online(info.kind) && !info.is_absolute_path {
            let folder = item
                .lively_info_folder_path
                .as_deref()
                .ok_or_else(|| Error::WallpaperFile("item has no folder".into()))?;
            crate::archive::create_from_folders(&destination, &[folder.into()])?;
            return Ok(destination);
        }
        let staging = tempfile::tempdir()?;
        let mut packaged = info.clone();
        packaged.is_absolute_path = false;
        let mut pictures = Vec::new();
        for (source, field) in [
            (&item.thumbnail_path, &mut packaged.thumbnail),
            (&item.preview_clip_path, &mut packaged.preview),
        ] {
            // A missing picture must not leave a path of this machine behind.
            *field = None;
            if let Some(source) = source.as_deref().map(Path::new).filter(|p| p.is_file()) {
                let name = source
                    .file_name()
                    .ok_or_else(|| Error::WallpaperFile("invalid picture name".into()))?;
                std::fs::copy(source, staging.path().join(name))?;
                *field = Some(name.to_string_lossy().into_owned());
                pictures.push(staging.path().join(name));
            }
        }
        let mut content = None;
        if !is_online(info.kind) {
            let file = item
                .file_path
                .as_deref()
                .map(Path::new)
                .filter(|p| p.is_file())
                .ok_or_else(|| Error::WallpaperNotFound("wallpaper file is missing".into()))?;
            let parent = file
                .parent()
                .ok_or_else(|| Error::WallpaperFile("no parent directory".into()))?;
            packaged.file_name = file.file_name().map(|s| s.to_string_lossy().into_owned());
            let files = if is_directory_project(info.kind) {
                file_util::files(parent, true)?
            } else {
                vec![file.to_path_buf()]
            };
            content = Some(crate::archive::FileData {
                parent_directory: parent.to_path_buf(),
                files,
            });
        }
        let metadata = staging.path().join("LivelyInfo.json");
        JsonStorage::store(&metadata, &packaged)?;
        pictures.push(metadata);
        // The new metadata and pictures replace files of the same name in the project.
        if let Some(content) = content.as_mut() {
            content.files.retain(|file| {
                !pictures.iter().any(|staged| {
                    file.strip_prefix(&content.parent_directory)
                        .ok()
                        .zip(staged.file_name())
                        .is_some_and(|(a, b)| a.as_os_str().eq_ignore_ascii_case(b))
                })
            });
        }
        let mut groups = vec![crate::archive::FileData {
            parent_directory: staging.path().to_path_buf(),
            files: pictures,
        }];
        groups.extend(content);
        crate::archive::create(&destination, &groups)?;
        Ok(destination)
    }
}
/// Construct models for manually selected application paths; icon lookup is separate.
pub struct ApplicationsFactory;
impl ApplicationsFactory {
    /// Create an application model from a selected executable path.
    pub fn create_app(path: &Path) -> ApplicationModel {
        ApplicationModel {
            app_name: path.file_stem().map(|s| s.to_string_lossy().into_owned()),
            app_path: Some(text(path)),
            ..Default::default()
        }
    }
}
pub struct ApplicationsRulesFactory;
impl ApplicationsRulesFactory {
    /// Create a pause rule keyed by the executable name without its extension.
    pub fn pause_rule(path: &Path, rule: AppRules) -> ApplicationRulesModel {
        ApplicationRulesModel {
            app_name: ApplicationsFactory::create_app(path).app_name,
            rule,
            ..Default::default()
        }
    }
    /// Create a music exclusion rule with the full executable path.
    pub fn music_exclusion_rule(path: &Path) -> AppMusicExclusionRuleModel {
        AppMusicExclusionRuleModel {
            app_name: ApplicationsFactory::create_app(path).app_name,
            app_path: Some(text(path)),
            ..Default::default()
        }
    }
}

#[cfg(windows)]
impl WallpaperLibraryFactory {
    /// Create a media package using Windows Shell's installed thumbnail providers.
    /// The Shell supplies the image; the JPEG is saved at upstream's default quality.
    pub fn create_media_wallpaper_package(
        &self,
        source: &Path,
        destination: &Path,
        copy_to_destination: bool,
    ) -> Result<LivelyInfoModel> {
        let kind = file_util::file_type(source);
        if !is_media(kind) || is_online(kind) {
            return Err(Error::WallpaperNotAllowed(
                "expected local video, GIF or picture".into(),
            ));
        }
        std::fs::create_dir_all(destination)?;
        let thumbnail = crate::platform::thumbnail::get_thumbnail(
            source,
            512,
            512,
            windows::Win32::UI::Shell::SIIGBF(0),
        )?;
        let temporary = tempfile::Builder::new()
            .prefix("thumbnail-")
            .suffix(".jpg")
            .tempfile_in(destination)?;
        thumbnail.save_jpeg(temporary.path())?;
        let (_, thumbnail_path) = temporary.keep().map_err(|e| e.error)?;
        let mut info = LivelyInfoModel {
            title: source.file_stem().map(|s| s.to_string_lossy().into_owned()),
            kind,
            is_absolute_path: true,
            file_name: Some(text(source)),
            contact: Some(String::new()),
            preview: Some(String::new()),
            thumbnail: Some(text(&thumbnail_path)),
            arguments: Some(String::new()),
            ..Default::default()
        };
        JsonStorage::store(destination.join("LivelyInfo.json"), &info)?;
        if copy_to_destination {
            self.convert_absolute_to_relative(&mut info, destination)?;
        }
        Ok(info)
    }
}

#[cfg(windows)]
impl ApplicationsFactory {
    /// Extract a Shell icon into the injected cache. Icon errors are returned to the caller.
    pub fn create_app_with_icon(path: &Path, paths: &CommonPaths) -> Result<ApplicationModel> {
        let mut app = Self::create_app(path);
        let cache = paths.temp_dir.join("icons");
        std::fs::create_dir_all(&cache)?;
        let icon = cache.join(format!(
            "{}-{}.bmp",
            links::stable_host_name(path),
            file_util::safe_filename(app.app_name.as_deref().unwrap_or("application"))
        ));
        if !icon.is_file() {
            crate::platform::thumbnail::get_thumbnail(
                path,
                64,
                64,
                windows::Win32::UI::Shell::SIIGBF_ICONONLY,
            )?
            .save_bmp(&icon)?;
        }
        app.app_icon = Some(text(&icon));
        Ok(app)
    }
    /// Query the process image belonging to a borrowed top-level HWND.
    pub fn create_app_from_window(
        hwnd: windows::Win32::Foundation::HWND,
    ) -> Result<ApplicationModel> {
        crate::platform::system::application_from_pid(crate::platform::window_pid(hwnd))
    }
}
