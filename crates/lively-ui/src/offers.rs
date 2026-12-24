//! The built-in wallpapers that are not in the package. The package has a list of them with a
//! small picture each (`bundle/wallpapers/download.json`). The library offers them, and each is
//! fetched only when it is asked for.
use crate::{LibraryEntry, UiError};
use lively_common::{CommonPaths, JsonStorage, archive, constants, file_util};
use reqwest::{Client, ClientBuilder, Response, StatusCode, header::RANGE};
use std::{
    collections::HashMap,
    ops::Range,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::{sync::mpsc, task::JoinSet};
use tokio_util::sync::CancellationToken;

/// Starts the id of a library entry that is only offered; the folder's name follows.
pub const PREFIX: &str = "offer:";
/// Offers the user removed from the library, in the data folder.
const HIDDEN: &str = "HiddenWallpapers.json";
/// Kept inside the library, so that placing a wallpaper is only a rename.
const STAGING: &str = ".download";

/// Every connection starts slowly, and the server is far away, so a file comes in many parts.
/// Measured with 1.2, 2.1 and 7.2 MB: 1.2, 1.4 and 1.8 s, and only 0.4, 0.6 and 0.9 s over
/// connections that were open already.
const CONNECTIONS: u64 = 16;
const SMALLEST_PART: u64 = 64 * 1024;
const ATTEMPTS: u32 = 3;
/// The address behind a release's link stays valid for longer than this.
const ADDRESS_KNOWN: Duration = Duration::from_secs(4 * 60);
const PROGRESS: Duration = Duration::from_millis(250);

/// What is fetched for a library entry that is only offered.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize)]
pub struct Offer {
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(serde::Deserialize)]
struct Listed {
    folder: String,
    /// The number of upstream's bundle that brought it.
    version: i32,
    title: String,
    author: String,
    description: String,
    website: String,
    #[serde(rename = "type")]
    kind: i32,
    #[serde(flatten)]
    offer: Offer,
}

/// The name of the wallpaper's folder, if `id` is that of an offer.
pub fn folder_name(id: &str) -> Option<&str> {
    id.strip_prefix(PREFIX)
}

fn hidden(paths: &CommonPaths) -> Vec<String> {
    let file = paths.app_data_dir.join(HIDDEN);
    if !file.is_file() {
        return Vec::new();
    }
    JsonStorage::load(file).unwrap_or_default()
}

/// Do not offer this one any more.
pub fn hide(paths: &CommonPaths, folder: &str) -> Result<(), UiError> {
    let mut hidden = hidden(paths);
    hidden.push(folder.into());
    JsonStorage::store(paths.app_data_dir.join(HIDDEN), &hidden)
        .map_err(|error| UiError(error.to_string()))
}

/// The wallpapers of the list in `application` that `library` does not have. Who had the bundle
/// `installed` has had those up to it, and may have deleted them.
pub fn list(
    application: &Path,
    library: &Path,
    paths: &CommonPaths,
    installed: i32,
) -> Result<Vec<LibraryEntry>, UiError> {
    #[derive(serde::Deserialize)]
    struct List {
        wallpapers: Vec<Listed>,
    }
    let bundle = application.join("bundle/wallpapers");
    let file = bundle.join("download.json");
    if application.as_os_str().is_empty() || !file.is_file() {
        return Ok(Vec::new());
    }
    let list: List = JsonStorage::load(&file)
        .map_err(|error| UiError(format!("{}: {error}", file.display())))?;
    let hidden = hidden(paths);
    let wallpapers = library.join(constants::WALLPAPER_INSTALL_DIR);
    Ok(list
        .wallpapers
        .into_iter()
        .filter(|listed| {
            listed.version > installed
                && !hidden.contains(&listed.folder)
                && !wallpapers.join(&listed.folder).exists()
        })
        .map(|listed| LibraryEntry {
            id: format!("{PREFIX}{}", listed.folder),
            thumbnail: Some(
                bundle
                    .join(format!("{}.jpg", listed.folder))
                    .to_string_lossy()
                    .into_owned(),
            ),
            title: listed.title,
            author: listed.author,
            description: listed.description,
            website: listed.website,
            kind: listed.kind,
            offer: Some(listed.offer),
            ..Default::default()
        })
        .collect())
}

/// The program's usual connection settings.
pub fn client() -> ClientBuilder {
    Client::builder()
        .user_agent(concat!("Lively/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(20))
        .https_only(true)
}

/// What a download reports. The last one is not `Progress`.
#[derive(Debug)]
pub enum Event {
    /// Bytes received so far.
    Progress(u64),
    /// The new folder in the library.
    Installed(PathBuf),
    Cancelled,
    Failed(UiError),
}

type Report = Box<dyn Fn(Event) + Send + Sync>;

enum Job {
    Prepare(Offer),
    Fetch {
        offer: Offer,
        folder: String,
        library: PathBuf,
        cancel: CancellationToken,
        report: Report,
    },
}

/// Fetches offered wallpapers on a thread of its own, which ends with this value.
pub struct Downloads(mpsc::UnboundedSender<Job>);

impl Downloads {
    pub fn start(client: ClientBuilder) -> Result<Self, UiError> {
        let (sender, mut jobs) = mpsc::unbounded_channel();
        std::thread::Builder::new()
            .name("wallpaper downloads".into())
            .spawn(move || {
                let runtime = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime,
                    Err(error) => return tracing::error!("cannot download: {error}"),
                };
                runtime.block_on(async {
                    let fetcher = client.build().map(|http| {
                        Arc::new(Fetcher {
                            http,
                            addresses: Mutex::default(),
                        })
                    });
                    while let Some(job) = jobs.recv().await {
                        match &fetcher {
                            Ok(fetcher) => {
                                tokio::spawn(run(fetcher.clone(), job));
                            }
                            Err(error) => {
                                if let Job::Fetch { report, .. } = job {
                                    report(Event::Failed(network(error)));
                                }
                            }
                        }
                    }
                });
            })
            .map_err(|error| UiError(error.to_string()))?;
        Ok(Self(sender))
    }

    /// The wallpaper will probably be asked for: look up its address and connect. Only a few
    /// bytes are transferred.
    pub fn prepare(&self, offer: &Offer) {
        let _ = self.0.send(Job::Prepare(offer.clone()));
    }

    /// Put the wallpaper into the library folder `library`.
    pub fn fetch(
        &self,
        offer: Offer,
        folder: &str,
        library: &Path,
        cancel: CancellationToken,
        report: impl Fn(Event) + Send + Sync + 'static,
    ) {
        let _ = self.0.send(Job::Fetch {
            offer,
            folder: folder.into(),
            library: library.into(),
            cancel,
            report: Box::new(report),
        });
    }
}

async fn run(fetcher: Arc<Fetcher>, job: Job) {
    match job {
        Job::Prepare(offer) => fetcher.prepare(&offer).await,
        Job::Fetch {
            offer,
            folder,
            library,
            cancel,
            report,
        } => {
            let parts = tokio::select! {
                biased;
                () = cancel.cancelled() => return report(Event::Cancelled),
                parts = fetcher.download(&offer, &report) => parts,
            };
            report(
                match parts.and_then(|parts| place(&offer, &folder, &library, &parts)) {
                    Ok(folder) => Event::Installed(folder),
                    Err(error) => {
                        tracing::warn!("cannot download {}: {}", offer.url, error.0);
                        Event::Failed(error)
                    }
                },
            );
        }
    }
}

fn network(error: &reqwest::Error) -> UiError {
    // The cause says more than "error sending request".
    let mut cause: &dyn std::error::Error = error;
    while let Some(next) = cause.source() {
        cause = next;
    }
    UiError(cause.to_string())
}

struct Fetcher {
    http: Client,
    /// Where a link leads, and when that was asked.
    addresses: Mutex<HashMap<String, (String, Instant)>>,
}

impl Fetcher {
    fn known(&self, url: &str) -> Option<String> {
        self.addresses
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(url)
            .filter(|(_, at)| at.elapsed() < ADDRESS_KNOWN)
            .map(|(address, _)| address.clone())
    }

    async fn prepare(&self, offer: &Offer) {
        if self.known(&offer.url).is_some() {
            return;
        }
        // The download itself reports what is wrong. Reading the answer keeps the connection.
        if let Ok(response) = open(&self.http, &offer.url, 0..1).await
            && response.status() == StatusCode::PARTIAL_CONTENT
        {
            let address = response.url().to_string();
            if response.bytes().await.is_err() {
                return;
            }
            self.addresses
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(offer.url.clone(), (address.clone(), Instant::now()));
            let mut connections = JoinSet::new();
            // One of them takes the connection that is open now.
            for _ in parts(offer.size) {
                let (http, address) = (self.http.clone(), address.clone());
                connections.spawn(async move {
                    if let Ok(response) = open(&http, &address, 0..1).await {
                        let _ = response.bytes().await;
                    }
                });
            }
            connections.join_all().await;
        }
    }

    /// The parts of the file, in order.
    async fn download(&self, offer: &Offer, report: &Report) -> Result<Vec<Vec<u8>>, UiError> {
        let mut ranges = parts(offer.size);
        let known = self.known(&offer.url);
        let (address, mut first) = match known {
            Some(address) => (address, None),
            None => {
                let response = open(&self.http, &offer.url, ranges[0].clone()).await?;
                (response.url().to_string(), Some(response))
            }
        };
        // A server may answer with the whole file.
        if first
            .as_ref()
            .is_some_and(|response| response.status() == StatusCode::OK)
        {
            ranges = std::iter::once(0..offer.size).collect();
        }
        let received = Arc::new(AtomicU64::new(0));
        let mut done = vec![Vec::new(); ranges.len()];
        // Dropping the set ends what still runs.
        let mut running = JoinSet::new();
        for (index, range) in ranges.into_iter().enumerate() {
            let part = part(
                self.http.clone(),
                address.clone(),
                range,
                first.take(),
                received.clone(),
            );
            running.spawn(async move { (index, part.await) });
        }
        let mut progress = tokio::time::interval(PROGRESS);
        loop {
            tokio::select! {
                finished = running.join_next() => match finished {
                    Some(Ok((index, Ok(bytes)))) => done[index] = bytes,
                    Some(Ok((_, Err(error)))) => {
                        // It may have been the remembered address.
                        self.addresses
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .remove(&offer.url);
                        return Err(error);
                    }
                    Some(Err(error)) => return Err(UiError(error.to_string())),
                    None => return Ok(done),
                },
                _ = progress.tick() => report(Event::Progress(received.load(Ordering::Relaxed))),
            }
        }
    }
}

/// How a file of `size` bytes is divided among the connections.
fn parts(size: u64) -> Vec<Range<u64>> {
    let count = (size / SMALLEST_PART).clamp(1, CONNECTIONS);
    (0..count)
        .map(|index| size * index / count..size * (index + 1) / count)
        .collect()
}

async fn open(http: &Client, address: &str, range: Range<u64>) -> Result<Response, UiError> {
    http.get(address)
        .header(RANGE, format!("bytes={}-{}", range.start, range.end - 1))
        .send()
        .await
        .and_then(Response::error_for_status)
        .map_err(|error| network(&error))
}

/// One part. After a broken connection it goes on where it stopped.
async fn part(
    http: Client,
    address: String,
    range: Range<u64>,
    mut opened: Option<Response>,
    received: Arc<AtomicU64>,
) -> Result<Vec<u8>, UiError> {
    let length = (range.end - range.start) as usize;
    let mut bytes = Vec::with_capacity(length);
    let mut attempt = 1;
    loop {
        let result = async {
            let mut response = match opened.take() {
                Some(response) => response,
                None => {
                    let left = range.start + bytes.len() as u64..range.end;
                    let response = open(&http, &address, left).await?;
                    if response.status() != StatusCode::PARTIAL_CONTENT {
                        return Err(UiError("the server sent something else".into()));
                    }
                    response
                }
            };
            while let Some(chunk) = response.chunk().await.map_err(|error| network(&error))? {
                if bytes.len() + chunk.len() > length {
                    return Err(UiError("the server sent too much".into()));
                }
                bytes.extend_from_slice(&chunk);
                received.fetch_add(chunk.len() as u64, Ordering::Relaxed);
            }
            if bytes.len() < length {
                return Err(UiError("the download ended too early".into()));
            }
            Ok(())
        }
        .await;
        match result {
            Ok(()) => return Ok(bytes),
            Err(error) if attempt == ATTEMPTS || bytes.len() >= length => return Err(error),
            Err(_) => {
                tokio::time::sleep(Duration::from_millis(500)).await;
                attempt += 1;
            }
        }
    }
}

/// Check the file against the list, unpack it beside the library and move it in.
fn place(
    offer: &Offer,
    folder: &str,
    library: &Path,
    parts: &[Vec<u8>],
) -> Result<PathBuf, UiError> {
    let wallpapers = library.join(constants::WALLPAPER_INSTALL_DIR);
    let target = wallpapers.join(folder);
    let staging = library.join(STAGING);
    let own = staging.join(folder);
    let result = (|| -> lively_common::Result<()> {
        std::fs::create_dir_all(&staging)?;
        file_util::reject_link(&staging)?;
        // What an ended program may have left.
        if own.exists() {
            std::fs::remove_dir_all(&own)?;
        }
        std::fs::create_dir(&own)?;
        let zip = own.join("wallpaper.zip");
        std::fs::write(&zip, parts.concat())?;
        if !file_util::checksum_sha256(&zip)?.eq_ignore_ascii_case(&offer.sha256) {
            return Err(lively_common::Error::Http(
                "the download is not the expected file".into(),
            ));
        }
        let unpacked = own.join("unpacked");
        archive::extract(&zip, &unpacked, false)?;
        std::fs::create_dir_all(&wallpapers)?;
        // One that is already there may have been changed by the user.
        if !target.exists() {
            move_folder(&unpacked.join(folder), &target)?;
        }
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&own);
    // Only when no other download uses it.
    let _ = std::fs::remove_dir(&staging);
    result
        .map(|()| target)
        .map_err(|error| UiError(error.to_string()))
}

/// A virus scanner can hold new files for a moment.
fn move_folder(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut attempt = 0;
    loop {
        match std::fs::rename(from, to) {
            Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied && attempt < 10 => {
                attempt += 1;
                std::thread::sleep(Duration::from_millis(50 * attempt));
            }
            result => return result,
        }
    }
}
