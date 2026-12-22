//! The built-in wallpapers that are not in the package. The package carries a few small ones
//! and a list of numbered packs (`bundle/wallpapers/download.json`); one thread fetches the
//! packs this profile has not had yet, and the core's thread puts them in the library.
use crate::state::State;
use lively_common::{
    archive, constants,
    file_util::{checksum_sha256, reject_link},
    network::HttpDownloadService,
};
use std::{
    path::{Path, PathBuf},
    sync::{atomic::AtomicBool, mpsc},
    time::Duration,
};

/// How long to wait before each new attempt; after the last one, the next start tries again.
const RETRIES: [Duration; 3] = [
    Duration::from_secs(30),
    Duration::from_secs(5 * 60),
    Duration::from_secs(30 * 60),
];
/// Kept inside the library, so that placing a wallpaper is only a rename.
const FOLDER: &str = ".download";

#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub struct Pack {
    pub version: i32,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

/// The packs above `installed`, in order. No list means that everything is in the package.
pub fn missing(application: &Path, installed: i32) -> anyhow::Result<Vec<Pack>> {
    #[derive(serde::Deserialize)]
    struct List {
        packs: Vec<Pack>,
    }
    let list = application.join("bundle/wallpapers/download.json");
    if !list.is_file() {
        return Ok(Vec::new());
    }
    let mut packs = lively_models::from_slice::<List>(&std::fs::read(list)?)?.packs;
    packs.retain(|pack| pack.version > installed);
    packs.sort_by_key(|pack| pack.version);
    Ok(packs)
}

enum Step {
    /// Per cent of everything that has to be fetched.
    Progress(u8),
    /// A pack, unpacked into a folder of its own.
    Ready { version: i32, folder: PathBuf },
    /// Offline, for example. The next attempt follows by itself.
    Waiting,
}

pub struct Packs {
    steps: mpsc::Receiver<Step>,
    library: PathBuf,
    /// Dropping it ends a wait and the download.
    _stop: mpsc::Sender<()>,
}

impl Packs {
    /// `wake` runs on the download thread after each step.
    pub fn start(
        state: &State,
        application: &Path,
        wake: impl Fn() + Send + 'static,
    ) -> anyhow::Result<Option<Self>> {
        Self::start_with(state, application, &RETRIES, wake)
    }

    fn start_with(
        state: &State,
        application: &Path,
        retries: &'static [Duration],
        wake: impl Fn() + Send + 'static,
    ) -> anyhow::Result<Option<Self>> {
        let Some(library) = state.settings.wallpaper_dir.as_deref().map(PathBuf::from) else {
            return Ok(None);
        };
        let packs = missing(application, state.settings.wallpaper_bundle_version)?;
        if packs.is_empty() {
            return Ok(None);
        }
        let (sender, steps) = mpsc::channel();
        let (stop, stopped) = mpsc::channel::<()>();
        let folder = library.join(FOLDER);
        std::thread::Builder::new()
            .name("wallpaper packs".into())
            .spawn(move || {
                // False once the core has stopped listening.
                let tell = |step| {
                    let heard = sender.send(step).is_ok();
                    wake();
                    heard
                };
                fetch_all(&packs, &folder, retries, &stopped, tell);
                drop(sender);
                wake();
            })?;
        Ok(Some(Self {
            steps,
            library,
            _stop: stop,
        }))
    }

    /// Handle what the thread has done so far. True when there is nothing left to wait for.
    pub fn advance(&mut self, state: &mut State) -> bool {
        loop {
            let done = match self.steps.try_recv() {
                Ok(Step::Progress(percent)) => {
                    show(state, Some(percent));
                    false
                }
                Ok(Step::Waiting) => {
                    show(state, None);
                    false
                }
                Ok(Step::Ready { version, folder }) => match self.place(state, version, &folder) {
                    Ok(()) => false,
                    Err(error) => {
                        tracing::warn!("cannot add wallpaper pack {version}: {error:#}");
                        true
                    }
                },
                Err(mpsc::TryRecvError::Empty) => return false,
                Err(mpsc::TryRecvError::Disconnected) => true,
            };
            if done {
                show(state, None);
                let _ = std::fs::remove_dir_all(self.library.join(FOLDER));
                return true;
            }
        }
    }

    fn place(&self, state: &mut State, version: i32, folder: &Path) -> anyhow::Result<()> {
        anyhow::ensure!(
            state.settings.wallpaper_dir.as_deref().map(Path::new) == Some(&self.library),
            "the library has moved"
        );
        let wallpapers = self.library.join(constants::WALLPAPER_INSTALL_DIR);
        std::fs::create_dir_all(&wallpapers)?;
        for entry in std::fs::read_dir(folder)? {
            let entry = entry?;
            let target = wallpapers.join(entry.file_name());
            // One that is already there may have been changed by the user.
            if !target.exists() {
                std::fs::rename(entry.path(), target)?;
            }
        }
        let before = std::mem::replace(&mut state.settings.wallpaper_bundle_version, version);
        if let Err(error) = state.save_settings() {
            state.settings.wallpaper_bundle_version = before;
            return Err(error);
        }
        if let Some(runner) = state.runner.as_mut() {
            let _ = runner.send("LM RELOADLIBRARY");
        }
        Ok(())
    }
}

