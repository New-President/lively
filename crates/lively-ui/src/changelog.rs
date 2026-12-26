//! What is new, on the Updates page (`UI-55`): the notes of this project's releases, fetched from
//! GitHub and made into one page without scripts in the colours of the interface.
use crate::UiError;
use serde::Deserialize;

/// GitHub's list of the releases, newest first.
pub const RELEASES_URL: &str =
    "https://api.github.com/repos/New-President/lively/releases?per_page=30";
/// The same for a person, for when the list cannot be fetched.
pub const RELEASES_PAGE: &str = "https://github.com/New-President/lively/releases";

#[derive(Debug, Clone, Deserialize)]
pub struct Release {
    pub tag_name: String,
    #[serde(default)]
    pub prerelease: bool,
    pub published_at: Option<String>,
    /// The notes, which GitHub has made into HTML and cleaned.
    pub body_html: Option<String>,
}

/// Fetch the releases. It waits for the network, so it is not for the UI thread.
pub fn fetch(url: &str) -> Result<Vec<Release>, UiError> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| UiError(e.to_string()))?;
    // Only the window test has another address.
    let http = reqwest::Client::builder()
        .user_agent(concat!("Lively/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(20))
        .https_only(url == RELEASES_URL)
        .build()
        .map_err(|e| UiError(e.to_string()))?;
    let bytes = runtime
        .block_on(async {
            http.get(url)
                .header("Accept", "application/vnd.github.html+json")
                .send()
                .await?
                .error_for_status()?
                .bytes()
                .await
        })
        .map_err(|e| UiError(e.to_string()))?;
    Ok(serde_json::from_slice(&bytes)?)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The page around `content`. Its links open in the browser, and nothing in it can run.
fn page(dark: bool, content: &str) -> String {
    let (scheme, back, text, faint, line, link) = if dark {
        (
            "dark",
            "#1c1c1c",
            "#ffffff",
            "#ffffffc8",
            "#ffffff18",
            "#60cdff",
        )
    } else {
        (
            "light",
            "#fafafa",
            "#1a1a1a",
            "#0000009b",
            "#00000018",
            "#0067c0",
        )
    };
    format!(
        "<!doctype html><html><head><meta charset='utf-8'>\
        <meta http-equiv='Content-Security-Policy' content=\"default-src 'none'; style-src 'unsafe-inline'; img-src https:\">\
        <base target='_blank'><style>\
        :root{{color-scheme:{scheme}}}\
        body{{margin:0;padding:4px 16px 24px 4px;background:{back};color:{text};font:15px/1.5 'Segoe UI Variable Text','Segoe UI',sans-serif}}\
        section+section{{margin-top:24px;padding-top:20px;border-top:1px solid {line}}}\
        h2{{margin:0;font-size:20px;font-weight:600}}time{{color:{faint};font-size:13px}}\
        a{{color:{link}}}img{{max-width:100%}}code{{font-family:Consolas,monospace}}\
        table{{border-collapse:collapse}}td,th{{padding:4px 12px 4px 0;text-align:left}}\
        </style></head><body>{content}</body></html>"
    )
}

/// The page of the releases of the app; the beta version also shows its test releases.
pub fn releases_page(releases: &[Release], beta: bool, dark: bool) -> String {
    let mut content = String::new();
    for release in releases {
        let version = release.tag_name.trim_start_matches('v');
        // Not every release is an app: the wallpaper packs have one too.
        if !version.starts_with(|c: char| c.is_ascii_digit()) || (release.prerelease && !beta) {
            continue;
        }
        let day = release.published_at.as_deref().unwrap_or_default();
        content += &format!(
            "<section><h2>{}</h2><time>{}</time>{}</section>",
            escape(version),
            escape(day.split('T').next().unwrap_or_default()),
            release.body_html.as_deref().unwrap_or_default(),
        );
    }
    page(dark, &content)
}

/// The page before the list has arrived.
pub fn empty_page(dark: bool) -> String {
    page(dark, "")
}

/// The page when the list cannot be fetched: `message` and where to read it instead.
pub fn error_page(message: &str, dark: bool) -> String {
    let message = escape(message);
    page(
        dark,
        &format!("<p>{message}</p><p><a href='{RELEASES_PAGE}'>{RELEASES_PAGE}</a></p>"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// UI-55: versions of the app only, test releases only in the beta version, and no foreign
    /// markup outside the notes that GitHub has cleaned.
    #[test]
    fn the_page_lists_the_releases_of_the_app() {
        let releases: Vec<Release> = serde_json::from_str(
            r#"[{"tag_name":"v3.1.0<b>","prerelease":true,"published_at":"2027-01-02T03:04:05Z","body_html":"<p>try this</p>"},
                {"tag_name":"v3.0.1","prerelease":false,"published_at":"2026-12-25T21:26:14Z","body_html":"<ul><li>fixed</li></ul>"},
                {"tag_name":"v3.0.0","published_at":null,"body_html":null},
                {"tag_name":"wallpaper-packs-2","prerelease":true,"published_at":null,"body_html":"<p>packs</p>"}]"#,
        )
        .unwrap();
        let stable = releases_page(&releases, false, false);
        assert!(stable.contains("<h2>3.0.1</h2><time>2026-12-25</time><ul><li>fixed</li></ul>"));
        assert!(stable.contains("<h2>3.0.0</h2>"));
        assert!(!stable.contains("try this") && !stable.contains("packs"));
        let beta = releases_page(&releases, true, true);
        assert!(beta.contains("<h2>3.1.0&lt;b&gt;</h2>") && beta.contains("try this"));
        assert!(beta.contains("<h2>3.0.1</h2>") && !beta.contains("packs"));
        assert!(beta.contains("color-scheme:dark") && stable.contains("color-scheme:light"));
        assert!(error_page("a<b", false).contains("<p>a&lt;b</p>"));
    }
}
