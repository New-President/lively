//! Typed presentation and edits for the five upstream settings pages, following
//! `Lively.UI.WinUI/Views/Pages/Settings/*.xaml` group by group, and for the Updates page.
//! This module has no I/O. Selection indices never leak into persisted values.
use crate::{Resources, UiError, themes::Theme};
use lively_common::localization::LANGUAGES;
use lively_models::SettingsModel;
use serde_json::{Value, json};

/// Everything a page needs that is not a setting. Gathered by the worker.
#[derive(Debug, Clone, Default)]
pub struct Context {
    /// `None` for an older core that cannot report its desktop-layer state.
    pub core_initialized: Option<bool>,
    pub packaged: bool,
    pub beta_build: bool,
    pub displays: Vec<lively_ipc::display::ScreenData>,
    /// Endpoint id and friendly name.
    pub audio_devices: Vec<(String, String)>,
    pub default_audio_device: Option<String>,
    pub taskbar_supported: bool,
    /// `LivelyMediaPlayer` values whose program is not installed.
    pub missing_video_players: Vec<i32>,
    /// `LivelyWebBrowser` values whose program is not installed.
    pub missing_web_browsers: Vec<i32>,
    /// The player picked but refused because it is not installed.
    pub plugin_missing: Option<&'static str>,
    pub themes: Vec<Theme>,
    /// The visualiser device changed; music wallpapers need a restart.
    pub music_restart_needed: bool,
    /// A web player setting (`CefDiskCache` or `WebDebugPort`) changed; web wallpapers need a restart (UI-47).
    pub web_restart_needed: bool,
}

#[derive(Debug, Clone)]
pub struct Choice {
    pub label: String,
    pub value: Value,
}

/// The discriminants are the `kind` numbers in `ui/main.slint`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Toggle = 0,
    Choice = 1,
    Slider = 2,
    Folder = 3,
    Check = 4,
    Action = 5,
    Info = 6,
    Header = 7,
}

#[derive(Debug, Clone)]
pub struct Control {
    /// A settings field, or an action id for `Action` and `Info`.
    pub key: String,
    pub kind: Kind,
    pub label: String,
    pub description: String,
    pub checked: bool,
    pub number: i32,
    pub value: String,
    /// Button caption for `Folder`, `Action` and `Info`; empty means no button.
    pub action: String,
    pub choices: Vec<Choice>,
    pub index: i32,
    pub enabled: bool,
    /// A Segoe Fluent Icons glyph shown before the row's control; empty for none (UI-37).
    pub glyph: String,
}

/// UI-37: the speaker icon of the volume sliders for `volume` (0 to 100): off, then one to
/// three waves (`AudioVolumeGlyphConverter`).
pub fn volume_glyph(volume: i32) -> char {
    const GLYPHS: [char; 5] = ['\u{E74F}', '\u{E992}', '\u{E993}', '\u{E994}', '\u{E995}'];
    let volume = volume.clamp(0, 100) as usize;
    // ceil((len - 1) * volume / 100)
    GLYPHS[((GLYPHS.len() - 1) * volume).div_ceil(100)]
}

pub const PAGES: [&str; 6] = [
    "General",
    "Performance",
    "Wallpaper",
    "Screensaver",
    "System",
    "Updates",
];

/// The row that switches between the stable and the beta builds. It is not a setting: another
/// choice installs the other build.
pub const RELEASE_CHANNEL: &str = "ReleaseChannel";

/// `ScreensaverIdleTime` values in the order upstream lists them.
pub const IDLE_MINUTES: [i32; 13] = [0, 1, 2, 3, 5, 10, 15, 20, 25, 30, 45, 60, 120];

const WIKI_PERFORMANCE: &str = "https://github.com/rocksdanister/lively/wiki/Performance";
const WIKI_VIDEO: &str = "https://github.com/rocksdanister/lively/wiki/Video-Guide";
const WIKI_WEB: &str = "https://github.com/rocksdanister/lively/wiki/Web-Guide-I-:-Cef";
const TRANSLATE: &str = "https://rocksdanister.github.io/lively/translation";
const TASKBAR_ISSUE: &str = "https://github.com/rocksdanister/lively/issues/1569";

