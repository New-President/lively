//! `ITokenStore`, `JsonTokenStore` and `EncryptUtil`.
//!
//! `Tokens.dat` is what upstream writes: a JSON string holding the base64 of
//! the DPAPI (current user) encryption of the tokens as JSON, with the single
//! instance name as additional entropy. Both apps can read each other's file.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::models::from_json;
use crate::{GalleryError, TokensModel};

/// `Constants.SingleInstance.UniqueAppName`.
const ENTROPY: &[u8] = b"LIVELY:DESKTOPWALLPAPERSYSTEM";

pub trait TokenStore: Send + Sync {
    /// The current tokens; `None` when there is nothing readable.
    fn get(&self) -> Option<TokensModel>;
    /// Replaces the tokens. They are in effect even if saving them fails.
    fn set(&self, tokens: TokensModel) -> Result<(), GalleryError>;
    /// Signs out.
    fn clear(&self) -> Result<(), GalleryError> {
        self.set(TokensModel::default())
    }
}

/// Keeps tokens for the life of the process only.
#[derive(Debug, Default)]
pub struct MemoryTokenStore(Mutex<Option<TokensModel>>);

impl MemoryTokenStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl TokenStore for MemoryTokenStore {
    fn get(&self) -> Option<TokensModel> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn set(&self, tokens: TokensModel) -> Result<(), GalleryError> {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(tokens);
        Ok(())
    }
}

/// `Tokens.dat` at a path the caller chooses; upstream uses
/// `%LOCALAPPDATA%\Lively Wallpaper\Tokens.dat`.
#[derive(Debug)]
pub struct FileTokenStore {
    path: PathBuf,
    cache: Mutex<Option<TokensModel>>,
}

impl FileTokenStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            cache: Mutex::new(None),
        }
    }
}

impl TokenStore for FileTokenStore {
    fn get(&self) -> Option<TokensModel> {
        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        if cache.is_none() {
            match load(&self.path) {
                Ok(tokens) => *cache = tokens,
                Err(error) => tracing::warn!("cannot load stored tokens: {error}"),
            }
        }
        cache.clone()
    }

    fn set(&self, tokens: TokensModel) -> Result<(), GalleryError> {
        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        let result = store(&self.path, &tokens);
        *cache = Some(tokens);
        result
    }
}

/// `Ok(None)` when there is no file yet.
fn load(path: &Path) -> Result<Option<TokensModel>, GalleryError> {
    let text = match std::fs::read(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let text = text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&text);
    let encoded: String = serde_json::from_slice(text)
        .map_err(|e| GalleryError::TokenStore(format!("not a JSON string: {e}")))?;
    let protected =
        base64_decode(&encoded).ok_or_else(|| GalleryError::TokenStore("not base64".into()))?;
    let plain = dpapi::unprotect(&protected, ENTROPY)?;
    from_json(&plain)
        .map(Some)
        .map_err(|e| GalleryError::TokenStore(format!("bad token JSON: {e}")))
}

