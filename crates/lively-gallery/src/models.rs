//! `Lively.Models/Gallery`.
//!
//! The server is read the way Newtonsoft reads it, with case-insensitive
//! property names: every answer goes through [`from_json`], which lowercases
//! the keys before serde sees them. Writing uses the C# property names.

use std::fmt;

use chrono::{DateTime, NaiveDateTime, Utc};
use serde::de::{DeserializeOwned, Deserializer};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Error codes the server sends (`ApiErrors.cs`).
pub mod api_errors {
    pub const NOT_FOUND: &str = "NOT_FOUND";
    pub const CODE_CANNOT_BE_NULL_OR_EMPTY: &str = "CODE_CANNOT_BE_NULL_OR_EMPTY";
    pub const INVALID_ACCESS_TOKEN: &str = "INVALID_ACCESS_TOKEN";
    pub const REFRESH_TOKENS_DOESNT_MATCH: &str = "REFRESH_TOKENS_DOESNT_MATCH";
    pub const INVALID_SORTING_TYPE: &str = "INVALID_SORTING_TYPE";
    pub const INVALID_PAGE_INDEX: &str = "INVALID_PAGE_INDEX";
    pub const INVALID_CONTENT_TYPE: &str = "INVALID_CONTENT_TYPE";
    pub const MALFORMED_ARCHIVE: &str = "MALFORMED_WALLPAPER_ARCHIVE";
    pub const ALREADY_SUBSCRIBED_TO_WALLPAPER: &str = "ALREADY_SUBSCRIBED_TO_WALLPAPER";
    pub const NOT_SUBSCRIBED_TO_WALLPAPER: &str = "NOT_SUBSCRIBED_TO_WALLPAPER";
    pub const TOKENS_EXPIRED: &str = "TOKENS_EXPIRED";
}

/// Parses JSON, matching property names without regard to case.
pub(crate) fn from_json<T: DeserializeOwned>(bytes: &[u8]) -> serde_json::Result<T> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let value: Value = serde_json::from_slice(bytes)?;
    serde_json::from_value(lowercase_keys(value))
}

fn lowercase_keys(value: Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(k, v)| (k.to_ascii_lowercase(), lowercase_keys(v)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.into_iter().map(lowercase_keys).collect()),
        other => other,
    }
}

fn null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ApiResponse<T> {
    #[serde(rename(serialize = "Success", deserialize = "success"), default)]
    pub success: bool,
    #[serde(
        rename(serialize = "Data", deserialize = "data"),
        default = "Option::default"
    )]
    pub data: Option<T>,
    #[serde(rename(serialize = "Errors", deserialize = "errors"), default)]
    pub errors: Option<Vec<String>>,
    #[serde(rename(serialize = "StatusCode", deserialize = "statuscode"), default)]
    pub status_code: u16,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Page<T> {
    #[serde(rename(serialize = "Number", deserialize = "number"), default)]
    pub number: i32,
    #[serde(
        rename(serialize = "NextPageAvailable", deserialize = "nextpageavailable"),
        default
    )]
    pub next_page_available: bool,
    #[serde(rename(serialize = "Data", deserialize = "data"), default = "Vec::new")]
    pub data: Vec<T>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileDto {
    #[serde(
        rename(serialize = "Id", deserialize = "id"),
        default,
        deserialize_with = "null_default"
    )]
    pub id: String,
    #[serde(
        rename(serialize = "DisplayName", deserialize = "displayname"),
        default,
        deserialize_with = "null_default"
    )]
    pub display_name: String,
    #[serde(rename(serialize = "AvatarUrl", deserialize = "avatarurl"), default)]
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WallpaperDto {
    #[serde(
        rename(serialize = "Id", deserialize = "id"),
        default,
        deserialize_with = "null_default"
    )]
    pub id: String,
    #[serde(rename(serialize = "AppVersion", deserialize = "appversion"), default)]
    pub app_version: Option<String>,
    #[serde(
        rename(serialize = "Title", deserialize = "title"),
        default,
        deserialize_with = "null_default"
    )]
    pub title: String,
    #[serde(rename(serialize = "Author", deserialize = "author"), default)]
    pub author: Option<ProfileDto>,
    #[serde(rename(serialize = "License", deserialize = "license"), default)]
    pub license: Option<String>,
    #[serde(rename(serialize = "Contact", deserialize = "contact"), default)]
    pub contact: Option<String>,
    #[serde(
        rename(serialize = "IsPreviewAvailable", deserialize = "ispreviewavailable"),
        default
    )]
    pub is_preview_available: bool,
    /// Filled in by the client from the id.
    #[serde(rename(serialize = "Thumbnail", deserialize = "thumbnail"), default)]
    pub thumbnail: Option<String>,
    /// Filled in by the client when a preview exists.
    #[serde(rename(serialize = "Preview", deserialize = "preview"), default)]
    pub preview: Option<String>,
    #[serde(rename(serialize = "Type", deserialize = "type"), default)]
    pub kind: WallpaperType,
    #[serde(rename(serialize = "VoteCount", deserialize = "votecount"), default)]
    pub vote_count: i32,
    #[serde(
        rename(serialize = "Description", deserialize = "description"),
        default
    )]
    pub description: Option<String>,
    #[serde(
        rename(serialize = "Tags", deserialize = "tags"),
        default,
        deserialize_with = "null_default"
    )]
    pub tags: Vec<String>,
}