/// A heading between the cards.
pub fn header(label: &str) -> Control {
    Control {
        key: String::new(),
        kind: Kind::Header,
        label: label.into(),
        description: String::new(),
        checked: false,
        number: 0,
        value: String::new(),
        action: String::new(),
        choices: Vec::new(),
        index: -1,
        enabled: true,
        glyph: String::new(),
    }
}

struct Builder<'a> {
    resources: &'a Resources,
    rows: Vec<Control>,
}

impl Builder<'_> {
    fn text(&self, key: &str) -> String {
        if key.is_empty() {
            String::new()
        } else {
            self.resources.get(key).into()
        }
    }
    fn push(&mut self, key: &str, kind: Kind, label: String) -> &mut Control {
        self.rows.push(Control {
            key: key.into(),
            kind,
            ..header(&label)
        });
        let index = self.rows.len() - 1;
        &mut self.rows[index]
    }
    fn header(&mut self, resource: &str) {
        let label = self.text(resource);
        self.push("", Kind::Header, label);
    }
    fn described(&self, resource: &str) -> String {
        let key = resource.replace(".Header", ".Description");
        if key == resource || !self.resources.contains(&key) {
            String::new()
        } else {
            self.text(&key)
        }
    }
    fn toggle(&mut self, key: &str, resource: &str, checked: bool) -> &mut Control {
        let (label, description) = (self.text(resource), self.described(resource));
        let row = self.push(key, Kind::Toggle, label);
        row.description = description;
        row.checked = checked;
        row
    }
    fn check(&mut self, key: &str, resource: &str, checked: bool) {
        let label = self.text(resource);
        self.push(key, Kind::Check, label).checked = checked;
    }
    fn slider(&mut self, key: &str, resource: &str, number: i32) {
        let (label, description) = (self.text(resource), self.described(resource));
        let row = self.push(key, Kind::Slider, label);
        row.description = description;
        row.number = number;
        if key.contains("Volume") {
            row.glyph = volume_glyph(number).to_string();
        }
    }
    /// A current value that no entry represents is shown as itself and kept
    /// until the user picks a supported one.
    fn choice(
        &mut self,
        key: &str,
        label: String,
        description: String,
        choices: Vec<Choice>,
        current: &Value,
    ) -> &mut Control {
        let mut choices = choices;
        let index = choices
            .iter()
            .position(|c| same_value(key, &c.value, current))
            .unwrap_or_else(|| {
                choices.push(Choice {
                    label: current
                        .as_str()
                        .map_or_else(|| current.to_string(), str::to_owned),
                    value: current.clone(),
                });
                choices.len() - 1
            });
        let row = self.push(key, Kind::Choice, label);
        row.description = description;
        row.index = index as i32;
        row.choices = choices;
        row
    }
    fn resource_choice(
        &mut self,
        key: &str,
        resource: &str,
        values: &[(&str, i32)],
        current: i32,
    ) -> &mut Control {
        let choices = values
            .iter()
            .map(|(label, value)| Choice {
                label: self.text(label),
                value: json!(value),
            })
            .collect();
        let (label, description) = (self.text(resource), self.described(resource));
        self.choice(key, label, description, choices, &json!(current))
    }
    fn action(&mut self, key: &str, label: &str, button: &str) -> &mut Control {
        let (label, description) = (self.text(label), self.described(label));
        let button = self.text(button);
        let row = self.push(key, Kind::Action, label);
        row.description = description;
        row.action = button;
        row
    }
    fn info(&mut self, key: &str, title: &str, message: &str, button: &str) {
        let (label, message, button) = (self.text(title), self.text(message), self.text(button));
        let row = self.push(key, Kind::Info, label);
        row.description = message;
        row.action = button;
    }
    fn link(&mut self, url: &str, title: &str, message: &str) {
        self.info(&format!("link:{url}"), title, message, "TextLearnMore.Text");
    }
}

fn same_value(key: &str, choice: &Value, current: &Value) -> bool {
    if key == "SelectedAudioOutputDisplay" {
        choice["DeviceId"] == current["DeviceId"]
    } else {
        choice == current
    }
}

