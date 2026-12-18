//! Shared storage, packaging, parsing and Windows utilities for Lively.
//! Disk and network operations are synchronous; no async runtime is required.
pub mod archive;
pub mod constants;
pub mod error;
pub mod factories;
pub mod file_util;
pub mod identity;
pub mod links;
pub mod localization;
pub mod logging;
pub mod media_convert;
pub mod network;
#[cfg(windows)]
pub mod platform;
pub mod properties;
pub mod storage;
pub mod window;
pub use constants::CommonPaths;
pub use error::{Error, Result};
pub use identity::{Identity, Profile};
pub use storage::JsonStorage;
pub mod theme;
