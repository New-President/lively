//! URL sanitation and embedded web content identification.
use crate::{Error, Result};
use lively_models::WebContentType;
use sha1::{Digest, Sha1};
use std::path::Path;
use url::Url;
/// Parse an absolute URL, assuming HTTPS for a bare hostname.
pub fn sanitize_url(address: &str) -> Result<Url> {
    if address.trim().is_empty() || address.chars().any(char::is_control) {
        return Err(Error::InvalidInput("empty or invalid URL".into()));
    }
    Url::parse(address)
        .or_else(|_| Url::parse(&format!("https://{address}")))
        .map_err(|e| Error::InvalidInput(e.to_string()))
}
/// Return the last URL path segment, or its hostname for a root URL.
pub fn last_segment_url(address: &str) -> String {
    match Url::parse(address) {
        Ok(url) => url
            .path_segments()
            .and_then(|mut s| s.rfind(|s| !s.is_empty()))
            .map(str::to_owned)
            .unwrap_or_else(|| url.host_str().unwrap_or("").replace("www.", "")),
        Err(_) => address.into(),
    }
}
/// Match upstream SHA-1's first eight bytes, encoded as lowercase hex.
pub fn stable_host_name(file: &Path) -> String {
    let directory = file
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(file);
    let hash = Sha1::digest(directory.to_string_lossy().as_bytes());
    hash[..8].iter().map(|b| format!("{b:02x}")).collect()
}
fn video_id(s: &str) -> Option<String> {
    (s.len() == 11
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'))
    .then(|| s.into())
}
/// Extract a YouTube video ID only from upstream's supported hosts and paths.
pub fn youtube_id(address: &str) -> Option<String> {
    let u = sanitize_url(address).ok()?;
    if !matches!(
        u.host_str()?,
        "youtube.com" | "www.youtube.com" | "youtu.be" | "www.youtu.be"
    ) {
        return None;
    }
    let pairs: Vec<_> = u.query_pairs().collect();
    if let Some((_, v)) = pairs.iter().find(|(k, _)| k == "v") {
        return video_id(v);
    }
    if let Some((_, v)) = pairs.iter().find(|(k, _)| k == "u") {
        let nested = Url::parse(&format!("https://youtube.com{v}")).ok()?;
        return nested
            .query_pairs()
            .find(|(k, _)| k == "v")
            .and_then(|(_, v)| video_id(&v));
    }
    let segments: Vec<_> = u.path_segments()?.filter(|s| !s.is_empty()).collect();
    match segments.as_slice() {
        [id] => video_id(id.strip_prefix("v=").unwrap_or(id)),
        ["v" | "watch", id] => video_id(id),
        _ => None,
    }
}
/// Extract a shader ID, validating the actual host rather than a substring.
pub fn shadertoy_id(address: &str) -> Option<String> {
    let u = sanitize_url(address).ok()?;
    if !matches!(u.host_str()?, "shadertoy.com" | "www.shadertoy.com") {
        return None;
    }
    let mut p = u.path_segments()?;
    match (p.next(), p.next(), p.next()) {
        (Some("view"), Some(id), None) if !id.is_empty() => Some(id.into()),
        _ => None,
    }
}
/// Identify an embedded shader, YouTube video, generic URL, or empty input.
pub fn content_type(address: &str) -> (WebContentType, Option<String>) {
    if address.is_empty() {
        return (WebContentType::none, None);
    }
    if let Some(id) = shadertoy_id(address) {
        return (WebContentType::shadertoy, Some(id));
    }
    if let Some(id) = youtube_id(address) {
        return (WebContentType::youtube, Some(id));
    }
    (WebContentType::generic, None)
}

/// Recognize supported YouTube and Bilibili stream URLs.
pub fn is_supported_video_stream(address: &str) -> bool {
    if youtube_id(address).is_some() {
        return true;
    }
    sanitize_url(address)
        .is_ok_and(|u| u.host_str() == Some("www.bilibili.com") && u.path().starts_with("/video/"))
}