/// `Lively.Models.Enums.WallpaperType`, with the same numbers.
///
/// Accepts a number or a name; a value this build does not know becomes
/// [`WallpaperType::Unknown`] so that it does not fail a whole page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum WallpaperType {
    #[default]
    App,
    Web,
    WebAudio,
    Url,
    Bizhawk,
    Unity,
    Godot,
    Video,
    Gif,
    UnityAudio,
    VideoStream,
    Picture,
    Unknown(i64),
}

const WALLPAPER_TYPES: [(WallpaperType, &str); 12] = [
    (WallpaperType::App, "app"),
    (WallpaperType::Web, "web"),
    (WallpaperType::WebAudio, "webaudio"),
    (WallpaperType::Url, "url"),
    (WallpaperType::Bizhawk, "bizhawk"),
    (WallpaperType::Unity, "unity"),
    (WallpaperType::Godot, "godot"),
    (WallpaperType::Video, "video"),
    (WallpaperType::Gif, "gif"),
    (WallpaperType::UnityAudio, "unityaudio"),
    (WallpaperType::VideoStream, "videostream"),
    (WallpaperType::Picture, "picture"),
];

impl WallpaperType {
    /// The number upstream stores in `LivelyInfo.json`.
    pub fn number(self) -> i64 {
        match self {
            Self::Unknown(n) => n,
            known => WALLPAPER_TYPES
                .iter()
                .position(|(t, _)| *t == known)
                .map_or(0, |i| i as i64),
        }
    }

    fn from_number(n: i64) -> Self {
        usize::try_from(n)
            .ok()
            .and_then(|i| WALLPAPER_TYPES.get(i))
            .map_or(Self::Unknown(n), |(t, _)| *t)
    }
}

impl Serialize for WallpaperType {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_i64(self.number())
    }
}

impl<'de> Deserialize<'de> for WallpaperType {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match Value::deserialize(deserializer)? {
            Value::Number(n) => n
                .as_i64()
                .map(Self::from_number)
                .ok_or_else(|| serde::de::Error::custom("wallpaper type is not an integer")),
            Value::String(s) => Ok(WALLPAPER_TYPES
                .iter()
                .find(|(_, name)| name.eq_ignore_ascii_case(&s))
                .map_or(Self::Unknown(-1), |(t, _)| *t)),
            other => Err(serde::de::Error::custom(format!(
                "wallpaper type cannot be {other}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SortingType {
    AllTimeTop,
    Newest,
    #[default]
    Trending,
}

impl SortingType {
    /// The name sent in the query string.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AllTimeTop => "AllTimeTop",
            Self::Newest => "Newest",
            Self::Trending => "Trending",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoteType {
    Downvote = 0,
    Upvote = 1,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ReportType {
    #[default]
    Other = 0,
    WrongGenre = 1,
    NudityViolence = 2,
    CopyrightViolation = 3,
    Spam = 4,
}

/// A wallpaper report. Upstream declares it but has no endpoint for it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReportModel {
    pub report: ReportType,
    pub message: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HealthInfo {
    #[serde(rename(serialize = "Key", deserialize = "key"), default)]
    pub key: Option<String>,
    #[serde(
        rename(serialize = "Description", deserialize = "description"),
        default
    )]
    pub description: Option<String>,
    /// A .NET `TimeSpan`, such as `00:00:00.0123456`.
    #[serde(rename(serialize = "Duration", deserialize = "duration"), default)]
    pub duration: Option<String>,
    #[serde(rename(serialize = "Status", deserialize = "status"), default)]
    pub status: Option<String>,
    #[serde(rename(serialize = "Error", deserialize = "error"), default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HealthResult {
    #[serde(rename(serialize = "Name", deserialize = "name"), default)]
    pub name: Option<String>,
    #[serde(rename(serialize = "Status", deserialize = "status"), default)]
    pub status: Option<String>,
    /// A .NET `TimeSpan`.
    #[serde(rename(serialize = "Duration", deserialize = "duration"), default)]
    pub duration: Option<String>,
    #[serde(
        rename(serialize = "Info", deserialize = "info"),
        default,
        deserialize_with = "null_default"
    )]
    pub info: Vec<HealthInfo>,
}

/// `DateTime.MinValue` as Newtonsoft writes it.
const MIN_DATE: &str = "0001-01-01T00:00:00";

fn min_date() -> String {
    MIN_DATE.into()
}

/// The stored and exchanged tokens. `Debug` leaves the secrets out.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokensModel {
    #[serde(
        rename(serialize = "AccessToken", deserialize = "accesstoken"),
        default
    )]
    pub access_token: Option<String>,
    #[serde(
        rename(serialize = "RefreshToken", deserialize = "refreshtoken"),
        default
    )]
    pub refresh_token: Option<String>,
    #[serde(rename(serialize = "Provider", deserialize = "provider"), default)]
    pub provider: Option<String>,
    /// ISO 8601, kept as received so that it goes back unchanged.
    #[serde(
        rename(serialize = "Expiration", deserialize = "expiration"),
        default = "min_date"
    )]
    pub expiration: String,
}