fn show(state: &mut State, percent: Option<u8>) {
    if let Some(runner) = state.runner.as_mut() {
        runner.set_download(percent);
    }
}

fn fetch_all(
    packs: &[Pack],
    folder: &Path,
    retries: &[Duration],
    stopped: &mpsc::Receiver<()>,
    tell: impl Fn(Step) -> bool,
) {
    let http = HttpDownloadService::default();
    let total = packs.iter().map(|pack| pack.size).sum::<u64>().max(1);
    let mut retries = retries.iter();
    let mut finished = 0;
    let mut shown = None;
    let mut index = 0;
    while let Some(pack) = packs.get(index) {
        let mut heard = true;
        let result = fetch(&http, pack, folder, |bytes| {
            // Steps of 5 % are enough for a bar and wake the core at most 20 times.
            let percent = ((finished + bytes) * 20 / total * 5).min(100) as u8;
            if shown != Some(percent) {
                shown = Some(percent);
                heard = tell(Step::Progress(percent));
            }
            heard
        });
        match result {
            Ok(unpacked) => {
                let step = Step::Ready {
                    version: pack.version,
                    folder: unpacked,
                };
                if !tell(step) {
                    return;
                }
                finished += pack.size;
                index += 1;
            }
            Err(error) => {
                tracing::warn!("wallpaper pack {}: {error:#}", pack.version);
                shown = None;
                let Some(wait) = retries.next() else { return };
                if !tell(Step::Waiting)
                    || stopped.recv_timeout(*wait) != Err(mpsc::RecvTimeoutError::Timeout)
                {
                    return;
                }
            }
        }
    }
}

