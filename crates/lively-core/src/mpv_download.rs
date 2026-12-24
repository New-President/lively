//! mpv is not in the package. Lively's own player shows nearly every video, GIF and picture; the
//! few wallpapers that need mpv fetch it once, from the address in the package
//! (`plugins/mpv/download.json`: mpv's own release, with its size and SHA-256 value). The
//! Microsoft C++ runtime that mpv needs comes the same way, from Microsoft. Both are kept in the
//! profile, as the folder of the application may be read-only.
use lively_common::{archive, file_util, network::HttpDownloadService};
use std::{
    path::{Path, PathBuf},
    pin::Pin,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

/// Between the attempts of a wallpaper that plays without mpv meanwhile.
pub const PATIENT: &[Duration] = &[Duration::from_secs(30), Duration::from_secs(5 * 60)];

#[derive(serde::Deserialize)]
struct Source {
    url: String,
    size: u64,
    sha256: String,
    /// The files of the runtime's archive that go beside mpv.
    #[serde(default)]
    files: Vec<PathBuf>,
    runtime: Option<Box<Source>>,
}

fn list() -> anyhow::Result<PathBuf> {
    Ok(match std::env::var_os("LIVELY_MPV_DOWNLOAD") {
        Some(list) => list.into(),
        None => crate::native_factory::app_dir()?.join("plugins/mpv/download.json"),
    })
}

fn source(list: &Path) -> anyhow::Result<Source> {
    let source: Source = lively_models::from_slice(&std::fs::read(list)?)?;
    for sha256 in [Some(&source), source.runtime.as_deref()]
        .into_iter()
        .flatten()
        .map(|source| &source.sha256)
    {
        anyhow::ensure!(
            sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit()),
            "wrong checksum in {}",
            list.display()
        );
    }
    Ok(source)
}

/// Where mpv is, or where [`fetch`] will put it.
pub fn locate(profile: &Path) -> anyhow::Result<PathBuf> {
    let shipped = crate::native_factory::executable("LIVELY_MPV", "plugins/mpv/mpv.exe");
    if shipped.is_ok() || std::env::var_os("LIVELY_MPV").is_some() {
        return shipped;
    }
    let list = list()?;
    anyhow::ensure!(list.is_file(), "PluginNotFound: mpv");
    // Another version of mpv gets a folder of its own.
    let version = &source(&list)?.sha256[..8];
    Ok(profile.join(format!("plugins/mpv-{version}/mpv.exe")))
}

/// Whether wallpapers that need mpv can have it.
pub fn available() -> bool {
    crate::native_factory::executable("LIVELY_MPV", "plugins/mpv/mpv.exe").is_ok()
        || (std::env::var_os("LIVELY_MPV").is_none() && list().is_ok_and(|list| list.is_file()))
}

pub type Arrival = Pin<Box<dyn Future<Output = anyhow::Result<()>>>>;

/// Ends when `executable`, an answer of [`locate`], is there. Dropping it stops the download.
pub fn fetch(executable: PathBuf, waits: &'static [Duration]) -> Arrival {
    Box::pin(async move {
        let list = list()?;
        let mut waits = waits.iter();
        loop {
            let error = match attempt(&list, &executable).await {
                Ok(()) => return Ok(()),
                Err(error) => error,
            };
            let Some(wait) = waits.next() else {
                return Err(error);
            };
            tracing::warn!("mpv: {error:#}");
            tokio::time::sleep(*wait).await;
        }
    })
}

async fn attempt(list: &Path, executable: &Path) -> anyhow::Result<()> {
    let (list, executable) = (list.to_owned(), executable.to_owned());
    let (sender, receiver) = tokio::sync::oneshot::channel();
    // A thread of its own: the core never waits for a download when it quits.
    std::thread::Builder::new()
        .name("mpv download".into())
        .spawn(move || {
            let result = install(&list, &executable, || sender.is_closed());
            let _ = sender.send(result);
        })?;
    receiver.await?
}

fn install(list: &Path, executable: &Path, unwanted: impl Fn() -> bool) -> anyhow::Result<()> {
    // Several wallpapers may ask at once; the others find the work done.
    static WORK: Mutex<()> = Mutex::new(());
    let _work = WORK.lock().unwrap_or_else(|error| error.into_inner());
    if executable.is_file() {
        return Ok(());
    }
    let folder = executable
        .parent()
        .ok_or_else(|| anyhow::anyhow!("no folder for mpv"))?;
    let plugins = folder
        .parent()
        .ok_or_else(|| anyhow::anyhow!("no folder for mpv"))?;
    let source = source(list)?;
    std::fs::create_dir_all(plugins)?;
    file_util::reject_link(plugins)?;
    // What an older version or an interrupted download left.
    for entry in std::fs::read_dir(plugins)?.flatten() {
        if entry.file_name().to_string_lossy().starts_with("mpv-") {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
    let unpacked = plugins.join("mpv-new");
    let result = (|| {
        download(&source, &unpacked, &unwanted)?;
        if let Some(runtime) = &source.runtime {
            let all = plugins.join("mpv-runtime");
            download(runtime, &all, &unwanted)?;
            let moved = runtime.files.iter().try_for_each(|file| {
                let name = file.file_name().unwrap_or_default();
                std::fs::rename(all.join(file), unpacked.join(name))
            });
            let _ = std::fs::remove_dir_all(&all);
            moved?;
        }
        anyhow::ensure!(
            unpacked.join("mpv.exe").is_file(),
            "the download has no mpv.exe"
        );
        // Renamed last, so that a folder with this name is always complete.
        Ok(std::fs::rename(&unpacked, folder)?)
    })();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&unpacked);
    }
    result
}

fn download(source: &Source, folder: &Path, unwanted: impl Fn() -> bool) -> anyhow::Result<()> {
    let file = folder.with_extension("zip");
    tracing::info!("Fetching {}", source.url);
    let cancel = AtomicBool::new(false);
    HttpDownloadService::default().download_file(&source.url, &file, &cancel, |bytes, _| {
        if bytes > source.size || unwanted() {
            cancel.store(true, Ordering::Relaxed);
        }
    })?;
    let result = (|| {
        anyhow::ensure!(
            file_util::checksum_sha256(&file)?.eq_ignore_ascii_case(&source.sha256),
            "the download is not the expected file"
        );
        Ok(archive::extract(&file, folder, false)?)
    })();
    let _ = std::fs::remove_file(&file);
    result
}