impl Default for TokensModel {
    /// The signed-out state upstream stores on logout.
    fn default() -> Self {
        Self {
            access_token: None,
            refresh_token: None,
            provider: None,
            expiration: min_date(),
        }
    }
}

impl TokensModel {
    /// The expiry time; a value without an offset is UTC.
    pub fn expires_at(&self) -> Option<DateTime<Utc>> {
        DateTime::parse_from_rfc3339(&self.expiration)
            .map(|d| d.with_timezone(&Utc))
            .ok()
            .or_else(|| {
                NaiveDateTime::parse_from_str(&self.expiration, "%Y-%m-%dT%H:%M:%S%.f")
                    .ok()
                    .map(|d| d.and_utc())
            })
    }
}

impl fmt::Debug for TokensModel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TokensModel")
            .field("access_token", &self.access_token.as_ref().map(|_| "***"))
            .field("refresh_token", &self.refresh_token.as_ref().map(|_| "***"))
            .field("provider", &self.provider)
            .field("expiration", &self.expiration)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_camel_and_pascal_case_alike() {
        for json in [
            r#"{"id":"a","title":"T","isPreviewAvailable":true,"type":"Video","voteCount":3,"author":{"displayName":"n"},"tags":null}"#,
            r#"{"Id":"a","Title":"T","IsPreviewAvailable":true,"Type":7,"VoteCount":3,"Author":{"DisplayName":"n"}}"#,
        ] {
            let dto: WallpaperDto = from_json(json.as_bytes()).unwrap();
            assert_eq!(dto.id, "a");
            assert_eq!(dto.title, "T");
            assert!(dto.is_preview_available);
            assert_eq!(dto.kind, WallpaperType::Video);
            assert_eq!(dto.vote_count, 3);
            assert_eq!(dto.author.unwrap().display_name, "n");
            assert!(dto.tags.is_empty());
        }
    }

    #[test]
    fn wallpaper_type_numbers_match_upstream() {
        assert_eq!(WallpaperType::App.number(), 0);
        assert_eq!(WallpaperType::Video.number(), 7);
        assert_eq!(WallpaperType::Picture.number(), 11);
        let unknown: WallpaperType = serde_json::from_str("40").unwrap();
        assert_eq!(unknown, WallpaperType::Unknown(40));
        assert_eq!(unknown.number(), 40);
    }

    #[test]
    fn expiry_accepts_the_forms_newtonsoft_writes() {
        let mut tokens = TokensModel::default();
        assert_eq!(tokens.expires_at().unwrap().timestamp(), -62_135_596_800);
        for text in [
            "2030-01-02T03:04:05Z",
            "2030-01-02T03:04:05.0000000",
            "2030-01-02T05:04:05+02:00",
        ] {
            tokens.expiration = text.into();
            assert_eq!(tokens.expires_at().unwrap().timestamp(), 1_893_553_445);
        }
        tokens.expiration = "soon".into();
        assert_eq!(tokens.expires_at(), None);
    }

    #[test]
    fn debug_output_hides_tokens() {
        let tokens = TokensModel {
            access_token: Some("secret-a".into()),
            refresh_token: Some("secret-r".into()),
            ..Default::default()
        };
        assert!(!format!("{tokens:?}").contains("secret"));
    }
}
