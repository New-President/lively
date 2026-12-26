//! Explicit, request-driven fork updates. No configured repository means no network access.
use lively_common::network::{HttpDownloadService, Release, ReleaseAsset};
use lively_shell::startup::MessageBox;
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Stable,
    Beta,
}
#[derive(Clone, Default)]
pub struct Repositories {
    pub stable: Option<String>,
    pub beta: Option<String>,
}
#[cfg(any(test, feature = "test-loopback-updater"))]
fn loopback_releases_url() -> Option<String> {
    let url = std::env::var("LIVELY_UPDATE_LOOPBACK_URL").ok()?;
    let trimmed = url.trim();
    (trimmed.starts_with("http://127.0.0.1:") || trimmed.starts_with("http://localhost:"))
        .then(|| trimmed.to_owned())
}

#[cfg(not(any(test, feature = "test-loopback-updater")))]
fn loopback_releases_url() -> Option<String> {
    None
}

impl Repositories {
    pub fn built_in() -> Self {
        let loopback = loopback_releases_url().is_some();
        Self {
            stable: option_env!("LIVELY_UPDATE_REPO")
                .map(str::to_owned)
                .or_else(|| loopback.then(|| "local/loopback".to_owned())),
            beta: option_env!("LIVELY_UPDATE_REPO_BETA")
                .map(str::to_owned)
                .or_else(|| loopback.then(|| "local/loopback-beta".to_owned())),
        }
    }
    pub fn get(&self, channel: Channel) -> anyhow::Result<&str> {
        let repo = match channel {
            Channel::Stable => &self.stable,
            Channel::Beta => &self.beta,
        }
        .as_deref()
        .ok_or_else(|| anyhow::anyhow!("this fork has no update repository configured"))?;
        let parts: Vec<_> = repo.split('/').collect();
        anyhow::ensure!(
            parts.len() == 2
                && parts.iter().all(|p| !p.is_empty()
                    && p.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))),
            "invalid update repository"
        );
        anyhow::ensure!(
            !repo.eq_ignore_ascii_case("rocksdanister/lively"),
            "refusing the upstream installer for this fork"
        );
        Ok(repo)
    }
}
pub trait Transport {
    fn releases(&self, repository: &str) -> anyhow::Result<Vec<Release>>;
    fn download(&self, url: &str, destination: &Path) -> anyhow::Result<()>;
}
impl Transport for HttpDownloadService {
    fn releases(&self, repository: &str) -> anyhow::Result<Vec<Release>> {
        let url = loopback_releases_url()
            .unwrap_or_else(|| format!("https://api.github.com/repos/{repository}/releases"));
        Ok(self.get_json(&url)?)
    }
    fn download(&self, url: &str, destination: &Path) -> anyhow::Result<()> {
        Ok(self.download_file(url, destination, &AtomicBool::new(false), |_, _| {})?)
    }
}
pub trait Installer {
    fn launch(&self, path: &Path) -> anyhow::Result<()>;
}
pub struct SystemInstaller;
impl Installer for SystemInstaller {
    fn launch(&self, path: &Path) -> anyhow::Result<()> {
        std::process::Command::new(path)
            .args(["/SILENT", "/CLOSEAPPLICATIONS", "/RESTARTAPPLICATIONS"])
            .spawn()?;
        Ok(())
    }
}
/// Runs periodic update checks off the core's main thread so a slow network cannot stall
/// message-loop or IPC handling.
#[derive(Default)]
pub struct BackgroundCheck {
    receiver: Option<std::sync::mpsc::Receiver<Updater>>,
}

impl BackgroundCheck {
    /// Start a background update check if one is not already in flight.
    pub fn start(
        &mut self,
        mut updater: Updater,
        current: String,
        transport: impl Transport + Send + 'static,
        wake: impl FnOnce() + Send + 'static,
    ) {
        if self.receiver.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.receiver = Some(rx);
        std::thread::spawn(move || {
            if let Err(error) = updater.check(&transport, &current) {
                tracing::warn!(%error, "update check failed");
            }
            let _ = tx.send(updater);
            wake();
        });
    }