/// Download one pack, check it against the list in the package and unpack it.
fn fetch(
    http: &HttpDownloadService,
    pack: &Pack,
    folder: &Path,
    mut progress: impl FnMut(u64) -> bool,
) -> anyhow::Result<PathBuf> {
    std::fs::create_dir_all(folder)?;
    reject_link(folder)?;
    let file = folder.join(format!("{}.zip", pack.version));
    let cancel = AtomicBool::new(false);
    http.download_file(&pack.url, &file, &cancel, |bytes, _| {
        if bytes > pack.size || !progress(bytes) {
            cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    })?;
    let unpacked = folder.join(pack.version.to_string());
    if unpacked.exists() {
        std::fs::remove_dir_all(&unpacked)?;
    }
    let result = if checksum_sha256(&file)?.eq_ignore_ascii_case(&pack.sha256) {
        archive::extract(&file, &unpacked, false).map_err(Into::into)
    } else {
        Err(anyhow::anyhow!("the download is not the expected file"))
    };
    std::fs::remove_file(&file)?;
    result.map(|()| unpacked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::{
        io::{Read, Write},
        net::TcpListener,
        time::Instant,
    };

    /// Answers one request after the other and returns the paths that were asked for.
    fn serve(answers: Vec<Option<Vec<u8>>>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let served = std::thread::spawn(move || {
            let mut asked = Vec::new();
            for answer in answers {
                let (mut socket, _) = listener.accept().unwrap();
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    let mut byte = [0];
                    socket.read_exact(&mut byte).unwrap();
                    request.push(byte[0]);
                }
                let request = String::from_utf8(request).unwrap();
                asked.push(request.split(' ').nth(1).unwrap().to_owned());
                let Some(body) = answer else { continue };
                write!(
                    socket,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )
                .unwrap();
                let _ = socket.write_all(&body);
            }
            asked
        });
        (address, served)
    }

    struct Fixture {
        root: tempfile::TempDir,
        state: State,
    }
    impl Fixture {
        fn new() -> Self {
            let root = tempfile::tempdir().unwrap();
            let state = State::open(&root.path().join("data"), true).unwrap();
            Self { root, state }
        }
        fn application(&self) -> PathBuf {
            self.root.path().join("app")
        }
        fn wallpapers(&self) -> PathBuf {
            Path::new(self.state.settings.wallpaper_dir.as_deref().unwrap())
                .join(constants::WALLPAPER_INSTALL_DIR)
        }
        fn zip(&self, name: &str) -> Vec<u8> {
            let folder = self.root.path().join("source").join(name);
            std::fs::create_dir_all(folder.join(name)).unwrap();
            std::fs::write(folder.join(name).join("LivelyInfo.json"), name).unwrap();
            let file = folder.with_extension("zip");
            archive::create_from_folders(&file, &[folder]).unwrap();
            std::fs::read(file).unwrap()
        }
        fn list(&self, address: &str, packs: &[(i32, &[u8])]) {
            let packs: Vec<_> = packs
                .iter()
                .map(|(version, zip)| {
                    serde_json::json!({
                        "version": version,
                        "url": format!("{address}/{version}.zip"),
                        "size": zip.len(),
                        "sha256": format!("{:x}", Sha256::digest(zip)),
                    })
                })
                .collect();
            let folder = self.application().join("bundle/wallpapers");
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(
                folder.join("download.json"),
                serde_json::json!({ "packs": packs }).to_string(),
            )
            .unwrap();
        }
        fn run(&mut self, retries: &'static [Duration]) {
            let application = self.application();
            let (wake, woken) = mpsc::channel();
            let mut packs = Packs::start_with(&self.state, &application, retries, move || {
                let _ = wake.send(());
            })
            .unwrap()
            .unwrap();
            let deadline = Instant::now() + Duration::from_secs(20);
            while !packs.advance(&mut self.state) {
                let left = deadline.saturating_duration_since(Instant::now());
                if woken.recv_timeout(left) == Err(mpsc::RecvTimeoutError::Timeout) {
                    panic!("the packs did not finish");
                }
            }
        }
    }

    #[test]
    // FIRST-02: packs are added in order, each once, and a wallpaper that is there stays.
    fn missing_packs_are_fetched_in_order_and_only_once() {
        let mut f = Fixture::new();
        let (first, second) = (f.zip("first"), f.zip("second"));
        let (address, served) = serve(vec![Some(first.clone()), Some(second.clone())]);
        f.list(
            &address,
            &[(3, &second), (1, b"had it already"), (2, &first)],
        );
        f.state.settings.wallpaper_bundle_version = 1;
        let edited = f.wallpapers().join("second");
        std::fs::create_dir_all(&edited).unwrap();
        std::fs::write(edited.join("LivelyInfo.json"), "edited").unwrap();
        f.run(&[]);
        assert_eq!(served.join().unwrap(), ["/2.zip", "/3.zip"]);
        let read = |name: &str| {
            std::fs::read_to_string(f.wallpapers().join(name).join("LivelyInfo.json")).unwrap()
        };
        assert_eq!(
            (read("first"), read("second")),
            ("first".into(), "edited".into())
        );
        let saved: lively_models::SettingsModel =
            lively_common::JsonStorage::load(&f.state.paths.user_settings_path).unwrap();
        assert_eq!(saved.wallpaper_bundle_version, 3);
        assert!(!f.wallpapers().with_file_name(FOLDER).exists());
        assert!(
            Packs::start(&f.state, &f.application(), || {})
                .unwrap()
                .is_none()
        );
    }

    #[test]
    // FIRST-02: a broken connection and a changed file are tried again and never installed.
    fn a_failed_or_changed_download_is_tried_again() {
        let mut f = Fixture::new();
        let zip = f.zip("wallpaper");
        let mut changed = zip.clone();
        changed[40] ^= 1;
        let mut longer = zip.clone();
        longer.extend([0; 40_000]);
        let answers = vec![None, Some(changed), Some(longer), Some(zip.clone())];
        let (address, served) = serve(answers);
        f.list(&address, &[(1, &zip)]);
        f.run(&[Duration::ZERO; 2]);
        assert_eq!(f.state.settings.wallpaper_bundle_version, -1);
        assert!(!f.wallpapers().join("wallpaper").exists());
        f.run(&[]);
        assert_eq!(served.join().unwrap().len(), 4);
        assert_eq!(f.state.settings.wallpaper_bundle_version, 1);
        assert!(f.wallpapers().join("wallpaper").is_dir());
    }

    #[test]
    // FIRST-02: nothing is put into a library that is no longer the user's.
    fn a_library_that_moves_meanwhile_gets_the_packs_at_the_next_start() {
        let mut f = Fixture::new();
        let zip = f.zip("wallpaper");
        let (address, served) = serve(vec![Some(zip.clone()), Some(zip.clone())]);
        f.list(&address, &[(1, &zip)]);
        let (wake, woken) = mpsc::channel();
        let mut packs = Packs::start(&f.state, &f.application(), move || {
            let _ = wake.send(());
        })
        .unwrap()
        .unwrap();
        let moved = f.root.path().join("moved");
        f.state.settings.wallpaper_dir = Some(moved.to_string_lossy().into_owned());
        while !packs.advance(&mut f.state) {
            woken.recv_timeout(Duration::from_secs(20)).unwrap();
        }
        assert_eq!(f.state.settings.wallpaper_bundle_version, -1);
        assert!(!moved.exists());
        f.run(&[]);
        assert!(moved.join("wallpapers/wallpaper").is_dir());
        served.join().unwrap();
    }

    #[test]
    fn stopping_ends_a_wait_at_once() {
        let f = Fixture::new();
        let (address, served) = serve(vec![None]);
        f.list(&address, &[(1, b"zip")]);
        let (wake, woken) = mpsc::channel();
        let packs = Packs::start(&f.state, &f.application(), move || {
            let _ = wake.send(());
        })
        .unwrap()
        .unwrap();
        served.join().unwrap();
        woken.recv_timeout(Duration::from_secs(20)).unwrap();
        drop(packs);
        // The thread owns `wake`, so its end closes the channel.
        while woken.recv_timeout(Duration::from_secs(5)).is_ok() {}
        assert_eq!(
            woken.recv_timeout(Duration::from_secs(5)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
    }
}
