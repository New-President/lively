//! Pure playback policy. Native collection must supply a single coherent snapshot.
use crate::contract::{PlaybackCommand, Target};
use lively_models::*;

/// Resolve each currently relevant process once, never enumerate processes.
/// Failed lookups are cached too, matching upstream's non-pausing failure path.
#[derive(Default)]
pub struct ProcessNameCache(std::collections::HashMap<u32, Option<String>>);
impl ProcessNameCache {
    pub fn matches(
        &mut self,
        pid: u32,
        rules: &[(String, AppRules)],
        resolve: impl FnOnce(u32) -> Option<String>,
    ) -> bool {
        self.0
            .entry(pid)
            .or_insert_with(|| resolve(pid))
            .as_deref()
            .is_some_and(|name| app_rule_pause(name, rules))
    }
    pub fn retain(&mut self, pids: &[u32]) {
        self.0.retain(|pid, _| pids.contains(pid));
    }
}

#[derive(Clone, Debug, Default)]
pub struct DisplayState {
    pub display: DisplayMonitor,
    pub has_windows: bool,
    pub covered: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub displays: Vec<DisplayState>,
    pub foreground_display: Option<usize>,
    pub foreground_valid: bool,
    pub foreground_desktop: bool,
    pub foreground_covered: bool,
    pub app_pause: bool,
    pub locked: bool,
    pub remote: bool,
    pub battery: bool,
    pub power_saver: bool,
    pub game_fullscreen: bool,
    pub manual_pause: bool,
    /// None when inactive, Some(true) for a separate screensaver process.
    pub screensaver: Option<bool>,
    pub deferrals: usize,
}
fn playback(paused: bool, target: Target) -> PlaybackCommand {
    if paused {
        PlaybackCommand::Pause(target)
    } else {
        PlaybackCommand::Play(target)
    }
}
fn selected_audio_display(settings: &SettingsModel, displays: &[DisplayState]) -> Option<usize> {
    settings
        .selected_audio_output_display
        .as_ref()
        .and_then(|s| {
            displays.iter().position(|d| {
                crate::display::same_display(s, &d.display, DisplayIdentificationMode::deviceId)
            })
        })
        .or_else(|| displays.iter().position(|d| d.display.is_primary))
}

fn push_global_or_selected_volume(
    commands: &mut Vec<PlaybackCommand>,
    settings: &SettingsModel,
    displays: &[DisplayState],
    muted_all: bool,
) {
    if muted_all {
        commands.push(PlaybackCommand::Volume(Target::All, 0));
        return;
    }
    if settings.wallpaper_arrangement == WallpaperArrangement::per
        && settings.display_audio_output == DisplayAudioMode::selection
        && displays.len() > 1
    {
        let selected = selected_audio_display(settings, displays);
        for (i, display) in displays.iter().enumerate() {
            commands.push(PlaybackCommand::Volume(
                Target::Display(display.display.clone()),
                if Some(i) == selected {
                    settings.audio_volume_global
                } else {
                    0
                },
            ));
        }
    } else {
        commands.push(PlaybackCommand::Volume(
            Target::All,
            settings.audio_volume_global,
        ));
    }
}

