//! Client for the Lively gallery API.
//!
//! Port of `Lively.Gallery.Client` and `Lively.Models/Gallery`.
//!
//! Upstream ships the gallery switched off: release builds show "Coming Soon"
//! in place of the login buttons (`GalleryLoginViewModel.IsOpen` is only set
//! under `#if DEBUG`) and the account buttons are collapsed.
//! [`GalleryConfig::login_enabled`] carries the same default.

mod cache;
mod client;
mod config;
mod error;
mod install;
mod login;
mod models;
mod search;
mod session;
mod token_store;

pub use cache::{CACHE_DURATION, DiskCache};
pub use client::{DownloadProgress, GalleryClient, GalleryEvent};
pub use config::GalleryConfig;
pub use error::GalleryError;
pub use install::{Downloads, IDLE_PROGRESS_TEXT, InstallDirs, Installed, progress_text, unpack};
pub use login::AuthProvider;
pub use models::{
    ApiResponse, HealthInfo, HealthResult, Page, ProfileDto, ReportModel, ReportType, SortingType,
    TokensModel, VoteType, WallpaperDto, WallpaperType, api_errors,
};
pub use search::{SearchQuery, SearchQueryBuilder};
pub use session::{
    GalleryItem, GalleryPager, RESTORE_DELAY, SubscriptionItem, missing_subscriptions,
    restore_candidates, sort_not_installed_first,
};
pub use token_store::{FileTokenStore, MemoryTokenStore, TokenStore};
