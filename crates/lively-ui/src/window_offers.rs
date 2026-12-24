// The built-in wallpapers in the library that are not downloaded yet: their button, their
// progress and what follows. The downloading itself is `lively_ui::offers`.
use super::*;
use lively_ui::offers::{self, Downloads, Event};
use std::collections::HashMap;
use tokio_util::sync::CancellationToken;

/// The pointer rests on a tile for this long before its address is looked up.
const RESTS: std::time::Duration = std::time::Duration::from_millis(120);

thread_local! {
    static HOVER: slint::Timer = slint::Timer::default();
}

#[derive(Default)]
pub struct OfferState {
    downloads: Option<Downloads>,
    /// By the id of the entry.
    running: HashMap<String, Running>,
    /// Goes to the desktop when it is there.
    chosen: Option<String>,
}

struct Running {
    cancel: CancellationToken,
    progress: String,
}

fn offer(state: &State, id: &str) -> Option<offers::Offer> {
    offers::folder_name(id)?;
    state
        .library
        .entries
        .iter()
        .find(|entry| entry.id == id)
        .and_then(|entry| entry.offer.clone())
}

fn progress_text(downloaded: u64, total: u64) -> String {
    lively_gallery::progress_text(&lively_gallery::DownloadProgress {
        percent: 0,
        downloaded,
        total: Some(total),
    })
}

fn downloads(state: &mut State) -> Result<&Downloads, lively_ui::UiError> {
    if state.offers.downloads.is_none() {
        let mut client = offers::client();
        // The tests have a server of their own.
        if cfg!(test) {
            client = client.https_only(false).no_proxy();
        }
        state.offers.downloads = Some(Downloads::start(client)?);
    }
    Ok(state.offers.downloads.as_ref().expect("just started"))
}

/// The pointer came to a tile or left it.
pub fn hover(app: &App, id: &str, hovered: bool) {
    if offers::folder_name(id).is_none() {
        return;
    }
    let (app, id) = (app.clone(), id.to_owned());
    HOVER.with(|timer| {
        if !hovered {
            return timer.stop();
        }
        timer.start(slint::TimerMode::SingleShot, RESTS, move || {
            let mut state = app.state();
            if state.offers.running.contains_key(&id) {
                return;
            }
            if let Some(offer) = offer(&state, &id)
                && let Ok(downloads) = downloads(&mut state)
            {
                downloads.prepare(&offer);
            }
        });
    });
}

/// The actions of a tile that is only offered. `false`: not one of them.
pub fn action(app: &App, ui: &MainWindow, action: &str, id: &str) -> bool {
    if action == "set" {
        // Whatever was chosen before, this is newer.
        app.state().offers.chosen = None;
    }
    if offers::folder_name(id).is_none() {
        return false;
    }
    match action {
        "set" | "download" => start(app, ui, id, action == "set"),
        "gallery-cancel" => {
            if let Some(running) = app.state().offers.running.get(id) {
                running.cancel.cancel();
            }
        }
        _ => return false,
    }
    true
}

fn start(app: &App, ui: &MainWindow, id: &str, choose: bool) {
    let mut state = app.state();
    let (Some(offer), Some(folder), Some(library)) = (
        offer(&state, id),
        offers::folder_name(id),
        state.library_root(),
    ) else {
        return;
    };
    if choose {
        state.offers.chosen = Some(id.into());
    }
    if !state.offers.running.contains_key(id) {
        let cancel = CancellationToken::new();
        let shared = Mutex::new(app.clone());
        let entry = id.to_owned();
        let size = offer.size;
        let report = move |event| {
            let app = shared.lock().expect("download callback").clone();
            let id = entry.clone();
            let window = app.window.clone();
            let _ = window.upgrade_in_event_loop(move |ui| apply(&app, &ui, &id, size, event));
        };
        match downloads(&mut state) {
            Ok(downloads) => {
                downloads.fetch(offer, folder, Path::new(&library), cancel.clone(), report);
            }
            Err(error) => {
                state.offers.chosen = None;
                ui.set_notification(error.0.into());
                return;
            }
        }
        state.offers.running.insert(
            id.into(),
            Running {
                cancel,
                progress: progress_text(0, size),
            },
        );
    }
    refresh_library(ui, &state);
}

fn apply(app: &App, ui: &MainWindow, id: &str, size: u64, event: Event) {
    let mut state = app.state();
    if let Event::Progress(downloaded) = event {
        if let Some(running) = state.offers.running.get_mut(id) {
            running.progress = progress_text(downloaded, size);
            if ui.get_page() == "Library" && !ui.window().is_minimized() {
                refresh_library(ui, &state);
            }
        }
        return;
    }
    state.offers.running.remove(id);
    let chosen = state.offers.chosen.take_if(|chosen| chosen == id).is_some();
    refresh_library(ui, &state);
    match event {
        Event::Installed(folder) => {
            let root = state.library_root();
            drop(state);
            if let Some(root) = root {
                app.send(Command::Library { root });
            }
            if chosen {
                perform(app, "set", &folder.to_string_lossy());
            }
        }
        Event::Failed(error) => {
            let label = state.text("TextError");
            ui.set_notification(format!("{label}: {}", error.0).into());
        }
        Event::Cancelled | Event::Progress(_) => {}
    }
}

/// "3.5/12 MB" while it is fetched.
pub fn progress(state: &State, id: &str) -> Option<String> {
    state
        .offers
        .running
        .get(id)
        .map(|running| running.progress.clone())
}

/// Whether it goes to the desktop when it is there.
pub fn chosen(state: &State, id: &str) -> bool {
    state.offers.chosen.as_deref() == Some(id)
}

pub fn is_downloading(state: &State) -> bool {
    !state.offers.running.is_empty()
}

pub fn cancel_all(state: &mut State) {
    for (_, running) in state.offers.running.drain() {
        running.cancel.cancel();
    }
    state.offers.chosen = None;
}
