//! Which product this build is, and where its per-user folders are.
//!
//! The Rust rewrite is a separate product by default: its own data folder, temp cache and
//! startup value, so it can never read or write the installed upstream Lively. It takes over
//! upstream's names only when a package was built as a deliberate replacement and says so with
//! the marker file [`MARKER_FILE`] beside `Lively.exe`. There is no guessing from the
//! environment, the registry or an existing upstream folder, and nothing is migrated.
use crate::constants::CommonPaths;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

/// Written next to `Lively.exe` by `scripts/package.ps1 -Identity Upstream`.
pub const MARKER_FILE: &str = "Lively.identity";
/// The only accepted marker content, surrounding whitespace aside.
pub const MARKER_UPSTREAM: &str = "upstream";
/// Environment variable naming an isolated data folder; an explicit argument beats it.
pub const DATA_DIR_VARIABLE: &str = "LIVELY_DATA_DIR";

/// The per-user identity of this build.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Identity {
    /// A separate product: "Lively Wallpaper Rust", Run value `LivelyRust`.
    #[default]
    Rust,
    /// A deliberate replacement of upstream: its folders and Run value `Lively`.
    Upstream,
}

impl Identity {
    /// Product name; also the data folder below `%LOCALAPPDATA%` and the cache folder below
    /// the temp root.
    pub fn application_name(self) -> &'static str {
        match self {
            Identity::Rust => "Lively Wallpaper Rust",
            Identity::Upstream => "Lively Wallpaper",
        }
    }
    /// Folder below `%LOCALAPPDATA%`.
    pub fn data_folder(self) -> &'static str {
        self.application_name()
    }
    /// Value name below `HKCU\...\CurrentVersion\Run`.
    pub fn run_value(self) -> &'static str {
        match self {
            Identity::Rust => "LivelyRust",
            Identity::Upstream => "Lively",
        }
    }
}

/// The identity a package directory declares. A missing marker is [`Identity::Rust`]; a marker
/// that cannot be read or says anything but `upstream` is an error, never a silent default.
pub fn identity_beside(directory: &Path) -> io::Result<Identity> {
    let marker = directory.join(MARKER_FILE);
    match std::fs::read_to_string(&marker) {
        Ok(text) if text.trim() == MARKER_UPSTREAM => Ok(Identity::Upstream),
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "{} must contain exactly `{MARKER_UPSTREAM}`",
                marker.display()
            ),
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Identity::Rust),
        Err(error) => Err(io::Error::new(
            error.kind(),
            format!("cannot read {}: {error}", marker.display()),
        )),
    }
}

/// The identity of the running executable's package.
pub fn current_identity() -> io::Result<Identity> {
    let executable = std::env::current_exe()?;
    match executable.parent() {
        Some(directory) => identity_beside(directory),
        None => Ok(Identity::Rust),
    }
}

/// Where a data folder came from, in precedence order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataSource {
    /// `--data-dir` or a caller-supplied path.
    Explicit,
    /// A non-empty `LIVELY_DATA_DIR`.
    Environment,
    /// The identity's folder below `%LOCALAPPDATA%`.
    Default,
}

/// The process-level inputs that decide a [`Profile`]; injectable so tests need no globals.
#[derive(Debug, Clone)]
pub struct Environment {
    pub local_app_data: Option<OsString>,
    pub temp: PathBuf,
    pub data_dir: Option<OsString>,
}

impl Environment {
    pub fn current() -> Self {
        Self {
            local_app_data: std::env::var_os("LOCALAPPDATA"),
            temp: std::env::temp_dir(),
            data_dir: std::env::var_os(DATA_DIR_VARIABLE),
        }
    }
}

/// A resolved data folder and temp cache root. Resolving never touches the disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub identity: Identity,
    pub source: DataSource,
    pub data_dir: PathBuf,
    /// The default profile caches below the OS temp folder; an explicit or environment folder
    /// keeps its cache inside itself, so an isolated profile leaves nothing outside it.
    pub temp_root: PathBuf,
}

impl Profile {
    /// Precedence: `explicit`, then `LIVELY_DATA_DIR`, then the current identity's folder.
    pub fn resolve(explicit: Option<&Path>) -> io::Result<Self> {
        Self::resolve_with(explicit, current_identity()?, &Environment::current())
    }

    pub fn resolve_with(
        explicit: Option<&Path>,
        identity: Identity,
        environment: &Environment,
    ) -> io::Result<Self> {
        let isolated = |source, root: PathBuf| Self {
            identity,
            source,
            temp_root: root.join("temp"),
            data_dir: root,
        };
        if let Some(path) = explicit {
            return Ok(isolated(DataSource::Explicit, path.to_path_buf()));
        }
        if let Some(path) = environment.data_dir.as_ref().filter(|s| !s.is_empty()) {
            return Ok(isolated(DataSource::Environment, PathBuf::from(path)));
        }
        let local = environment
            .local_app_data
            .as_ref()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "LOCALAPPDATA missing"))?;
        Ok(Self {
            identity,
            source: DataSource::Default,
            data_dir: PathBuf::from(local).join(identity.data_folder()),
            temp_root: environment.temp.clone(),
        })
    }

    /// The upstream path set below this profile's folders, named for its identity.
    pub fn paths(&self) -> CommonPaths {
        CommonPaths::for_identity(self.identity, &self.data_dir, &self.temp_root)
    }
}
