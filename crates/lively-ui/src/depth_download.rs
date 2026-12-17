//! Stream the release and its asset on the depth download worker.
use lively_ml::{MlError, ModelStore};
use reqwest::{Client, Response};
use std::io::{self, Cursor, Read};
use std::path::Path;
use std::time::Duration;
use tokio::runtime::Runtime;
use tokio_util::sync::CancellationToken;

pub fn client() -> reqwest::ClientBuilder {
    Client::builder()
        .user_agent(concat!("Lively/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(20))
        .https_only(true)
}

pub fn download(
    store: &ModelStore,
    temp_dir: &Path,
    releases: &str,
    http: Client,
    cancel: &CancellationToken,
    progress: impl FnMut(u64, Option<u64>),
) -> Result<(), MlError> {
    std::fs::create_dir_all(temp_dir)?;
    let staging = tempfile::tempdir_in(temp_dir)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    store.download_if_missing(
        releases,
        &staging.path().join("midas.zip"),
        |url| {
            let response = runtime.block_on(async {
                tokio::select! {
                    biased;
                    () = cancel.cancelled() => Err(cancelled()),
                    response = http.get(url).send() =>
                        response.and_then(Response::error_for_status).map_err(io::Error::other),
                }
            })?;
            let size = response.content_length();
            Ok((
                Body {
                    response,
                    runtime: &runtime,
                    cancel,
                    pending: Cursor::new(Vec::new()),
                },
                size,
            ))
        },
        progress,
    )
}

struct Body<'a> {
    response: Response,
    runtime: &'a Runtime,
    cancel: &'a CancellationToken,
    pending: Cursor<Vec<u8>>,
}

fn cancelled() -> io::Error {
    // read_to_end retries Interrupted, so use a different error kind.
    io::Error::other("Download cancelled")
}

impl Read for Body<'_> {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if self.cancel.is_cancelled() {
            return Err(cancelled());
        }
        let count = self.pending.read(output)?;
        if count != 0 || output.is_empty() {
            return Ok(count);
        }
        let chunk = self.runtime.block_on(async {
            tokio::select! {
                biased;
                () = self.cancel.cancelled() => Err(cancelled()),
                received = self.response.chunk() => received.map_err(io::Error::other),
            }
        })?;
        let Some(chunk) = chunk else {
            return Ok(0);
        };
        self.pending = Cursor::new(chunk.to_vec());
        self.pending.read(output)
    }
}