pub fn controls(
    settings: &SettingsModel,
    page: &str,
    resources: &Resources,
    context: &Context,
) -> Vec<Control> {
    let mut b = Builder {
        resources,
        rows: Vec::new(),
    };
    match page {
        "General" => general(&mut b, settings, context),
        "Performance" => performance(&mut b, settings),
        "Wallpaper" => wallpaper(&mut b, settings, context),
        "Screensaver" => screensaver(&mut b, settings),
        "System" => system(&mut b, settings, context),
        "Updates" => updates(&mut b, context),
        _ => {}
    }
    b.rows
}

fn general(b: &mut Builder, s: &SettingsModel, context: &Context) {
    b.header("AppearanceBehaviour.Text");
    b.toggle("Startup", "Startup.Header", s.startup);
    b.toggle("SysTrayIcon", "HideSysTray.Header", s.sys_tray_icon);
    // Upstream binds the switch to !IsReducedMotion.
    b.toggle("UIMode", "UIMode.Header", s.ui_mode.0 == 0);

    // Upstream opens a dialog from the "Theme" card; it is inline here.
    b.resource_choice(
        "ApplicationTheme",
        "AppThemeColor.Header",
        &[
            ("AppThemeSystem.Content", 0),
            ("AppThemeLight.Content", 1),
            ("AppThemeDark.Content", 2),
        ],
        s.application_theme.0,
    );
    b.action(
        "theme:colors",
        "WindowsSettingsColor.Content",
        "TextOpen.Content",
    );
    themes(b, s, context);

    let language = s.language.clone().unwrap_or_default();
    let choices = std::iter::once(Choice {
        label: b.text("LanguageSettingsItemSystemDefault.Content"),
        value: json!(""),
    })
    .chain(LANGUAGES.iter().map(|(name, code)| Choice {
        label: (*name).into(),
        value: json!(code),
    }))
    .collect();
    // Upstream's description says Lively restarts; this UI applies at once.
    let label = b.text("Language.Header");
    b.choice("Language", label, String::new(), choices, &json!(language));
    b.link(TRANSLATE, "TextHelpTranslate.Title", "");

    b.header("AudioGroup.Text");
    b.slider("AudioVolumeGlobal", "Audio.Header", s.audio_volume_global);
    b.resource_choice(
        "DisplayAudioOutput",
        "DisplayAudioPauseRule.Header",
        &[
            ("DisplayPauseRulePerScreen.Content", 0),
            ("DisplayPauseRuleAllScreen.Content", 1),
        ],
        s.display_audio_output.0,
    );
    let displays = context
        .displays
        .iter()
        .map(|d| Choice {
            label: format!("{}: {}", d.index, d.display_name),
            value: serde_json::to_value(display_model(d)).expect("display serializes"),
        })
        .collect::<Vec<_>>();
    let current = s
        .selected_audio_output_display
        .as_ref()
        .filter(|d| {
            context
                .displays
                .iter()
                .any(|screen| Some(&screen.device_id) == d.device_id.as_ref())
        })
        .map(|d| serde_json::to_value(d).expect("display serializes"))
        // Upstream shows the primary display when the saved one is gone.
        .or_else(|| {
            context
                .displays
                .iter()
                .find(|d| d.is_primary)
                .map(|d| serde_json::to_value(display_model(d)).expect("display serializes"))
        });
    let enabled = s.display_audio_output.0 == 0 && !displays.is_empty();
    let label = b.text("TitleAudioPlayOnScreen");
    let row = match current {
        Some(current) => b.choice(
            "SelectedAudioOutputDisplay",
            label,
            String::new(),
            displays,
            &current,
        ),
        None => b.push("SelectedAudioOutputDisplay", Kind::Choice, label),
    };
    row.enabled = enabled;
    b.check(
        "AudioOnlyOnDesktop",
        "AudioFocused.Content",
        s.audio_only_on_desktop,
    );

    b.header("WallpaperDirGroup.Text");
    let (label, description, button) = (
        b.text("WallpaperDir.Header"),
        b.text("WallpaperDir.Description"),
        b.text("TextBrowse"),
    );
    let row = b.push("WallpaperDir", Kind::Folder, label);
    row.description = description;
    row.value = s.wallpaper_dir.clone().unwrap_or_default();
    row.action = button;
    b.check(
        "WallpaperDirMoveExistingWallpaperNewDir",
        "WallpaperDirMoveExisting.Content",
        s.wallpaper_dir_move_existing_wallpaper_new_dir,
    );
}

