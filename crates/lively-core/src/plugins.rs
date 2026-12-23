//! Player selection follows WallpaperPluginFactory; no deprecated player silently falls back.
//! Where upstream's settings say mpv, Lively's own player starts; `native_factory` hands the few
//! files that need mpv on to it.
use lively_models::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    Web,
    Mpv,
    Native,
    Wmf,
    LibVlc,
    Vlc,
    Application,
    PictureApi,
}
pub fn select(
    kind: WallpaperType,
    settings: &SettingsModel,
    packaged: bool,
    no_desktop: bool,
) -> anyhow::Result<Backend> {
    let backend = match kind {
        WallpaperType::web | WallpaperType::webaudio | WallpaperType::url => Backend::Web,
        WallpaperType::videostream => {
            if settings.is_video_player_for_streams {
                Backend::Mpv
            } else {
                Backend::Web
            }
        }
        WallpaperType::video => match settings.video_player {
            LivelyMediaPlayer::wmf => Backend::Wmf,
            LivelyMediaPlayer::libvlcExt => Backend::LibVlc,
            LivelyMediaPlayer::mpv => Backend::Native,
            LivelyMediaPlayer::vlc => Backend::Vlc,
            LivelyMediaPlayer::libmpv
            | LivelyMediaPlayer::libmpvExt
            | LivelyMediaPlayer::libvlc => {
                anyhow::bail!("DeprecatedPlayer: selected video player is deprecated")
            }
            _ => anyhow::bail!("PluginNotFound: unsupported video player"),
        },
        WallpaperType::gif => match settings.gif_player {
            LivelyGifPlayer::mpv => Backend::Native,
            LivelyGifPlayer::libvlcExt => Backend::LibVlc,
            LivelyGifPlayer::libmpvExt => {
                anyhow::bail!("DeprecatedPlayer: selected GIF player is deprecated")
            }
            _ => anyhow::bail!("PluginNotFound: selected GIF player is unavailable"),
        },
        WallpaperType::picture => match settings.picture_player {
            LivelyPicturePlayer::mpv => Backend::Native,
            LivelyPicturePlayer::wmf => Backend::Wmf,
            LivelyPicturePlayer::winApi => {
                if no_desktop {
                    Backend::Wmf
                } else {
                    Backend::PictureApi
                }
            }
            _ => anyhow::bail!("PluginNotFound: selected picture player is unavailable"),
        },
        WallpaperType::app
        | WallpaperType::bizhawk
        | WallpaperType::unity
        | WallpaperType::unityaudio
        | WallpaperType::godot => {
            anyhow::ensure!(
                !packaged,
                "MsixNotAllowed: Program wallpaper on MSIX package not allowed."
            );
            Backend::Application
        }
        _ => anyhow::bail!("PluginNotFound: unsupported wallpaper category {}", kind.0),
    };
    Ok(backend)
}
pub fn error_category(message: &str) -> i32 {
    if message.contains("WorkerW:") {
        0
    } else if message.contains("WallpaperPluginFail:") {
        2
    } else if message.contains("MediaCodecMissing:") {
        4
    } else if message.contains("PluginNotFound:") {
        3
    } else if message.contains("ScreenNotFound:") {
        6
    } else if message.contains("MsixNotAllowed:") {
        5
    } else if message.contains("WallpaperNotFound:") {
        1
    } else if message.contains("WebView2NotFound:") {
        8
    } else if message.contains("WallpaperFile:") {
        9
    } else {
        7
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    // RPC-17: the category a subscriber receives, in upstream's numbering.
    fn error_categories() {
        for (message, category) in [
            ("WorkerW: no desktop layer", 0),
            ("WallpaperNotFound: file not found: a.mp4", 1),
            ("WallpaperPluginFail: Error initializing", 2),
            ("PluginNotFound: mpv.exe", 3),
            ("MediaCodecMissing: hevc", 4),
            ("MsixNotAllowed: applications", 5),
            ("ScreenNotFound: 2", 6),
            ("WebView2NotFound: WebView2 not found", 8),
            ("anything else", 7),
            ("WallpaperFile: cannot play", 9),
        ] {
            assert_eq!(error_category(message), category, "{message}");
        }
    }
    #[test]
    // TYPE-09, TYPE-10, TYPE-11, TYPE-12: the player each setting value runs, or the error.
    fn media_routing_tables() {
        let run = |kind, adjust: &dyn Fn(&mut SettingsModel), no_desktop| {
            let mut settings = SettingsModel::default();
            adjust(&mut settings);
            select(kind, &settings, false, no_desktop).map_err(|e| e.to_string())
        };
        let video = |player| {
            run(
                WallpaperType::video,
                &move |s: &mut SettingsModel| s.video_player = player,
                true,
            )
        };
        for (player, backend) in [
            (LivelyMediaPlayer::wmf, Backend::Wmf),
            (LivelyMediaPlayer::libvlcExt, Backend::LibVlc),
            (LivelyMediaPlayer::mpv, Backend::Native),
            (LivelyMediaPlayer::vlc, Backend::Vlc),
        ] {
            assert_eq!(video(player), Ok(backend), "{player:?}");
        }
        for player in [
            LivelyMediaPlayer::libmpv,
            LivelyMediaPlayer::libmpvExt,
            LivelyMediaPlayer::libvlc,
        ] {
            let error = video(player).unwrap_err();
            assert!(error.starts_with("DeprecatedPlayer:"), "{player:?} {error}");
        }
        let gif = |player| {
            run(
                WallpaperType::gif,
                &move |s: &mut SettingsModel| s.gif_player = player,
                true,
            )
        };
        assert_eq!(gif(LivelyGifPlayer::mpv), Ok(Backend::Native));
        assert_eq!(gif(LivelyGifPlayer::libvlcExt), Ok(Backend::LibVlc));
        assert!(
            gif(LivelyGifPlayer::libmpvExt)
                .unwrap_err()
                .starts_with("DeprecatedPlayer:")
        );
        assert!(
            gif(LivelyGifPlayer::win10Img)
                .unwrap_err()
                .starts_with("PluginNotFound:")
        );
        let picture = |player, no_desktop| {
            run(
                WallpaperType::picture,
                &move |s: &mut SettingsModel| s.picture_player = player,
                no_desktop,
            )
        };
        assert_eq!(
            picture(LivelyPicturePlayer::mpv, false),
            Ok(Backend::Native)
        );
        assert_eq!(picture(LivelyPicturePlayer::wmf, false), Ok(Backend::Wmf));
        assert_eq!(
            picture(LivelyPicturePlayer::winApi, false),
            Ok(Backend::PictureApi)
        );
        assert!(
            picture(LivelyPicturePlayer::picture, false)
                .unwrap_err()
                .starts_with("PluginNotFound:")
        );
    }
    #[test]
    // TYPE-01..14: every wallpaper category, explicit deprecation, packaged app restriction and safe no-desktop pictures.
    fn routing_matches_upstream_and_keeps_desktop_picture_tests_isolated() {
        let mut settings = SettingsModel::default();
        for kind in [
            WallpaperType::web,
            WallpaperType::webaudio,
            WallpaperType::url,
            WallpaperType::videostream,
        ] {
            assert_eq!(select(kind, &settings, false, true).unwrap(), Backend::Web);
        }
        for kind in [
            WallpaperType::video,
            WallpaperType::gif,
            WallpaperType::picture,
        ] {
            assert_eq!(
                select(kind, &settings, false, true).unwrap(),
                Backend::Native
            );
        }
        for kind in [
            WallpaperType::app,
            WallpaperType::unity,
            WallpaperType::unityaudio,
            WallpaperType::godot,
            WallpaperType::bizhawk,
        ] {
            assert_eq!(
                select(kind, &settings, false, true).unwrap(),
                Backend::Application
            );
            assert_eq!(
                select(kind, &settings, true, true).unwrap_err().to_string(),
                "MsixNotAllowed: Program wallpaper on MSIX package not allowed."
            );
        }
        settings.video_player = LivelyMediaPlayer::libmpv;
        assert!(select(WallpaperType::video, &settings, false, true).is_err());
        settings.picture_player = LivelyPicturePlayer::winApi;
        assert_eq!(
            select(WallpaperType::picture, &settings, false, true).unwrap(),
            Backend::Wmf
        );
        assert_eq!(
            select(WallpaperType::picture, &settings, false, false).unwrap(),
            Backend::PictureApi
        );
        settings.is_video_player_for_streams = true;
        assert_eq!(
            select(WallpaperType::videostream, &settings, false, true).unwrap(),
            Backend::Mpv
        );
    }
}
