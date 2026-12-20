//! Blocking downloads and GitHub updates. The host decides when to check again.
use crate::{Error, Result};
use lively_models::AppUpdateStatus;
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant, SystemTime},
};
/// Shared, small blocking HTTP client; this crate creates no runtime or timer.
#[derive(Clone)]
pub struct HttpDownloadService {
    agent: ureq::Agent,
    timeouts: HttpTimeouts,
}
/// Network timeouts shared by JSON and download requests.
#[derive(Debug, Clone, Copy)]
pub struct HttpTimeouts {
    pub connect: Duration,
    pub read: Duration,
    /// Total deadline for JSON requests only. File downloads have no total deadline.
    pub total: Duration,
}
impl Default for HttpTimeouts {
    fn default() -> Self {
        Self {
            connect: Duration::from_secs(15),
            read: Duration::from_secs(30),
            total: Duration::from_secs(120),
        }
    }
}
// This is the only Agent construction point in this crate. NativeTls on Windows
// uses Schannel; PlatformVerifier retains the Windows certificate/root policy.
fn http_agent(timeouts: HttpTimeouts) -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    ureq::Agent::config_builder()
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .disable_verification(false)
                .build(),
        )
        .max_redirects(0)
        .timeout_connect(Some(timeouts.connect))
        .timeout_per_read(Some(timeouts.read))
        .timeout_recv_response(Some(timeouts.read))
        .timeout_global(None)
        .build()
        .into()
}
impl Default for HttpDownloadService {
    fn default() -> Self {
        Self::with_timeouts(HttpTimeouts::default())
    }
}
/// Validate a redirect before any follow-up request. TLS downgrades and URL credentials are refused.
pub fn redirect_target(current: &url::Url, location: &str) -> Result<url::Url> {
    let next = current
        .join(location)
        .map_err(|e| Error::Http(e.to_string()))?;
    if !matches!(next.scheme(), "http" | "https")
        || (current.scheme() == "https" && next.scheme() != "https")
        || !next.username().is_empty()
        || next.password().is_some()
    {
        return Err(Error::Http("unsafe redirect target".into()));
    }
    Ok(next)
}
impl HttpDownloadService {
    /// Configure bounded connect/read/total waits while retaining the mandatory TLS policy.
    pub fn with_timeouts(timeouts: HttpTimeouts) -> Self {
        Self {
            agent: http_agent(timeouts),
            timeouts,
        }
    }
    fn get_response(
        &self,
        address: &str,
        json_deadline: bool,
    ) -> Result<ureq::http::Response<ureq::Body>> {
        let deadline = json_deadline.then(|| Instant::now() + self.timeouts.total);
        let mut current = url::Url::parse(address).map_err(|e| Error::Http(e.to_string()))?;
        if !matches!(current.scheme(), "http" | "https")
            || !current.username().is_empty()
            || current.password().is_some()
        {
            return Err(Error::Http(
                "expected an HTTP(S) URL without credentials".into(),
            ));
        }
        for redirects in 0..=10 {
            let response = self
                .agent
                .get(current.as_str())
                .header("User-Agent", "Lively-Wallpaper")
                .header("Accept", "application/vnd.github+json")
                .config()
                .timeout_global(deadline.map(|d| d.saturating_duration_since(Instant::now())))
                .build()
                .call()
                .map_err(|e| Error::Http(e.to_string()))?;
            if !response.status().is_redirection() {
                return Ok(response);
            }
            if redirects == 10 {
                return Err(Error::Http("redirect limit exceeded".into()));
            }
            let location = response
                .headers()
                .get("Location")
                .and_then(|h| h.to_str().ok())
                .ok_or_else(|| Error::Http("redirect has no valid Location".into()))?;
            current = redirect_target(&current, location)?;
        }
        unreachable!("bounded redirect loop returns on its final iteration")
    }
    /// Download into a same-directory temporary file; cancellation preserves any old destination.
    /// Progress is bytes (total is None when the server does not provide it).
    pub fn download_file(
        &self,
        url: &str,
        path: &Path,
        cancel: &AtomicBool,
        mut progress: impl FnMut(u64, Option<u64>),
    ) -> Result<()> {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let mut response = self.get_response(url, false)?;
        let length = response
            .headers()
            .get("Content-Length")
            .and_then(|h| h.to_str().ok())
            .and_then(|n| n.parse::<u64>().ok());
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        std::fs::create_dir_all(parent)?;
        let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
        let mut input = response.body_mut().as_reader();
        let mut buffer = [0u8; 16 * 1024];
        let mut total = 0u64;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            let n = input.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            temporary.write_all(&buffer[..n])?;
            total += n as u64;
            progress(total, length);
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        if length.is_some_and(|n| n != total) {
            return Err(Error::Http("response length mismatch".into()));
        }
        temporary.as_file().sync_all()?;
        temporary.persist(path).map_err(|e| e.error)?;
        Ok(())
    }
    /// Fetch a JSON response with a 16 MiB limit and BOM tolerance.
    pub fn get_json<T: serde::de::DeserializeOwned>(&self, url: &str) -> Result<T> {
        let mut response = self.get_response(url, true)?;
        let mut bytes = Vec::new();
        response
            .body_mut()
            .as_reader()
            .take(16 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() > 16 * 1024 * 1024 {
            return Err(Error::Http("JSON response exceeds 16 MiB".into()));
        }
        Ok(lively_models::from_slice(&bytes)?)
    }
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
/// A GitHub release asset, retaining unknown API properties.
pub struct ReleaseAsset {
    pub name: String,
    pub browser_download_url: String,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
/// A GitHub release response, retaining unknown API properties.
pub struct Release {
    pub tag_name: String,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub assets: Vec<ReleaseAsset>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}
/// A .NET assembly version; omitted build/revision components compare as -1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub [i32; 4]);
impl Version {
    /// Parse the numeric components of an upstream assembly-version tag.
    pub fn parse(tag: &str) -> Result<Self> {
        let stripped: String = tag
            .chars()
            .filter(|c| !c.is_ascii_alphabetic() && *c != ' ')
            .collect();
        let mut v = [-1; 4];
        let parts: Vec<_> = stripped.split('.').collect();
        if !(2..=4).contains(&parts.len()) {
            return Err(Error::InvalidInput(format!(
                "invalid assembly version {tag}"
            )));
        }
        for (i, p) in parts.iter().enumerate() {
            if p.starts_with('-') {
                return Err(Error::InvalidInput(format!("invalid version {tag}")));
            }
            v[i] = p
                .parse()
                .map_err(|_| Error::InvalidInput(format!("invalid version {tag}")))?;
        }
        Ok(Self(v))
    }
}
/// Find the first release asset containing the case-insensitive name fragment.
pub fn asset_url<'a>(release: &'a Release, contains: &str) -> Option<&'a ReleaseAsset> {
    let needle = contains.to_ascii_lowercase();
    release
        .assets
        .iter()
        .find(|a| a.name.to_ascii_lowercase().contains(&needle))
}
/// Find the architecture installer, retaining the historical x64-to-x86 fallback
/// and matching the compiled Inno Setup output (`lively_installer.exe`, INST-12).
pub fn installer_asset<'a>(release: &'a Release, arch: &str) -> Option<&'a ReleaseAsset> {
    asset_url(release, &format!("lively_setup_{arch}_full"))
        .or_else(|| {
            (arch == "x64")
                .then(|| asset_url(release, "lively_setup_x86_full"))
                .flatten()
        })
        .or_else(|| {
            (arch == "x64")
                .then(|| {
                    release
                        .assets
                        .iter()
                        .find(|asset| asset.name.eq_ignore_ascii_case("lively_installer.exe"))
                })
                .flatten()
        })
}
/// Fetch upstream's newest published release, matching its GetAll()[0] behavior.
pub fn latest_release(
    client: &HttpDownloadService,
    owner: &str,
    repository: &str,
) -> Result<Release> {
    if [owner, repository].iter().any(|s| {
        s.is_empty()
            || !s
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_ .".contains(&b))
            || s.contains(' ')
    }) {
        return Err(Error::InvalidInput("invalid GitHub repository".into()));
    }
    let releases: Vec<Release> = client.get_json(&format!(
        "https://api.github.com/repos/{owner}/{repository}/releases"
    ))?;
    releases
        .into_iter()
        .next()
        .ok_or_else(|| Error::Http("no releases".into()))
}
/// State for an externally scheduled update checker. Checks are explicit and synchronous.
pub struct GithubUpdaterService {
    pub status: AppUpdateStatus,
    pub last_check_time: Option<SystemTime>,
    pub last_check_version: Version,
    pub last_check_changelog: Option<String>,
    pub last_check_uri: Option<String>,
    pub last_check_file_name: Option<String>,
    client: HttpDownloadService,
    current: Version,
    architecture: String,
    pub enabled: bool,
}
impl GithubUpdaterService {
    /// Construct the service from explicitly supplied dependencies.
    pub fn new(
        client: HttpDownloadService,
        current: Version,
        architecture: impl Into<String>,
    ) -> Self {
        Self {
            status: AppUpdateStatus::notchecked,
            last_check_time: None,
            last_check_version: Version([0; 4]),
            last_check_changelog: None,
            last_check_uri: None,
            last_check_file_name: None,
            client,
            current,
            architecture: architecture.into(),
            enabled: false,
        }
    }
    /// Enable externally scheduled update checks.
    pub fn start(&mut self) {
        self.enabled = true
    }
    /// Disable externally scheduled update checks.
    pub fn stop(&mut self) {
        self.enabled = false
    }
    /// Retry after 30 minutes on errors, otherwise 12 hours. No background polling thread.
    pub fn check_due(&self, now: SystemTime) -> bool {
        self.enabled
            && self.last_check_time.is_none_or(|t| {
                now.duration_since(t).unwrap_or_default()
                    >= if self.status == AppUpdateStatus::error {
                        Duration::from_secs(30 * 60)
                    } else {
                        Duration::from_secs(12 * 60 * 60)
                    }
            })
    }
    /// Check upstream releases; packaged applications and debug builds skip self-updates.
    pub fn check_update(&mut self, beta: bool) -> Result<AppUpdateStatus> {
        if cfg!(debug_assertions) {
            return Ok(AppUpdateStatus::notchecked);
        }
        #[cfg(windows)]
        if crate::platform::system::package_full_name()?.is_some() {
            return Ok(AppUpdateStatus::notchecked);
        }
        let result = latest_release(
            &self.client,
            "rocksdanister",
            if beta { "lively-beta" } else { "lively" },
        )
        .and_then(|r| self.accept_release(r));
        self.last_check_time = Some(SystemTime::now());
        if result.is_err() {
            self.status = AppUpdateStatus::error
        }
        result
    }
    /// Pure release processing, exposed for offline tests and cached responses.
    pub fn accept_release(&mut self, release: Release) -> Result<AppUpdateStatus> {
        let version = Version::parse(&release.tag_name)?;
        let asset = installer_asset(&release, &self.architecture)
            .ok_or_else(|| Error::Http("installer asset missing".into()))?;
        self.last_check_file_name = Some(asset.name.clone());
        self.last_check_uri = Some(asset.browser_download_url.clone());
        self.last_check_version = version;
        self.last_check_changelog = release.body;
        self.status = match version.cmp(&self.current) {
            std::cmp::Ordering::Greater => AppUpdateStatus::available,
            std::cmp::Ordering::Less => AppUpdateStatus::invalid,
            std::cmp::Ordering::Equal => AppUpdateStatus::uptodate,
        };
        Ok(self.status)
    }
}

#[cfg(test)]
mod http_configuration_tests {
    use super::*;
    #[test]
    fn native_tls_and_platform_roots_are_mandatory() {
        let agent = http_agent(HttpTimeouts::default());
        let config = agent.config();
        assert_eq!(
            config.tls_config().provider(),
            ureq::tls::TlsProvider::NativeTls
        );
        assert!(matches!(
            config.tls_config().root_certs(),
            ureq::tls::RootCerts::PlatformVerifier
        ));
        assert!(!config.tls_config().disable_verification());
        assert_eq!(config.max_redirects(), 0);
        assert_eq!(config.timeouts().global, None);
        assert_eq!(config.timeouts().connect, Some(Duration::from_secs(15)));
        assert_eq!(config.timeout_per_read(), Some(Duration::from_secs(30)));
    }
}