/// `ApplicationThemeBackground` plus the actions of the upstream theme dialog.
fn themes(b: &mut Builder, s: &SettingsModel, context: &Context) {
    let mut choices = vec![
        Choice {
            label: b.text("TextDefault.Text"),
            value: json!(""),
        },
        Choice {
            label: b.text("TextDynamicTheme.Text"),
            value: json!("dynamic"),
        },
    ];
    choices.extend(context.themes.iter().map(|theme| Choice {
        label: theme.name.clone(),
        value: json!(theme.directory.to_string_lossy()),
    }));
    let selected = crate::themes::selected(s, &context.themes);
    let description = match selected {
        0 => b.text("DescriptionDefault.Text"),
        1 => b.text("DescriptionDynamicTheme.Text"),
        _ => context.themes[selected - 2].description.clone(),
    };
    let current = choices[selected].value.clone();
    let label = b.text("AppTheme.Header");
    b.choice(
        "ApplicationThemeBackground",
        label,
        description,
        choices,
        &current,
    );
    b.action("theme:open", "TextPicture", "TextOpen.Content");
    if selected >= 2 {
        let name = context.themes[selected - 2].name.clone();
        b.action("theme:show", "ShowOnDisk.Text", "TextOpen.Content")
            .description = name.clone();
        b.action(
            "theme:delete",
            "DeleteWallpaper.Text",
            "DeleteWallpaper.Text",
        )
        .description = name;
    }
}

fn performance(b: &mut Builder, s: &SettingsModel) {
    // Upstream shows pause and play glyphs; "Nothing" names the second one.
    const RULES: &[(&str, i32)] = &[
        ("TextPerformancePause.Content", 0),
        ("TextPerformanceNone.Content", 1),
    ];
    let rule = |b: &mut Builder, key: &str, resource: &str, current: i32| {
        b.resource_choice(key, resource, RULES, current);
    };
    b.header("WallpaperPlaybackGroup.Text");
    rule(
        b,
        "AppFullscreenPause",
        "AppFullScreen.Header",
        s.app_fullscreen_pause.0,
    );
    rule(b, "AppFocusPause", "AppFocus.Header", s.app_focus_pause.0);
    if let Some(row) = b.rows.last_mut() {
        row.enabled = s.app_fullscreen_pause.0 != 1;
    }
    b.header("LaptopWallpaperPlaybackGroup.Text");
    rule(b, "BatteryPause", "BatteryPower.Header", s.battery_pause.0);
    rule(
        b,
        "PowerSaveModePause",
        "PowerSavingModePower.Header",
        s.power_save_mode_pause.0,
    );
    b.header("System.Text");
    rule(
        b,
        "RemoteDesktopPause",
        "RemoteDesktopPower.Header",
        s.remote_desktop_pause.0,
    );
    b.toggle(
        "IsRestartAfterLockscreen",
        "RestartWallpaperAfterLockscreen.Header",
        s.is_restart_after_lockscreen,
    );
    b.resource_choice(
        "DisplayPauseSettings",
        "DisplayPauseRule.Header",
        &[
            ("DisplayPauseRulePerScreen.Content", 0),
            ("DisplayPauseRuleAllScreen.Content", 1),
        ],
        s.display_pause_settings.0,
    );
    b.resource_choice(
        "ProcessMonitorAlgorithm",
        "PauseAlgorithm.Header",
        &[
            ("PauseAlgorithmTypeForegroundProcess.Content", 0),
            ("PauseAlgorithmTypeAllProcess.Content", 1),
            ("PauseAlgorithmTypeExclusiveMode.Content", 2),
            ("Grid", 3),
        ],
        s.process_monitor_algorithm.0,
    );
    b.link(WIKI_PERFORMANCE, "PauseAlgorithm.Header", "");
    b.header("Application.Text");
    b.info(
        "rules:open",
        "AppRules.Header",
        "AppRules.Description",
        "TextOpen.Content",
    );
}