    /// Apply a completed background check if ready. Returns `true` when `target` was updated.
    pub fn poll(&mut self, target: &mut Updater) -> bool {
        let Some(rx) = self.receiver.as_ref() else {
            return false;
        };
        match rx.try_recv() {
            Ok(checked) => {
                self.receiver = None;
                if checked.channel == target.channel {
                    *target = checked;
                    true
                } else {
                    false
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => false,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.receiver = None;
                false
            }
        }
    }
}

/// `GithubUtil.GetVersion`: the tag without letters, as a four part number.
pub fn tag_version(tag: &str) -> Option<[u32; 4]> {
    let digits: String = tag
        .chars()
        .filter(|c| !c.is_ascii_alphabetic() && *c != ' ')
        .collect();
    crate::initializer::version(&digits)
}
/// Download, verify and run the checked installer. True when the core should quit so the
/// installer can replace it; a failure is shown to the user.
pub fn run_installer(
    updater: &Updater,
    transport: &impl Transport,
    installer: &impl Installer,
    directory: &Path,
    message: &str,
    system: &mut impl MessageBox,
) -> bool {
    match updater.install(transport, installer, directory) {
        Ok(_) => true,
        Err(error) => {
            tracing::error!(%error, "update failed");
            system.error(
                "Rustly Wallpaper",
                &format!("{message}\n\nException:\n{error:#}"),
            );
            false
        }
    }
}
#[derive(Clone, Debug)]
pub struct Candidate {
    pub release: Release,
    pub asset: ReleaseAsset,
    pub checksum: String,
}
#[derive(Clone)]
pub struct Updater {
    /// Off in packaged and debug builds, which never look for updates.
    pub enabled: bool,
    pub repositories: Repositories,
    pub channel: Channel,
    pub candidate: Option<Candidate>,
    pub status: i32,
}
impl Updater {
    pub fn new(repositories: Repositories) -> Self {
        Self {
            enabled: true,
            repositories,
            channel: Channel::Stable,
            candidate: None,
            status: 3,
        }
    }
    pub fn switch(&mut self, channel: Channel) {
        self.channel = channel;
        self.candidate = None;
        self.status = 3;
    }
    pub fn latest(
        &self,
        transport: &impl Transport,
        channel: Channel,
    ) -> anyhow::Result<Candidate> {
        let repo = self.repositories.get(channel)?;
        let release = transport
            .releases(repo)?
            .into_iter()
            .find(|r| {
                !r.extra
                    .get("draft")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false)
                    // Not every release is an app: the wallpaper packs have one too.
                    && r.tag_name.trim_start_matches('v').starts_with(|c: char| c.is_ascii_digit())
                    && (channel == Channel::Beta
                        || !r
                            .extra
                            .get("prerelease")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false))
            })
            .ok_or_else(|| anyhow::anyhow!("no published release"))?;
        // The fork accepts its compiled installer name and the legacy architecture names.
        let arch = if cfg!(target_arch = "aarch64") {
            "arm64"
        } else if cfg!(target_arch = "x86") {
            "x86"
        } else {
            "x64"
        };
        let asset = lively_common::network::installer_asset(&release, arch)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("release has no installer for {arch}"))?;
        anyhow::ensure!(
            Path::new(&asset.name).file_name().and_then(|n| n.to_str())
                == Some(asset.name.as_str())
                && !asset.name.contains(['/', '\\', ':']),
            "unsafe installer name"
        );
        let checksum = asset
            .extra
            .get("digest")
            .and_then(|v| v.as_str())
            .and_then(|s| s.strip_prefix("sha256:"))
            .ok_or_else(|| anyhow::anyhow!("release installer has no published SHA-256 digest"))?
            .to_owned();
        anyhow::ensure!(
            checksum.len() == 64 && checksum.bytes().all(|b| b.is_ascii_hexdigit()),
            "invalid SHA-256 digest"
        );
        Ok(Candidate {
            release,
            asset,
            checksum,
        })
    }
    pub fn check(&mut self, transport: &impl Transport, current: &str) -> anyhow::Result<()> {
        self.candidate = None;
        if !self.enabled || self.repositories.get(self.channel).is_err() {
            self.status = 3;
            return Ok(());
        }
        match self.latest(transport, self.channel) {
            Ok(candidate) => {
                let (Some(latest), Some(current)) = (
                    tag_version(&candidate.release.tag_name),
                    tag_version(current),
                ) else {
                    self.status = 4;
                    anyhow::bail!("unreadable release version {}", candidate.release.tag_name);
                };
                self.status = match latest.cmp(&current) {
                    std::cmp::Ordering::Greater => 1,
                    std::cmp::Ordering::Equal => 0,
                    std::cmp::Ordering::Less => 2,
                };
                if self.status == 1 {
                    self.candidate = Some(candidate);
                }
                Ok(())
            }
            Err(error) => {
                self.status = 4;
                Err(error)
            }
        }
    }
    /// Prepare a channel switch (`UPD-08`): refuse packaged builds, ignore a switch to the
    /// active channel (`Ok(None)`), or resolve the other channel's latest release without
    /// mutating `self` until the caller commits.
    pub fn prepare_channel_switch(
        &self,
        target: Channel,
        packaged: bool,
        transport: &impl Transport,
    ) -> anyhow::Result<Option<Updater>> {
        anyhow::ensure!(!packaged, "msix not supported.");
        if target == self.channel {
            return Ok(None);
        }
        let mut other = self.clone();
        other.switch(target);
        let candidate = other.latest(transport, target)?;
        other.candidate = Some(candidate);
        Ok(Some(other))
    }

    pub fn download_and_verify(
        &self,
        transport: &impl Transport,
        directory: &Path,
    ) -> anyhow::Result<PathBuf> {
        self.repositories.get(self.channel)?;
        let candidate = self
            .candidate
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("no checked update is available"))?;
        std::fs::create_dir_all(directory)?;
        let path = directory.join(&candidate.asset.name);
        transport.download(&candidate.asset.browser_download_url, &path)?;
        let mut file = std::fs::File::open(&path)?;
        let mut hash = Sha256::new();
        std::io::copy(&mut file, &mut hash)?;
        let actual = format!("{:x}", hash.finalize());
        if !actual.eq_ignore_ascii_case(&candidate.checksum) {
            let _ = std::fs::remove_file(&path);
            anyhow::bail!("installer SHA-256 does not match the published release");
        }
        Ok(path)
    }

    pub fn install(
        &self,
        transport: &impl Transport,
        installer: &impl Installer,
        directory: &Path,
    ) -> anyhow::Result<PathBuf> {
        let path = self.download_and_verify(transport, directory)?;
        installer.launch(&path)?;
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    struct Fake {
        requests: Cell<usize>,
        bytes: Vec<u8>,
    }
    impl Transport for Fake {
        fn releases(&self, _: &str) -> anyhow::Result<Vec<Release>> {
            self.requests.set(self.requests.get() + 1);
            Ok(vec![serde_json::from_value(
                serde_json::json!({"tag_name":"v9.0.0","assets":[{"name":"lively_setup_x64_full.exe","browser_download_url":"http://localhost/installer","digest":format!("sha256:{:x}",Sha256::digest(b"installer"))}]}),
            )?])
        }
        fn download(&self, _: &str, path: &Path) -> anyhow::Result<()> {
            std::fs::write(path, &self.bytes)?;
            Ok(())
        }
    }
    struct Launch(Cell<usize>);
    impl Installer for Launch {
        fn launch(&self, _: &Path) -> anyhow::Result<()> {
            self.0.set(self.0.get() + 1);
            Ok(())
        }
    }
    #[test]
    // UPD-03: fork-owned repositories only; absent configuration performs no HTTP.
    fn unconfigured_never_requests_network() {
        let transport = Fake {
            requests: Cell::new(0),
            bytes: vec![],
        };
        let mut updater = Updater::new(Repositories::default());
        updater.check(&transport, "3.0.0").unwrap();
        assert_eq!(updater.status, 3);
        assert_eq!(transport.requests.get(), 0);
        assert!(updater.latest(&transport, Channel::Stable).is_err());
    }
    #[test]
    // UPD-05, UPD-06: select installer, verify checksum, launch only verified content.
    fn checksum_before_launch_and_channel_reset() {
        let mut transport = Fake {
            requests: Cell::new(0),
            bytes: b"corrupted".to_vec(),
        };
        let mut updater = Updater::new(Repositories {
            stable: Some("fork/lively".into()),
            beta: Some("fork/beta".into()),
        });
        updater.check(&transport, "3.0.0.0").unwrap();
        assert_eq!(updater.status, 1);
        let installer = Launch(Cell::new(0));
        let root = tempfile::tempdir().unwrap();
        assert!(
            updater
                .install(&transport, &installer, root.path())
                .is_err()
        );
        assert_eq!(installer.0.get(), 0);
        transport.bytes = b"installer".to_vec();
        assert!(
            updater
                .install(&transport, &installer, root.path())
                .unwrap()
                .is_file()
        );
        assert_eq!(installer.0.get(), 1);
        updater.switch(Channel::Beta);
        assert_eq!(updater.status, 3);
        assert!(updater.candidate.is_none());
    }
    #[test]
    fn never_install_upstream() {
        assert!(
            Repositories {
                stable: Some("rocksdanister/lively".into()),
                beta: None
            }
            .get(Channel::Stable)
            .is_err()
        );
    }

    #[test]
    // UPD-03, UPD-05, UPD-06: real loopback HTTP with a fake installer launcher.
    fn local_http_release_download_and_install() {
        use std::{
            io::{Read, Write},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let installer_bytes = b"verified local mock installer";
        let release=serde_json::json!([{"tag_name":"v9.0.0","assets":[{"name":"lively_setup_x64_full.exe","browser_download_url":format!("http://{address}/installer"),"digest":format!("sha256:{:x}",Sha256::digest(installer_bytes))}]}]).to_string();
        let server = std::thread::spawn(move || {
            for expected in ["/releases", "/installer"] {
                let (mut socket, _) = listener.accept().unwrap();
                socket
                    .set_read_timeout(Some(std::time::Duration::from_secs(10)))
                    .unwrap();
                let mut request = Vec::new();
                loop {
                    let mut byte = [0];
                    socket.read_exact(&mut byte).unwrap();
                    request.push(byte[0]);
                    if request.ends_with(b"\r\n\r\n") {
                        break;
                    }
                }
                assert!(String::from_utf8_lossy(&request).starts_with(&format!("GET {expected} ")));
                let body = if expected == "/releases" {
                    release.as_bytes()
                } else {
                    installer_bytes
                };
                write!(
                    socket,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )
                .unwrap();
                socket.write_all(body).unwrap();
            }
        });
        struct Local {
            client: HttpDownloadService,
            url: String,
        }
        impl Transport for Local {
            fn releases(&self, _: &str) -> anyhow::Result<Vec<Release>> {
                Ok(self.client.get_json(&self.url)?)
            }
            fn download(&self, url: &str, path: &Path) -> anyhow::Result<()> {
                Transport::download(&self.client, url, path)
            }
        }
        let client = Local {
            client: HttpDownloadService::default(),
            url: format!("http://{address}/releases"),
        };
        let mut updater = Updater::new(Repositories {
            stable: Some("fork/lively".into()),
            beta: None,
        });
        updater.check(&client, "3.0.0.0").unwrap();
        let root = tempfile::tempdir().unwrap();
        let launch = Launch(Cell::new(0));
        let path = updater.install(&client, &launch, root.path()).unwrap();
        assert_eq!(std::fs::read(path).unwrap(), installer_bytes);
        assert_eq!(launch.0.get(), 1);
        server.join().unwrap();
    }

    struct Shown(Vec<String>);
    impl MessageBox for Shown {
        fn error(&mut self, _: &str, message: &str) {
            self.0.push(message.into());
        }
    }
    fn checked(tag: &str, current: &str) -> Updater {
        struct Tag(String);
        impl Transport for Tag {
            fn releases(&self, _: &str) -> anyhow::Result<Vec<Release>> {
                Ok(vec![serde_json::from_value(serde_json::json!({
                    "tag_name": self.0,
                    "assets": [{"name":"lively_setup_x86_full.exe","browser_download_url":"u",
                        "digest": format!("sha256:{:x}", Sha256::digest(b"installer"))}]
                }))?])
            }
            fn download(&self, _: &str, _: &Path) -> anyhow::Result<()> {
                unreachable!()
            }
        }
        let mut updater = Updater::new(Repositories {
            stable: Some("someone/lively".into()),
            beta: None,
        });
        let _ = updater.check(&Tag(tag.into()), current);
        updater
    }
    #[test]
    // UPD-04, UPD-05: letters are ignored in tags; x64 takes the x86 named installer.
    fn tag_comparison_and_asset_fallback() {
        assert_eq!(checked("v2.3.0.0", "2.2.1").status, 1);
        assert_eq!(checked("v2.2.1.0", "2.2.1").status, 0);
        assert_eq!(checked("2.0", "2.2.1").status, 2);
        assert_eq!(checked("nightly", "2.2.1").status, 4);
        if cfg!(target_arch = "x86_64") {
            let candidate = checked("v9.0.0.0", "3.0.0").candidate.unwrap();
            assert_eq!(candidate.asset.name, "lively_setup_x86_full.exe");
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    // INST-12: compiled Inno Setup output `lively_installer.exe` matches the core updater.
    fn compiled_installer_filename_matches_updater_asset() {
        struct CompiledOutput;
        impl Transport for CompiledOutput {
            fn releases(&self, _: &str) -> anyhow::Result<Vec<Release>> {
                Ok(vec![serde_json::from_value(serde_json::json!({
                    "tag_name": "v3.0.0.0",
                    "assets": [{
                        "name": "lively_installer.exe.sig",
                        "browser_download_url": "https://example.invalid/lively_installer.exe.sig",
                        "digest": format!("sha256:{:x}", Sha256::digest(b"signature"))
                    }, {
                        "name": "lively_installer.exe",
                        "browser_download_url": "https://example.invalid/lively_installer.exe",
                        "digest": format!("sha256:{:x}", Sha256::digest(b"setup"))
                    }]
                }))?])
            }
            fn download(&self, _: &str, _: &Path) -> anyhow::Result<()> {
                unreachable!()
            }
        }
        let mut updater = Updater::new(Repositories {
            stable: Some("someone/lively".into()),
            beta: None,
        });
        updater.check(&CompiledOutput, "2.2.1.0").unwrap();
        assert_eq!(updater.status, 1);
        assert_eq!(
            updater.candidate.as_ref().unwrap().asset.name,
            "lively_installer.exe"
        );
    }
    #[test]
    // UPD-01: a packaged or debug build stays "not checked" without any request.
    fn disabled_builds_never_check() {
        let mut updater = checked("v9.0.0.0", "3.0.0");
        updater.enabled = false;
        updater.switch(Channel::Stable);
        let fake = Fake {
            requests: Cell::new(0),
            bytes: Vec::new(),
        };
        updater.check(&fake, "3.0.0").unwrap();
        assert_eq!((updater.status, fake.requests.get()), (3, 0));
    }
    #[test]
    // UPD-06: the installer runs silently with the switches that restart the app.
    fn installer_is_started_silently() {
        let folder = tempfile::tempdir().unwrap();
        let script = folder.path().join("setup.cmd");
        std::fs::write(&script, "@echo %*> \"%~dp0args.txt\"\r\n").unwrap();
        SystemInstaller.launch(&script).unwrap();
        let record = folder.path().join("args.txt");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let args = std::fs::read_to_string(&record).unwrap_or_default();
            if args.trim_end() == "/SILENT /CLOSEAPPLICATIONS /RESTARTAPPLICATIONS" {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "{args:?}");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
    #[test]
    // UPD-07: an installer that cannot be fetched or started is reported, and the core stays.
    fn failed_update_is_shown() {
        let folder = tempfile::tempdir().unwrap();
        let updater = checked("v9.0.0.0", "3.0.0");
        let broken = Fake {
            requests: Cell::new(0),
            bytes: b"tampered".to_vec(),
        };
        let mut shown = Shown(Vec::new());
        let launch = Launch(Cell::new(0));
        assert!(!run_installer(
            &updater,
            &broken,
            &launch,
            folder.path(),
            "Failed to update",
            &mut shown
        ));
        assert_eq!(launch.0.get(), 0);
        assert!(shown.0[0].starts_with("Failed to update"), "{:?}", shown.0);
    }

    #[test]
    // UPD-07: both a missing installer and an OS launch failure show the message and decline to quit.
    fn missing_or_unstartable_installer_is_reported_without_quitting() {
        struct Download(Option<&'static [u8]>);
        impl Transport for Download {
            fn releases(&self, _: &str) -> anyhow::Result<Vec<Release>> {
                unreachable!("the update was already checked")
            }
            fn download(&self, _: &str, path: &Path) -> anyhow::Result<()> {
                if let Some(bytes) = self.0 {
                    std::fs::write(path, bytes)?;
                }
                Ok(())
            }
        }
        struct LaunchProbe(Cell<Option<i32>>);
        impl Installer for LaunchProbe {
            fn launch(&self, path: &Path) -> anyhow::Result<()> {
                SystemInstaller.launch(path).inspect_err(|error| {
                    self.0.set(
                        error
                            .downcast_ref::<std::io::Error>()
                            .unwrap()
                            .raw_os_error(),
                    );
                })
            }
        }

        let folder = tempfile::tempdir().unwrap();
        let updater = checked("v9.0.0.0", "3.0.0");
        // The second fixture matches the published checksum but isn't a valid Windows executable.
        for bytes in [None, Some(b"installer".as_slice())] {
            let mut shown = Shown(Vec::new());
            let installer = LaunchProbe(Cell::new(None));
            let quit = run_installer(
                &updater,
                &Download(bytes),
                &installer,
                folder.path(),
                "Failed to update",
                &mut shown,
            );
            assert!(!quit, "an installer failure requested core shutdown");
            assert_eq!(shown.0.len(), 1);
            assert!(shown.0[0].starts_with("Failed to update\n\nException:\n"));
            assert_eq!(installer.0.get().is_some(), bytes.is_some());
            let os_error = installer.0.get().unwrap_or(2);
            assert!(
                shown.0[0].contains(&format!("(os error {os_error})")),
                "{:?}",
                shown.0
            );
        }
    }

    #[test]
    // UPD-08: the functions the app runs for a channel switch (`prepare_channel_switch`, then
    // `run_installer` -> `install`) refuse a packaged build before any network call, ignore the
    // active channel, ask the other channel's repository, verify the download and launch the
    // installer with upstream's silent arguments (AppUpdateServer.cs SwitchReleaseChannel).
    fn channel_switch_decision_and_download() {
        use std::cell::RefCell;

        // A script stands in for the installer so its arguments can be read back.
        const SCRIPT: &[u8] = b"@echo %*> \"%~dp0args.txt\"\r\n";
        struct ChannelTransport {
            repos: RefCell<Vec<String>>,
        }
        impl Transport for ChannelTransport {
            fn releases(&self, repository: &str) -> anyhow::Result<Vec<Release>> {
                self.repos.borrow_mut().push(repository.to_owned());
                Ok(vec![
                    // The newest release may be one without an app.
                    serde_json::from_value(serde_json::json!({
                        "tag_name": "wallpaper-packs-1",
                        "prerelease": true,
                        "assets": [],
                    }))?,
                    serde_json::from_value(serde_json::json!({
                        "tag_name": "v3.1.0-beta.1",
                        "prerelease": true,
                        "assets": [{
                            "name": "lively_setup_x64_full.cmd",
                            "browser_download_url": "https://example.invalid/beta.cmd",
                            "digest": format!("sha256:{:x}", Sha256::digest(SCRIPT)),
                        }]
                    }))?,
                ])
            }
            fn download(&self, _: &str, path: &Path) -> anyhow::Result<()> {
                std::fs::write(path, SCRIPT)?;
                Ok(())
            }
        }
        /// The installer the app uses, recording what it was asked to launch.
        struct Spy(RefCell<Vec<PathBuf>>);
        impl Installer for Spy {
            fn launch(&self, path: &Path) -> anyhow::Result<()> {
                self.0.borrow_mut().push(path.to_path_buf());
                SystemInstaller.launch(path)
            }
        }
        // The app's switch: decide, then run the installer of the other channel.
        let switch = |updater: &mut Updater,
                      target: Channel,
                      packaged: bool,
                      transport: &ChannelTransport,
                      installer: &Spy,
                      directory: &Path,
                      shown: &mut Shown|
         -> anyhow::Result<bool> {
            let Some(other) = updater.prepare_channel_switch(target, packaged, transport)? else {
                return Ok(false);
            };
            anyhow::ensure!(
                run_installer(&other, transport, installer, directory, "Failed", shown),
                "{:?}",
                shown.0
            );
            *updater = other;
            Ok(true)
        };

        let folder = tempfile::tempdir().unwrap();
        let record = folder.path().join("args.txt");
        let transport = ChannelTransport {
            repos: RefCell::new(Vec::new()),
        };
        let installer = Spy(RefCell::new(Vec::new()));
        let mut shown = Shown(Vec::new());
        let mut updater = Updater::new(Repositories {
            stable: Some("fork/lively".into()),
            beta: Some("fork/lively-beta".into()),
        });

        // Packaged builds reject channel switching before any network call.
        let err = switch(
            &mut updater,
            Channel::Beta,
            true,
            &transport,
            &installer,
            folder.path(),
            &mut shown,
        )
        .unwrap_err();
        assert_eq!(err.to_string(), "msix not supported.");
        assert!(transport.repos.borrow().is_empty());
        assert!(installer.0.borrow().is_empty());

        // Switching to the already-active channel is ignored without network or launch.
        assert!(
            !switch(
                &mut updater,
                Channel::Stable,
                false,
                &transport,
                &installer,
                folder.path(),
                &mut shown
            )
            .unwrap()
        );
        assert!(transport.repos.borrow().is_empty());
        assert!(installer.0.borrow().is_empty());
        assert!(!record.exists());

        // Switching to the other channel fetches its repo, downloads, verifies and launches.
        assert!(
            switch(
                &mut updater,
                Channel::Beta,
                false,
                &transport,
                &installer,
                folder.path(),
                &mut shown
            )
            .unwrap()
        );
        assert_eq!(updater.channel, Channel::Beta);
        assert_eq!(*transport.repos.borrow(), ["fork/lively-beta"]);
        let launched = installer.0.borrow();
        assert_eq!(launched.len(), 1);
        assert_eq!(std::fs::read(&launched[0]).unwrap(), SCRIPT);
        assert!(shown.0.is_empty(), "{:?}", shown.0);
        // The installer is started silently and restarts the app, as upstream's
        // `Process.Start(filePath, "/SILENT /CLOSEAPPLICATIONS /RESTARTAPPLICATIONS")`.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let args = std::fs::read_to_string(&record).unwrap_or_default();
            if args.trim_end() == "/SILENT /CLOSEAPPLICATIONS /RESTARTAPPLICATIONS" {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "{args:?}");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    #[test]
    fn background_check_runs_off_calling_thread_and_updates_state() {
        struct GateTransport {
            entered: std::sync::mpsc::Sender<()>,
            release: std::sync::Mutex<std::sync::mpsc::Receiver<()>>,
            releases: Vec<Release>,
        }
        impl Transport for GateTransport {
            fn releases(&self, _repository: &str) -> anyhow::Result<Vec<Release>> {
                let _ = self.entered.send(());
                let _ = self.release.lock().unwrap().recv();
                Ok(self.releases.clone())
            }
            fn download(&self, _url: &str, _destination: &Path) -> anyhow::Result<()> {
                unreachable!()
            }
        }

        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let (wake_tx, wake_rx) = std::sync::mpsc::channel();
        let releases: Vec<Release> = serde_json::from_value(serde_json::json!([{
            "tag_name": "v9.0.0.0",
            "assets": [{
                "name": "lively_setup_x64_full.exe",
                "browser_download_url": "https://example.invalid/rustly_setup.exe",
                "digest": format!("sha256:{}", "a".repeat(64))
            }]
        }]))
        .unwrap();
        let transport = GateTransport {
            entered: entered_tx,
            release: std::sync::Mutex::new(release_rx),
            releases,
        };
        let mut updater = Updater::new(Repositories {
            stable: Some("fork/rustly".into()),
            beta: None,
        });
        let mut bg = BackgroundCheck::default();
        bg.start(updater.clone(), "3.1.0.0".into(), transport, move || {
            let _ = wake_tx.send(());
        });
        // Calling thread was not blocked: worker entered the transport while we continued.
        entered_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("worker thread should have started network request");
        assert!(!bg.poll(&mut updater));
        release_tx.send(()).unwrap();
        wake_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("worker thread should wake main loop");
        assert!(bg.poll(&mut updater));
        assert_eq!(updater.status, 1);
        assert_eq!(
            updater
                .candidate
                .as_ref()
                .map(|c| c.release.tag_name.as_str()),
            Some("v9.0.0.0")
        );
    }

    #[test]
    fn background_check_ignores_stale_channel_result() {
        struct ImmediateTransport(Vec<Release>);
        impl Transport for ImmediateTransport {
            fn releases(&self, _repository: &str) -> anyhow::Result<Vec<Release>> {
                Ok(self.0.clone())
            }
            fn download(&self, _url: &str, _destination: &Path) -> anyhow::Result<()> {
                unreachable!()
            }
        }
        let (wake_tx, wake_rx) = std::sync::mpsc::channel();
        let mut updater = Updater::new(Repositories {
            stable: Some("fork/rustly".into()),
            beta: Some("fork/rustly-beta".into()),
        });
        let mut bg = BackgroundCheck::default();
        let releases: Vec<Release> = serde_json::from_value(serde_json::json!([{
            "tag_name": "v9.0.0.0",
            "assets": [{
                "name": "lively_setup_x64_full.exe",
                "browser_download_url": "https://example.invalid/rustly_setup.exe",
                "digest": format!("sha256:{}", "a".repeat(64))
            }]
        }]))
        .unwrap();
        bg.start(
            updater.clone(),
            "3.1.0.0".into(),
            ImmediateTransport(releases),
            move || {
                let _ = wake_tx.send(());
            },
        );
        // Channel switched before background result arrived.
        updater.switch(Channel::Beta);
        wake_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
        assert!(!bg.poll(&mut updater));
        assert_eq!(updater.channel, Channel::Beta);
        assert!(updater.candidate.is_none());
    }
}
