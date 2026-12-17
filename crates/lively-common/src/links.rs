//! URL sanitation and embedded web content identification.
use crate::{Error, Result};
use lively_models::WebContentType;
use sha1::{Digest, Sha1};
use std::path::Path;
use url::Url;
/// Parse an absolute URL, assuming HTTPS for a bare hostname.
pub fn sanitize_url(address: &str) -> Result<Url> {
    let trimmed = address.trim();
    if trimmed.is_empty() || address.chars().any(char::is_control) {
        return Err(Error::InvalidInput("empty or invalid URL".into()));
    }
    Url::parse(trimmed)
        .or_else(|_| Url::parse(&format!("https://{trimmed}")))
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
fn hex_val(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}
fn decode_query_component(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                    out.push((hi << 4) | lo);
                    i += 3;
                } else {
                    out.push(b'%');
                    i += 1;
                }
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
/// Mirror `HttpUtility.ParseQueryString`: parts without `=` have a null key, and repeated keys
/// merge case-insensitively with `,` while preserving the first key's spelling.
fn parse_query_params(query: &str) -> Vec<(String, String)> {
    let mut params: Vec<(String, String)> = Vec::new();
    for part in query.split('&') {
        let Some((raw_key, raw_val)) = part.split_once('=') else {
            continue;
        };
        let key = decode_query_component(raw_key);
        let val = decode_query_component(raw_val);
        if let Some((_, existing)) = params
            .iter_mut()
            .find(|(k, _)| k.eq_ignore_ascii_case(&key))
        {
            existing.push(',');
            existing.push_str(&val);
        } else {
            params.push((key, val));
        }
    }
    params
}
/// Match upstream `Regex.Match(query["u"], @"/watch\?v=([a-zA-Z0-9_-]{11})")`.
fn watch_v_in_u(value: &str) -> Option<String> {
    const NEEDLE: &str = "/watch?v=";
    let mut rest = value;
    while let Some(pos) = rest.find(NEEDLE) {
        let after = &rest[pos + NEEDLE.len()..];
        if let Some(candidate) = after.get(..11).and_then(video_id) {
            return Some(candidate);
        }
        rest = after;
    }
    None
}
/// Split a URI path into .NET `Uri.Segments`, retaining each `/` terminator.
fn uri_segments(path: &str) -> Vec<&str> {
    if path.is_empty() {
        return vec!["/"];
    }
    let mut segments = Vec::new();
    let mut start = 0;
    for (idx, byte) in path.bytes().enumerate() {
        if byte == b'/' {
            segments.push(&path[start..=idx]);
            start = idx + 1;
        }
    }
    if start < path.len() {
        segments.push(&path[start..]);
    }
    segments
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
    if let Some(query) = u.query() {
        let params = parse_query_params(query);
        if let Some((_, v)) = params.iter().find(|(k, _)| k == "v") {
            return video_id(v);
        }
        if let Some((_, u_val)) = params.iter().find(|(k, _)| k == "u") {
            return watch_v_in_u(u_val);
        }
    }
    let segments = uri_segments(u.path());
    let last = segments.last()?.trim_end_matches('/');
    if let Some(id) = last.strip_prefix("v=") {
        return video_id(id);
    }
    if segments.len() > 2
        && segments[segments.len() - 2] != "v/"
        && segments[segments.len() - 2] != "watch/"
    {
        return None;
    }
    video_id(last)
}
/// Extract a shader ID, validating the actual host rather than a substring.
pub fn shadertoy_id(address: &str) -> Option<String> {
    let u = sanitize_url(address).ok()?;
    if !matches!(u.host_str()?, "shadertoy.com" | "www.shadertoy.com") {
        return None;
    }
    let mut p = u.path_segments()?;
    match (p.next(), p.next(), p.next()) {
        (Some("view"), Some(id), None) | (Some("view"), Some(id), Some(""))
            if !id.is_empty() && p.next().is_none() =>
        {
            Some(id.into())
        }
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
    let Ok(u) = Url::parse(address) else {
        return false;
    };
    match u.host_str() {
        Some("youtube.com" | "www.youtube.com" | "youtu.be" | "www.youtu.be") => {
            youtube_id(u.as_str()).is_some()
        }
        Some("www.bilibili.com") => u.path().starts_with("/video/"),
        _ => false,
    }
}