fn wallpaper(b: &mut Builder, s: &SettingsModel, context: &Context) {
    b.header("AppearanceBehaviour.Text");
    b.toggle(
        "DesktopAutoWallpaper",
        "DesktopPicture.Header",
        s.desktop_auto_wallpaper,
    );
    b.resource_choice(
        "WallpaperScaling",
        "WallpaperFit.Header",
        &[
            ("WallpaperFitNone.Content", 0),
            ("WallpaperFitFill.Content", 1),
            ("WallpaperFitUniform.Content", 2),
            ("WallpaperFitUniformToFill.Content", 3),
        ],
        s.wallpaper_scaling.0,
    );
    b.resource_choice(
        "InputForward",
        "WallpaperInput.Header",
        &[
            ("TextOff.Content", 0),
            ("TextMouse.Content", 1),
            ("TextKeyboard.Content", 2),
        ],
        s.input_forward.0,
    );
    b.check(
        "MouseInputMovAlways",
        "MouseInteractOnDesktop.Content",
        s.mouse_input_mov_always,
    );
    if s.input_forward.0 == 2 {
        b.info("", "IconsHidden.Title", "IconsHidden.Message", "");
    }

    b.header("WallpaperPluginGroup.Text");
    let choices = [("Lively", 5), ("wmf", 0), ("libVlc", 2), ("vlc", 6)]
        .map(|(label, value)| Choice {
            label: label.into(),
            value: json!(value),
        })
        .into();
    let (label, description) = (
        b.text("VideoPlayer.Header"),
        b.described("VideoPlayer.Header"),
    );
    b.choice(
        "VideoPlayer",
        label,
        description,
        choices,
        &json!(s.video_player.0),
    );
    if context.plugin_missing == Some("VideoPlayer")
        || context.missing_video_players.contains(&s.video_player.0)
    {
        b.link(WIKI_VIDEO, "PluginNotFound.Title", "PluginNotFound.Message");
    }
    b.toggle(
        "VideoPlayerHwAccel",
        "VideoHardwareDecode.Header",
        s.video_player_hw_accel,
    );
    b.toggle(
        "VideoTargetColorSpaceMode",
        "VideoLetWindowsManageColor.Header",
        s.video_target_color_space_mode.0 == 1,
    );
    let choices = [("CefSharp", 0), ("WebView2", 1)]
        .map(|(label, value)| Choice {
            label: label.into(),
            value: json!(value),
        })
        .into();
    let (label, description) = (
        b.text("WebBrowser.Header"),
        b.described("WebBrowser.Header"),
    );
    b.choice(
        "WebBrowser",
        label,
        description,
        choices,
        &json!(s.web_browser.0),
    );
    if context.plugin_missing == Some("WebBrowser")
        || context.missing_web_browsers.contains(&s.web_browser.0)
    {
        b.link(WIKI_WEB, "PluginNotFound.Title", "PluginNotFound.Message");
    }
    b.toggle(
        "CefDiskCache",
        "WebBrowserDiskCache.Header",
        s.cef_disk_cache,
    );
    b.toggle(
        "WebDebugPort",
        "BrowserDebuggingPort.Header",
        !s.web_debug_port.as_deref().unwrap_or_default().is_empty(),
    );
    if context.web_restart_needed {
        b.info(
            "wallpapers:restart-web",
            "WallpaperRestartRequiredNotify.Message",
            "",
            "RestartCommand.Content",
        );
    }

    b.header("WallpaperMusicGroup.Text");
    let mut default = b.text("TextDefault.Text");
    if let Some(name) = &context.default_audio_device {
        default = format!("{default} [{name}]");
    }
    let choices = std::iter::once(Choice {
        label: default,
        value: json!(""),
    })
    .chain(context.audio_devices.iter().map(|(id, name)| Choice {
        label: name.clone(),
        value: json!(id),
    }))
    .collect();
    let (label, description) = (
        b.text("VisualizerAudioDevice.Header"),
        b.described("VisualizerAudioDevice.Header"),
    );
    let current = s.visualizer_audio_device_id.clone().unwrap_or_default();
    b.choice(
        "VisualizerAudioDeviceId",
        label,
        description,
        choices,
        &json!(current),
    );
    b.info(
        "music:open",
        "AppMusicExclusion.Header",
        "AppMusicExclusion.Description",
        "TextOpen.Content",
    );
    if context.music_restart_needed {
        b.info(
            "wallpapers:restart-music",
            "WallpaperRestartRequiredNotify.Message",
            "",
            "RestartCommand.Content",
        );
    }
}