fn store(path: &Path, tokens: &TokensModel) -> Result<(), GalleryError> {
    let plain = serde_json::to_vec(tokens).map_err(|e| GalleryError::TokenStore(e.to_string()))?;
    let protected = dpapi::protect(&plain, ENTROPY)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // Write beside the target and rename, so a crash cannot leave half a file.
    let mut temp = path.as_os_str().to_owned();
    temp.push(".tmp");
    std::fs::write(&temp, format!("\"{}\"", base64_encode(&protected)))?;
    std::fs::rename(&temp, path)?;
    Ok(())
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let mut block = [0u8; 3];
        block[..chunk.len()].copy_from_slice(chunk);
        let n = u32::from(block[0]) << 16 | u32::from(block[1]) << 8 | u32::from(block[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(BASE64[(n >> (18 - 6 * i)) as usize & 63] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    let body = text.trim_end_matches('=');
    if bytes.len() - body.len() > 2 {
        return None;
    }
    let mut out = Vec::with_capacity(body.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in body.bytes() {
        let value = BASE64.iter().position(|&b| b == c)? as u32;
        acc = (acc << 6 | value) & 0x00FF_FFFF;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

#[cfg(windows)]
mod dpapi {
    use std::ptr;

    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    };

    use crate::GalleryError;

    /// A blob DPAPI allocated, released with `LocalFree`.
    struct Output(CRYPT_INTEGER_BLOB);

    impl Output {
        fn new() -> Self {
            Self(CRYPT_INTEGER_BLOB {
                cbData: 0,
                pbData: ptr::null_mut(),
            })
        }

        fn to_vec(&self) -> Vec<u8> {
            if self.0.pbData.is_null() {
                return Vec::new();
            }
            // SAFETY: DPAPI returned `cbData` initialised bytes at `pbData`,
            // which live until `LocalFree` in `drop`.
            unsafe { std::slice::from_raw_parts(self.0.pbData, self.0.cbData as usize) }.to_vec()
        }
    }

    impl Drop for Output {
        fn drop(&mut self) {
            if !self.0.pbData.is_null() {
                // SAFETY: the pointer was allocated by DPAPI with `LocalAlloc`
                // and is freed only here.
                unsafe { LocalFree(self.0.pbData.cast()) };
            }
        }
    }

    fn input(data: &[u8]) -> Result<CRYPT_INTEGER_BLOB, GalleryError> {
        Ok(CRYPT_INTEGER_BLOB {
            cbData: u32::try_from(data.len())
                .map_err(|_| GalleryError::TokenStore("data too large".into()))?,
            // DPAPI only reads input blobs.
            pbData: data.as_ptr().cast_mut(),
        })
    }

    pub fn protect(data: &[u8], entropy: &[u8]) -> Result<Vec<u8>, GalleryError> {
        let (data, entropy) = (input(data)?, input(entropy)?);
        let mut out = Output::new();
        // SAFETY: the input blobs point to slices that outlive the call, the
        // optional pointers are null and `out` is a valid place for the result.
        let ok = unsafe {
            CryptProtectData(
                &data,
                ptr::null(),
                &entropy,
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out.0,
            )
        };
        if ok == 0 {
            return Err(last_error("encrypt"));
        }
        Ok(out.to_vec())
    }

    pub fn unprotect(data: &[u8], entropy: &[u8]) -> Result<Vec<u8>, GalleryError> {
        let (data, entropy) = (input(data)?, input(entropy)?);
        let mut out = Output::new();
        // SAFETY: as in `protect`; no description is requested.
        let ok = unsafe {
            CryptUnprotectData(
                &data,
                ptr::null_mut(),
                &entropy,
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out.0,
            )
        };
        if ok == 0 {
            return Err(last_error("decrypt"));
        }
        Ok(out.to_vec())
    }

    fn last_error(what: &str) -> GalleryError {
        let error = std::io::Error::last_os_error();
        GalleryError::TokenStore(format!("cannot {what}: {error}"))
    }
}

#[cfg(not(windows))]
mod dpapi {
    use crate::GalleryError;

    fn unsupported() -> GalleryError {
        GalleryError::TokenStore("DPAPI exists only on Windows".into())
    }

    pub fn protect(_: &[u8], _: &[u8]) -> Result<Vec<u8>, GalleryError> {
        Err(unsupported())
    }

    pub fn unprotect(_: &[u8], _: &[u8]) -> Result<Vec<u8>, GalleryError> {
        Err(unsupported())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_rfc_4648() {
        for (plain, encoded) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64_encode(plain.as_bytes()), encoded);
            assert_eq!(base64_decode(encoded).unwrap(), plain.as_bytes());
        }
        let all: Vec<u8> = (0..=255).collect();
        assert_eq!(base64_decode(&base64_encode(&all)).unwrap(), all);
        assert_eq!(base64_decode("Zg="), None);
        assert_eq!(base64_decode("Z!=="), None);
    }

    fn sample() -> TokensModel {
        TokensModel {
            access_token: Some("access".into()),
            refresh_token: Some("refresh".into()),
            provider: Some("GITHUB".into()),
            expiration: "2030-01-02T03:04:05.1234567Z".into(),
        }
    }

    #[cfg(windows)]
    #[test]
    fn file_round_trip_is_encrypted() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Tokens.dat");
        let store = FileTokenStore::new(&path);
        assert_eq!(store.get(), None);
        store.set(sample()).unwrap();

        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with('"') && text.ends_with('"'));
        assert!(!text.contains("access"));
        assert_eq!(FileTokenStore::new(&path).get(), Some(sample()));

        store.clear().unwrap();
        assert_eq!(
            FileTokenStore::new(&path).get(),
            Some(TokensModel::default())
        );
    }

    #[test]
    fn unreadable_file_means_signed_out() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Tokens.dat");
        std::fs::write(&path, "\"bm90IGRwYXBp\"").unwrap();
        assert_eq!(FileTokenStore::new(&path).get(), None);
    }

    /// Runs the .NET code of `EncryptUtil` against our file, both ways.
    #[cfg(windows)]
    #[test]
    fn interoperates_with_dotnet_protected_data() {
        let dir = tempfile::tempdir().unwrap();
        let ours = dir.path().join("ours.dat");
        let theirs = dir.path().join("theirs.dat");
        store(&ours, &sample()).unwrap();

        let script = r#"
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Security
$entropy = [Text.Encoding]::UTF8.GetBytes('LIVELY:DESKTOPWALLPAPERSYSTEM')
$blob = [Convert]::FromBase64String((Get-Content -Raw $env:OURS | ConvertFrom-Json))
$plain = [Security.Cryptography.ProtectedData]::Unprotect($blob, $entropy, 'CurrentUser')
[Console]::Out.Write([Text.Encoding]::UTF8.GetString($plain))
$json = '{"AccessToken":"from-net","RefreshToken":"r2","Provider":"GOOGLE","Expiration":"2031-05-06T07:08:09Z"}'
$out = [Security.Cryptography.ProtectedData]::Protect([Text.Encoding]::UTF8.GetBytes($json), $entropy, 'CurrentUser')
[IO.File]::WriteAllText($env:THEIRS, '"' + [Convert]::ToBase64String($out) + '"')
"#;
        let output = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .env("OURS", &ours)
            .env("THEIRS", &theirs)
            .env_remove("PSModulePath")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            r#"{"AccessToken":"access","RefreshToken":"refresh","Provider":"GITHUB","Expiration":"2030-01-02T03:04:05.1234567Z"}"#
        );
        let loaded = FileTokenStore::new(&theirs).get().unwrap();
        assert_eq!(loaded.access_token.as_deref(), Some("from-net"));
        assert_eq!(loaded.provider.as_deref(), Some("GOOGLE"));
        assert_eq!(loaded.expiration, "2031-05-06T07:08:09Z");
    }
}