/// No Win32 calls, process lookup, timers or retained state.
pub fn evaluate(settings: &SettingsModel, state: &Snapshot) -> Vec<PlaybackCommand> {
    if state.deferrals != 0 {
        return vec![PlaybackCommand::Play(Target::All)];
    }
    let system_pause = state.screensaver.unwrap_or_else(|| {
        state.manual_pause
            || state.locked
            || (state.remote && settings.remote_desktop_pause == AppRules::pause)
            || (state.battery && settings.battery_pause == AppRules::pause)
            || (state.power_saver && settings.power_save_mode_pause == AppRules::pause)
    });
    if system_pause {
        return vec![playback(true, Target::All)];
    }
    let algorithm = settings.process_monitor_algorithm;
    if algorithm == ProcessMonitorAlgorithm::gamemode {
        let mut commands = vec![playback(state.game_fullscreen, Target::All)];
        if !state.game_fullscreen {
            push_global_or_selected_volume(&mut commands, settings, &state.displays, false);
        }
        return commands;
    }
    if state.app_pause {
        return vec![playback(true, Target::All)];
    }
    let fullscreen = settings.app_fullscreen_pause == AppRules::pause;
    let focus = settings.app_focus_pause == AppRules::pause;
    if algorithm == ProcessMonitorAlgorithm::foreground {
        let desktop = state.foreground_desktop || !state.foreground_valid;
        let pause = !desktop && fullscreen && (focus || state.foreground_covered);
        let mut commands = Vec::new();
        if desktop || settings.display_pause_settings == DisplayPause::all {
            commands.push(playback(pause, Target::All));
        } else {
            for (i, display) in state.displays.iter().enumerate() {
                commands.push(playback(
                    pause && Some(i) == state.foreground_display,
                    Target::Display(display.display.clone()),
                ));
            }
        }
        push_global_or_selected_volume(
            &mut commands,
            settings,
            &state.displays,
            !desktop && settings.audio_only_on_desktop,
        );
        return commands;
    }
    if algorithm != ProcessMonitorAlgorithm::all && algorithm != ProcessMonitorAlgorithm::grid {
        return Vec::new();
    }
    let pauses: Vec<_> = state
        .displays
        .iter()
        .map(|d| fullscreen && ((focus && d.has_windows) || d.covered))
        .collect();
    let mut commands = Vec::new();
    // Upstream takes "per display" for "all" in the duplicate layout. Here a copy that nobody can
    // see pauses alone, and catches up with the others when it is seen again (PAUSE-15).
    if settings.display_pause_settings == DisplayPause::all {
        commands.push(playback(pauses.iter().any(|p| *p), Target::All));
    } else if settings.wallpaper_arrangement == WallpaperArrangement::span {
        commands.push(playback(pauses.iter().all(|p| *p), Target::All));
    } else {
        for (display, pause) in state.displays.iter().zip(pauses) {
            commands.push(playback(pause, Target::Display(display.display.clone())));
        }
    }
    let selected = selected_audio_display(settings, &state.displays);
    for (i, display) in state.displays.iter().enumerate() {
        let muted = (settings.audio_only_on_desktop && display.has_windows)
            || (settings.wallpaper_arrangement == WallpaperArrangement::per
                && settings.display_audio_output == DisplayAudioMode::selection
                && state.displays.len() > 1
                && Some(i) != selected);
        commands.push(PlaybackCommand::Volume(
            Target::Display(display.display.clone()),
            if muted {
                0
            } else {
                settings.audio_volume_global
            },
        ));
    }
    commands
}

/// Remember effective state per display, including transitions between All and Display.
#[derive(Default)]
pub struct CommandChanges {
    previous: Vec<(DisplayMonitor, Option<bool>, Option<i32>)>,
    pause_without_display: Option<bool>,
}
impl CommandChanges {
    pub fn reset(&mut self) {
        self.previous.clear();
        self.pause_without_display = None;
    }
    pub fn update(
        &mut self,
        displays: &[DisplayState],
        commands: Vec<PlaybackCommand>,
    ) -> Vec<PlaybackCommand> {
        if displays.is_empty() {
            // A spanning wallpaper stays alive when a session switch removes every display.
            self.previous.clear();
            return commands
                .into_iter()
                .filter(|command| {
                    let paused = match command {
                        PlaybackCommand::Pause(Target::All) => true,
                        PlaybackCommand::Play(Target::All) => false,
                        _ => return false,
                    };
                    self.pause_without_display.replace(paused) != Some(paused)
                })
                .collect();
        }
        self.pause_without_display = None;
        self.previous.retain(|(old, _, _)| {
            displays.iter().any(|d| {
                crate::display::same_display(old, &d.display, DisplayIdentificationMode::deviceId)
            })
        });
        for d in displays {
            if !self.previous.iter().any(|(old, _, _)| {
                crate::display::same_display(old, &d.display, DisplayIdentificationMode::deviceId)
            }) {
                self.previous.push((d.display.clone(), None, None));
            }
        }
        commands.into_iter().filter(|command| {
            let (target, pause, volume) = match command { PlaybackCommand::Pause(t)=>(t,Some(true),None), PlaybackCommand::Play(t)=>(t,Some(false),None), PlaybackCommand::Volume(t,v)=>(t,None,Some(*v)) };
            let mut changed=false;
            for (display,old_pause,old_volume) in &mut self.previous {
                if matches!(target,Target::All) || matches!(target,Target::Display(d) if crate::display::same_display(display,d,DisplayIdentificationMode::deviceId)) {
                    if let Some(p)=pause { changed |= *old_pause!=Some(p); *old_pause=Some(p); }
                    if let Some(v)=volume { changed |= *old_volume!=Some(v); *old_volume=Some(v); }
                }
            } changed
        }).collect()
    }
}

/// Upstream's last matching app rule wins; unsupported ignore/kill never pause.
pub fn app_rule_pause(name: &str, rules: &[(String, AppRules)]) -> bool {
    rules
        .iter()
        .rev()
        .find(|(app, _)| app.eq_ignore_ascii_case(name))
        .is_some_and(|(_, rule)| *rule == AppRules::pause)
}