fn screensaver(b: &mut Builder, s: &SettingsModel) {
    b.header("AppearanceBehaviour.Text");
    let minutes = b.text("TextMinutes");
    let choices = IDLE_MINUTES
        .iter()
        .map(|value| Choice {
            label: if *value == 0 {
                b.text("TextOff.Content")
            } else {
                format!("{value} {minutes}")
            },
            value: json!(value),
        })
        .collect();
    let label = b.text("ScreensaverWaitTime.Header");
    b.choice(
        "ScreensaverIdleDelay",
        label,
        String::new(),
        choices,
        &json!(s.screensaver_idle_delay.0),
    );
    b.toggle(
        "ScreensaverLockOnResume",
        "ScreensaverLockOnResume.Header",
        s.screensaver_lock_on_resume,
    );
    b.toggle(
        "ScreensaverFadeIn",
        "ScreensaverFadeIn.Header",
        s.screensaver_fade_in,
    );
    b.header("AudioGroup.Text");
    b.slider(
        "ScreensaverGlobalVolume",
        "Audio.Header",
        s.screensaver_global_volume,
    );
    b.header("System.Text");
    b.action(
        "screensaver:windows",
        "ScreensaverWindowsSettings.Header",
        "TextOpen.Content",
    );
}

fn system(b: &mut Builder, s: &SettingsModel, context: &Context) {
    if context.taskbar_supported {
        b.header("AppearanceBehaviour.Text");
        b.resource_choice(
            "SystemTaskbarTheme",
            "TaskbarTheme.Header",
            &[
                ("TextOff.Content", 0),
                ("TaskbarThemeClear.Content", 1),
                ("TaskbarThemeBlur.Content", 2),
                ("TaskbarThemeFluent.Content", 3),
                ("TaskbarThemeWallpaper.Content", 5),
                ("TaskbarThemeWallpaperFluent.Content", 6),
            ],
            s.system_taskbar_theme.0,
        );
        b.link(TASKBAR_ISSUE, "DevelopmentOnHold.Message", "");
    }
    b.header("DeveloperGroup.Text");
    b.action("debug:show", "Debug.Header", "TextOpen.Content");
    b.action("debug:export", "ExportLogs.Header", "TextSave.Content");
}

/// Upstream has a button for this on its System page.
fn updates(b: &mut Builder, context: &Context) {
    if context.packaged {
        return;
    }
    let choices = [
        ("ReleaseChannelStable.Content", false),
        ("ReleaseChannelBeta.Content", true),
    ]
    .map(|(label, beta)| Choice {
        label: b.text(label),
        value: json!(beta),
    });
    let label = b.text("ReleaseChannel.Header");
    // The text is about the release that can be changed to, so it starts with its name.
    let description = format!(
        "{}: {}",
        choices[usize::from(!context.beta_build)].label,
        b.text(&format!("{}.Description", other_release(context)))
    );
    b.choice(
        RELEASE_CHANNEL,
        label,
        description,
        choices.into(),
        &json!(context.beta_build),
    );
}

/// The texts about the build that this one can be switched to: `.Header` and `.Description`.
pub fn other_release(context: &Context) -> &'static str {
    if context.beta_build {
        "SwitchReleaseBranchStable"
    } else {
        "SwitchReleaseBranchBeta"
    }
}

