use serde::{Deserialize, Serialize};
/// Active fields in upstream NowPlayingEventArgs.cs. Colors is commented out there.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct NowPlaying {
    pub album_artist: Option<String>,
    pub album_title: Option<String>,
    pub album_track_count: i32,
    pub artist: Option<String>,
    pub genres: Option<Vec<String>>,
    pub playback_type: Option<String>,
    pub subtitle: Option<String>,
    pub thumbnail: Option<String>,
    pub title: Option<String>,
    pub track_number: i32,
}

/// `Windows.Media.MediaPlaybackType` under the names upstream's
/// `NPSMLib.MediaPlaybackMode` sends to wallpapers: music is "Audio".
fn playback_type_name(value: i32) -> &'static str {
    match value {
        1 => "Audio",
        2 => "Video",
        3 => "Image",
        _ => "Unknown",
    }
}

/// Whether `track` should be reported after `last`, as
/// `NpsmNowPlayingService.UpdateMedia` decides: tracks without a title are
/// ignored; otherwise the title, artist or artwork must have changed. Artwork
/// that disappears does not count.
fn update(last: &mut Option<NowPlaying>, track: NowPlaying) -> Option<NowPlaying> {
    if track.title.as_deref().is_none_or(str::is_empty) {
        return None;
    }
    let changed = last.as_ref().is_none_or(|old| {
        track.title != old.title
            || track.artist != old.artist
            || (track.thumbnail.is_some() && track.thumbnail != old.thumbnail)
    });
    changed.then(|| {
        *last = Some(track.clone());
        track
    })
}

fn apply_session_state(
    last: &mut Option<NowPlaying>,
    session_reading: Option<Result<Option<NowPlaying>, String>>,
) -> Option<Result<Option<NowPlaying>, String>> {
    match session_reading {
        Some(Ok(Some(track))) => update(last, track).map(|track| Ok(Some(track))),
        Some(Ok(None)) => None,
        Some(Err(err)) => Some(Err(err)),
        None => {
            *last = None;
            Some(Ok(None))
        }
    }
}

/// Windows 10 gives some players' artwork transparent borders: when the corner
/// pixel is transparent, upstream crops to the 233x233 picture at (34, 1).
fn crop_artwork(bytes: Vec<u8>, windows_11: bool) -> Vec<u8> {
    if windows_11 {
        return bytes;
    }
    let Ok(picture) = image::load_from_memory(&bytes) else {
        return bytes;
    };
    let picture = picture.into_rgba8();
    if picture.get_pixel_checked(0, 0).is_none_or(|p| p[3] != 0) {
        return bytes;
    }
    // Parts of the rectangle outside the source stay transparent, as with GDI+.
    let mut cropped = image::RgbaImage::new(233, 233);
    for (x, y, pixel) in cropped.enumerate_pixels_mut() {
        if let Some(source) = picture.get_pixel_checked(x + 34, y + 1) {
            *pixel = *source;
        }
    }
    let mut out = std::io::Cursor::new(Vec::new());
    match cropped.write_to(&mut out, image::ImageFormat::Png) {
        Ok(()) => out.into_inner(),
        Err(_) => bytes,
    }
}

#[link(name = "ntdll")]
unsafe extern "system" {
    fn RtlGetVersion(info: *mut windows::Win32::System::SystemInformation::OSVERSIONINFOW) -> i32;
}
fn windows_11_or_later() -> bool {
    let mut info = windows::Win32::System::SystemInformation::OSVERSIONINFOW {
        dwOSVersionInfoSize: std::mem::size_of::<
            windows::Win32::System::SystemInformation::OSVERSIONINFOW,
        >() as u32,
        ..Default::default()
    };
    // SAFETY: info is writable and states its own size. Unlike GetVersionEx,
    // RtlGetVersion does not depend on the application manifest.
    let status = unsafe { RtlGetVersion(&mut info) };
    status != 0 || info.dwBuildNumber >= 22000
}

