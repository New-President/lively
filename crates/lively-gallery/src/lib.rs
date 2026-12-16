//! Client for the Lively gallery API.
//!
//! Port of `Lively.Gallery.Client` and `Lively.Models/Gallery`.
//!
//! Upstream ships the gallery switched off: release builds show "Coming Soon"
//! in place of the login buttons (`GalleryLoginViewModel.IsOpen` is only set
//! under `#if DEBUG`) and the account buttons are collapsed.
//! [`GalleryConfig::login_enabled`] carries the same default.

mod client;
mod config;
mod error;
mod login;
mod models;
mod search;
mod token_store;

pub use client::{DownloadProgress, GalleryClient, GalleryEvent};
pub use config::GalleryConfig;
pub use error::GalleryError;
pub use login::AuthProvider;
pub use models::{
    ApiResponse, HealthInfo, HealthResult, Page, ProfileDto, ReportModel, ReportType, SortingType,
    TokensModel, VoteType, WallpaperDto, WallpaperType, api_errors,
};
pub use search::{SearchQuery, SearchQueryBuilder};
pub use token_store::{FileTokenStore, MemoryTokenStore, TokenStore};
