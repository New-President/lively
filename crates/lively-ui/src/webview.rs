//! The WebView2 runtime the web wallpapers need (`WebViewUtil.InstallWebView2`,
//! `MainViewModel.InstallWebView2`): the bar's install button downloads Microsoft's bootstrapper and
//! runs it silently. A packaged (Store) app does not install anything itself.
use crate::UiError;
use std::path::Path;

/// Microsoft's evergreen bootstrapper, and the page that offers it to a person.
pub const DOWNLOAD_URL: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";

/// Upstream changelog URLs (`AppUpdateView.xaml.cs:31-93`, `UI-55`).
pub const CHANGELOG_STABLE_URL: &str = "https://www.livelywallpaper.net/changelog/";
pub const CHANGELOG_BETA_URL: &str = "https://www.livelywallpaper.net/changelog/beta.html";

/// WebView2 restrictions for the Updates changelog view (`UI-55`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChangelogWebViewConfig {
    pub context_menu_enabled: bool,
    pub accelerator_keys_enabled: bool,
    pub dev_tools_enabled: bool,
}

impl ChangelogWebViewConfig {
    /// Upstream `AppUpdateView.xaml.cs`: context menu, browser accelerator keys, and DevTools off.
    pub const fn upstream() -> Self {
        Self {
            context_menu_enabled: false,
            accelerator_keys_enabled: false,
            dev_tools_enabled: false,
        }
    }
}

/// Build the themed, channel-specific changelog URL (`AppUpdateView.xaml.cs:40-56`, `UI-55`).
pub fn changelog_url(
    beta: bool,
    theme: lively_models::AppTheme,
    color_light_hex: &str,
    color_dark_hex: &str,
    base_override: Option<&str>,
) -> String {
    let page_theme = match theme {
        lively_models::AppTheme::Light => "light",
        lively_models::AppTheme::Dark => "dark",
        _ => "auto",
    };
    let light = color_light_hex.trim_start_matches('#');
    let dark = color_dark_hex.trim_start_matches('#');
    let base = match base_override {
        Some(url) if !url.is_empty() => url,
        _ if beta => CHANGELOG_BETA_URL,
        _ => CHANGELOG_STABLE_URL,
    };
    let sep = if base.contains('?') { '&' } else { '?' };
    format!("{base}{sep}source=app&theme={page_theme}&colorLight={light}&colorDark={dark}")
}

/// `AppUpdateView.xaml.cs` `NewWindowRequested` handler (`UI-55`):
/// non-user-initiated popups are ignored; user-initiated `target=_blank` links are handled and
/// routed to the default browser opener.
pub fn handle_new_window(
    uri: &str,
    is_user_initiated: bool,
    open_external: &mut impl FnMut(&str),
) -> bool {
    if !is_user_initiated || uri.trim().is_empty() {
        return false;
    }
    open_external(uri);
    true
}

/// Fetch the changelog HTML for the Updates page. Loopback `http://` is permitted for local test
/// servers; all other origins require HTTPS.
pub fn fetch_changelog_html(url: &str) -> Result<String, UiError> {
    let is_loopback = url.starts_with("http://127.0.0.1:") || url.starts_with("http://localhost:");
    let error = |e: &dyn std::fmt::Display| UiError(e.to_string());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| error(&e))?;
    runtime
        .block_on(async {
            let mut builder =
                reqwest::Client::builder().connect_timeout(std::time::Duration::from_secs(10));
            if !is_loopback {
                builder = builder.https_only(true);
            }
            builder
                .build()?
                .get(url)
                .send()
                .await?
                .error_for_status()?
                .text()
                .await
        })
        .map_err(|e| error(&e))
}

/// Where the bootstrapper is saved, in the temporary folder.
pub const INSTALLER: &str = "MicrosoftEdgeWebview2Setup.exe";

/// The arguments upstream runs the bootstrapper with.
pub const ARGUMENTS: [&str; 2] = ["/silent", "/install"];