use crate::source::EventSource;
use base64::Engine;
use windows::{
    Foundation::TypedEventHandler,
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
    },
    Storage::Streams::DataReader,
};
/// GSMTC has documented session events and exposes all active upstream fields.
/// No polling is used. Event tokens are removed before the worker exits.
pub fn source() -> EventSource<Result<Option<NowPlaying>, String>> {
    EventSource::new(|stop, emit| {
        let result = (|| -> windows::core::Result<()> {
            let _apartment = crate::audio::ComApartment::new()?;
            let manager = Manager::RequestAsync()?.join()?;
            let (tx, rx) = std::sync::mpsc::channel();
            let changed = tx.clone();
            let token = manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
                let _ = changed.send(());
                Ok(())
            }))?;
            // One forwarding thread waits on stop, allowing all events to use one blocking queue.
            let stopped = tx.clone();
            let stopper = crate::source::StopBridge::new(stop, move || {
                let _ = stopped.send(());
            });
            let mut binding: Option<(Session, i64, i64)> = None;
            let mut last: Option<NowPlaying> = None;
            loop {
                if stopper.finished() {
                    break;
                }
                if let Some((s, a, b)) = binding.take() {
                    let _ = s.RemoveMediaPropertiesChanged(a);
                    let _ = s.RemovePlaybackInfoChanged(b);
                }
                let reading = match manager.GetCurrentSession() {
                    Ok(s) => {
                        let a_tx = tx.clone();
                        let a =
                            s.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                                let _ = a_tx.send(());
                                Ok(())
                            }))?;
                        let b_tx = tx.clone();
                        let b = s.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                            let _ = b_tx.send(());
                            Ok(())
                        }))?;
                        let result = read(&s).map_err(|e| e.to_string());
                        binding = Some((s, a, b));
                        Some(result)
                    }
                    Err(_) => None,
                };
                if let Some(event) = apply_session_state(&mut last, reading) {
                    emit(event);
                }
                if rx.recv().is_err() {
                    break;
                }
            }
            if let Some((s, a, b)) = binding {
                let _ = s.RemoveMediaPropertiesChanged(a);
                let _ = s.RemovePlaybackInfoChanged(b);
            }
            manager.RemoveCurrentSessionChanged(token)?;
            drop(stopper);
            Ok(())
        })();
        if let Err(e) = result {
            emit(Err(e.to_string()));
        }
    })
}
fn read(session: &Session) -> windows::core::Result<Option<NowPlaying>> {
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status;
    let playback = session.GetPlaybackInfo()?;
    if !matches!(
        playback.PlaybackStatus()?,
        Status::Playing | Status::Paused | Status::Changing | Status::Opened
    ) {
        return Ok(None);
    }
    let m = session.TryGetMediaPropertiesAsync()?.join()?;
    if m.Title()?.is_empty() {
        // Reading the artwork is pointless: `update` ignores untitled tracks.
        return Ok(None);
    }
    let thumbnail = match m.Thumbnail() {
        Ok(t) => {
            let stream = t.OpenReadAsync()?.join()?;
            let reader = DataReader::CreateDataReader(&stream)?;
            let size = u32::try_from(stream.Size()?).map_err(|_| {
                windows::core::Error::from_hresult(windows::core::HRESULT(0x80070057u32 as i32))
            })?;
            reader.LoadAsync(size)?.join()?;
            let mut bytes = vec![0; size as usize];
            reader.ReadBytes(&mut bytes)?;
            let bytes = crop_artwork(bytes, windows_11_or_later());
            Some(base64::engine::general_purpose::STANDARD.encode(bytes))
        }
        Err(_) => None,
    };
    let genres = m.Genres()?;
    let mut g = vec![];
    for i in 0..genres.Size()? {
        g.push(genres.GetAt(i)?.to_string());
    }
    let playback_type = m
        .PlaybackType()
        .ok()
        .and_then(|x| x.Value().ok())
        .map(|x| playback_type_name(x.0).to_owned());
    Ok(Some(NowPlaying {
        album_artist: Some(m.AlbumArtist()?.to_string()),
        album_title: Some(m.AlbumTitle()?.to_string()),
        album_track_count: m.AlbumTrackCount()?,
        artist: Some(m.Artist()?.to_string()),
        genres: Some(g),
        playback_type,
        subtitle: Some(m.Subtitle()?.to_string()),
        thumbnail,
        title: Some(m.Title()?.to_string()),
        track_number: m.TrackNumber()?,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn upstream_json_fields() {
        let json = serde_json::to_value(NowPlaying::default()).unwrap();
        let object = json.as_object().unwrap();
        assert_eq!(object.len(), 10);
        assert!(object.contains_key("Thumbnail"));
        assert!(object.contains_key("PlaybackType"));
        assert!(!object.contains_key("Colors"));
        assert!(json["Thumbnail"].is_null());
    }
    #[test]
    fn playback_type_names_are_upstreams() {
        let names: Vec<_> = (0..4).map(playback_type_name).collect();
        assert_eq!(names, ["Unknown", "Audio", "Video", "Image"]);
    }
    fn track(title: &str, artist: &str, thumbnail: Option<&str>) -> NowPlaying {
        NowPlaying {
            title: Some(title.into()),
            artist: Some(artist.into()),
            thumbnail: thumbnail.map(Into::into),
            ..Default::default()
        }
    }
    #[test]
    // NP-02 and the change filter of NP-01.
    fn untitled_and_unchanged_tracks_are_not_reported() {
        let mut last = None;
        assert!(update(&mut last, track("", "artist", Some("art"))).is_none());
        assert!(update(&mut last, NowPlaying::default()).is_none());
        assert!(last.is_none());
        for (next, reported) in [
            (track("one", "a", None), true),
            (track("one", "a", None), false),
            (track("one", "a", Some("art")), true),
            // Vanishing artwork and other fields do not count.
            (track("one", "a", None), false),
            (
                NowPlaying {
                    album_title: Some("album".into()),
                    ..track("one", "a", Some("art"))
                },
                false,
            ),
            (track("one", "a", Some("new art")), true),
            (track("one", "b", Some("new art")), true),
            (track("two", "b", Some("new art")), true),
            (track("", "b", None), false),
            (track("two", "b", Some("new art")), false),
        ] {
            assert_eq!(
                update(&mut last, next.clone()).is_some(),
                reported,
                "{next:?}"
            );
        }
    }
    fn png(width: u32, height: u32, corner_alpha: u8) -> Vec<u8> {
        let mut picture = image::RgbaImage::from_fn(width, height, |x, y| {
            image::Rgba([x as u8, y as u8, 7, 255])
        });
        picture.get_pixel_mut(0, 0)[3] = corner_alpha;
        let mut out = std::io::Cursor::new(Vec::new());
        picture.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }
    #[test]
    // NP-04: fixture image with an alpha corner.
    fn windows_10_artwork_with_a_transparent_corner_is_cropped() {
        let bordered = png(300, 250, 0);
        let cropped = image::load_from_memory(&crop_artwork(bordered.clone(), false))
            .unwrap()
            .into_rgba8();
        assert_eq!(cropped.dimensions(), (233, 233));
        assert_eq!(cropped.get_pixel(0, 0).0, [34, 1, 7, 255]);
        assert_eq!(
            cropped.get_pixel(232, 232).0,
            [(232 + 34) as u8, 233, 7, 255]
        );
        // Windows 11 and opaque corners keep the original bytes.
        assert_eq!(crop_artwork(bordered.clone(), true), bordered);
        let opaque = png(300, 250, 255);
        assert_eq!(crop_artwork(opaque.clone(), false), opaque);
        assert_eq!(
            crop_artwork(b"not a picture".to_vec(), false),
            b"not a picture"
        );
        let small = image::load_from_memory(&crop_artwork(png(100, 100, 0), false))
            .unwrap()
            .into_rgba8();
        assert_eq!(small.dimensions(), (233, 233));
        assert_eq!(small.get_pixel(232, 232)[3], 0);
    }

    #[test]
    // NP-01, NP-03: reports track changes (title, artist, artwork), ignores stopped/closed
    // states, and reports a null track when the last session ends so a later session re-emits.
    fn session_lifecycle_reports_updates_and_null_when_last_session_ends() {
        let mut last = None;
        let first = track("Song A", "Artist 1", None);
        assert_eq!(
            apply_session_state(&mut last, Some(Ok(Some(first.clone())))),
            Some(Ok(Some(first.clone())))
        );
        assert_eq!(
            apply_session_state(&mut last, Some(Ok(Some(first.clone())))),
            None
        );

        let art_added = track("Song A", "Artist 1", Some("thumb-v1"));
        assert_eq!(
            apply_session_state(&mut last, Some(Ok(Some(art_added.clone())))),
            Some(Ok(Some(art_added.clone())))
        );
        let art_changed = track("Song A", "Artist 1", Some("thumb-v2"));
        assert_eq!(
            apply_session_state(&mut last, Some(Ok(Some(art_changed.clone())))),
            Some(Ok(Some(art_changed)))
        );
        let artist_changed = track("Song A", "Artist 2", Some("thumb-v2"));
        assert_eq!(
            apply_session_state(&mut last, Some(Ok(Some(artist_changed.clone())))),
            Some(Ok(Some(artist_changed)))
        );
        let title_changed = track("Song B", "Artist 2", Some("thumb-v2"));
        assert_eq!(
            apply_session_state(&mut last, Some(Ok(Some(title_changed.clone())))),
            Some(Ok(Some(title_changed.clone())))
        );

        // Stopped/closed playback reports nothing and keeps `last`.
        assert_eq!(apply_session_state(&mut last, Some(Ok(None))), None);
        assert_eq!(last, Some(title_changed.clone()));

        // Last session ending reports null and clears `last`.
        assert_eq!(apply_session_state(&mut last, None), Some(Ok(None)));
        assert_eq!(last, None);

        // A new session with the same track is reported again after `last` cleared.
        assert_eq!(
            apply_session_state(&mut last, Some(Ok(Some(title_changed.clone())))),
            Some(Ok(Some(title_changed)))
        );

        // Read errors surface to subscribers without losing state.
        assert_eq!(
            apply_session_state(&mut last, Some(Err("session closed".into()))),
            Some(Err("session closed".into()))
        );
    }
}