/// Rebuild a candidate from the settings read immediately before this edit.
/// Disabled controls and invalid selections are refused before any write.
pub fn edit(
    settings: &SettingsModel,
    key: &str,
    input: &str,
    resources: &Resources,
    context: &Context,
) -> Result<SettingsModel, UiError> {
    let mut data = serde_json::to_value(settings)?;
    let invalid = || UiError(format!("Invalid value for {key}: {input}"));
    // Settings edited outside the pages (control panel, library, window).
    let extra = match key {
        "WallpaperArrangement" | "ScreensaverArragement" => Some((0..=2, false)),
        "ScreensaverType" => Some((0..=1, false)),
        "RememberSelectedScreen" | "ControlPanelOpened" | "IsFirstRun" | "IsUpdatedNotify" => {
            Some((0..=1, true))
        }
        _ => None,
    };
    if let Some((range, boolean)) = extra {
        data[key] = if boolean {
            json!(input.parse::<bool>().map_err(|_| invalid())?)
        } else {
            let value: i32 = input.parse().map_err(|_| invalid())?;
            if !range.contains(&value) {
                return Err(invalid());
            }
            json!(value)
        };
        return Ok(serde_json::from_value(data)?);
    }
    if key == "SavedURL" {
        data[key] = json!(input);
        return Ok(serde_json::from_value(data)?);
    }
    if key == "SelectedDisplay" {
        let screen = context
            .displays
            .iter()
            .find(|d| d.device_id == input)
            .ok_or_else(invalid)?;
        data[key] = serde_json::to_value(display_model(screen))?;
        return Ok(serde_json::from_value(data)?);
    }
    let row = PAGES
        .iter()
        .flat_map(|page| controls(settings, page, resources, context))
        .find(|row| row.key == key && key != RELEASE_CHANNEL)
        .ok_or_else(|| UiError(format!("Setting has no editable control: {key}")))?;
    if !row.enabled {
        return Err(UiError(format!(
            "Setting is currently disabled: {}",
            row.label
        )));
    }
    data[key] = match row.kind {
        Kind::Toggle | Kind::Check => {
            let checked: bool = input.parse().map_err(|_| invalid())?;
            match key {
                // Keep "headless" when the switch position does not change.
                "UIMode" if checked == row.checked => data[key].clone(),
                "UIMode" => json!(i32::from(!checked)),
                "VideoTargetColorSpaceMode" => json!(i32::from(checked)),
                "WebDebugPort" if !checked => json!(""),
                "WebDebugPort" => json!(
                    settings
                        .web_debug_port
                        .as_deref()
                        .filter(|port| !port.trim().is_empty())
                        .unwrap_or("9223")
                ),
                _ => json!(checked),
            }
        }
        Kind::Choice => {
            let index: usize = input.parse().map_err(|_| invalid())?;
            let value = row.choices.get(index).ok_or_else(invalid)?.value.clone();
            if key == "ApplicationThemeBackground" {
                let mut next = settings.clone();
                crate::themes::select(&mut next, index, &context.themes);
                return Ok(next);
            }
            value
        }
        Kind::Slider => {
            let volume: i32 = input.parse().map_err(|_| invalid())?;
            if !(0..=100).contains(&volume) {
                return Err(invalid());
            }
            json!(volume)
        }
        _ => return Err(UiError(format!("{key} is not edited by value"))),
    };
    Ok(serde_json::from_value(data)?)
}

/// Upstream keeps the previous player when the picked one is not installed.
pub fn missing_plugin(
    before: &SettingsModel,
    after: &SettingsModel,
    context: &Context,
) -> Option<&'static str> {
    if before.video_player != after.video_player
        && context
            .missing_video_players
            .contains(&after.video_player.0)
    {
        Some("VideoPlayer")
    } else if before.web_browser != after.web_browser
        && context.missing_web_browsers.contains(&after.web_browser.0)
    {
        Some("WebBrowser")
    } else {
        None
    }
}

pub fn display_model(d: &lively_ipc::display::ScreenData) -> lively_models::DisplayMonitor {
    let rect = |r: &Option<lively_ipc::display::Rectangle>| {
        r.as_ref()
            .map(|r| lively_models::Rectangle::new(r.x, r.y, r.width, r.height))
            .unwrap_or_default()
    };
    lively_models::DisplayMonitor {
        device_id: Some(d.device_id.clone()),
        device_name: Some(d.device_name.clone()),
        display_name: Some(d.display_name.clone()),
        index: d.index,
        is_primary: d.is_primary,
        h_monitor: lively_models::IntPtr {
            value: i64::from(d.h_monitor),
            ..Default::default()
        },
        bounds: rect(&d.bounds),
        working_area: rect(&d.working_area),
        ..Default::default()
    }
}