/// What an install does to the PC; a test replaces it.
pub trait Steps {
    /// Save the file at `url` to `file`.
    fn download(&mut self, url: &str, file: &Path) -> Result<(), UiError>;
    /// Run `file` and wait for it to end.
    fn run(&mut self, file: &Path, arguments: &[&str]) -> Result<(), UiError>;
}

/// `true` when the runtime was installed. A packaged app does not try (`PKG-09`); any failure is
/// `false`, and the caller then opens the download page instead.
pub fn install(packaged: bool, temp_dir: &Path, steps: &mut (impl Steps + ?Sized)) -> bool {
    if packaged {
        return false;
    }
    let file = temp_dir.join(INSTALLER);
    let installed = std::fs::create_dir_all(temp_dir)
        .map_err(|e| UiError(e.to_string()))
        .and_then(|()| steps.download(DOWNLOAD_URL, &file))
        .and_then(|()| steps.run(&file, &ARGUMENTS));
    installed.is_ok()
}

/// Whether this process runs with a package identity.
pub fn is_packaged() -> bool {
    lively_common::platform::system::package_full_name().is_ok_and(|name| name.is_some())
}

/// The real download and the real installer.
pub struct System;

impl Steps for System {
    fn download(&mut self, url: &str, file: &Path) -> Result<(), UiError> {
        let error = |e: &dyn std::fmt::Display| UiError(e.to_string());
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| error(&e))?;
        let bytes = runtime
            .block_on(async {
                reqwest::Client::builder()
                    .https_only(true)
                    .connect_timeout(std::time::Duration::from_secs(10))
                    .build()?
                    .get(url)
                    .send()
                    .await?
                    .error_for_status()?
                    .bytes()
                    .await
            })
            .map_err(|e| error(&e))?;
        std::fs::write(file, bytes).map_err(|e| error(&e))
    }

    fn run(&mut self, file: &Path, arguments: &[&str]) -> Result<(), UiError> {
        std::process::Command::new(file)
            .args(arguments)
            .status()
            .map(drop)
            .map_err(|e| UiError(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        calls: Vec<String>,
        fail_download: bool,
        fail_run: bool,
    }

    impl Steps for Fake {
        fn download(&mut self, url: &str, file: &Path) -> Result<(), UiError> {
            self.calls.push(format!(
                "download {url} {}",
                file.file_name().unwrap().to_string_lossy()
            ));
            if self.fail_download {
                return Err(UiError("offline".into()));
            }
            std::fs::write(file, "setup").map_err(|e| UiError(e.to_string()))
        }

        fn run(&mut self, file: &Path, arguments: &[&str]) -> Result<(), UiError> {
            assert!(file.is_file(), "the setup runs only once it is saved");
            self.calls.push(format!("run {}", arguments.join(" ")));
            if self.fail_run {
                Err(UiError("refused".into()))
            } else {
                Ok(())
            }
        }
    }

    #[test]
    // PKG-09: a packaged app does not touch the network or start a setup; the call says no.
    fn a_packaged_app_does_not_install() {
        let temp = tempfile::tempdir().unwrap();
        let mut steps = Fake::default();
        assert!(!install(true, temp.path(), &mut steps));
        assert!(steps.calls.is_empty(), "{:?}", steps.calls);
        assert!(!temp.path().join(INSTALLER).exists());
    }

    #[test]
    // UI-12: the install button downloads the bootstrapper and runs it silently; any failure says
    // no, so that the download page is opened instead.
    fn the_install_button_downloads_and_runs_the_setup() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("not yet there");
        let mut steps = Fake::default();
        assert!(install(false, &folder, &mut steps));
        assert_eq!(
            steps.calls,
            [
                "download https://go.microsoft.com/fwlink/p/?LinkId=2124703 \
                 MicrosoftEdgeWebview2Setup.exe",
                "run /silent /install"
            ]
        );
        let mut offline = Fake {
            fail_download: true,
            ..Default::default()
        };
        assert!(!install(false, temp.path(), &mut offline));
        assert_eq!(offline.calls.len(), 1, "nothing runs without a download");
        let mut refused = Fake {
            fail_run: true,
            ..Default::default()
        };
        assert!(!install(false, temp.path(), &mut refused));
    }
}
