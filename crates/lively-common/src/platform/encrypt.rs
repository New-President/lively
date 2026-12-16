//! DPAPI CurrentUser encryption, with upstream's exact optional entropy.
use crate::{Error, JsonStorage, Result, constants::UNIQUE_APP_NAME};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Serialize, de::DeserializeOwned};
use std::path::Path;
use windows::{
    Win32::{
        Foundation::{HLOCAL, LocalFree},
        Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
        },
    },
    core::PCWSTR,
};
struct LocalBlob(CRYPT_INTEGER_BLOB);
impl Drop for LocalBlob {
    fn drop(&mut self) {
        // SAFETY: DPAPI allocates this buffer with LocalAlloc; this guard is its only owner.
        unsafe {
            let _ = LocalFree(Some(HLOCAL(self.0.pbData.cast())));
        }
    }
}
fn transform(data: &[u8], protect: bool) -> Result<Vec<u8>> {
    let size = u32::try_from(data.len())
        .map_err(|_| Error::InvalidInput("DPAPI input exceeds u32".into()))?;
    let input = CRYPT_INTEGER_BLOB {
        cbData: size,
        pbData: data.as_ptr().cast_mut(),
    };
    let entropy = CRYPT_INTEGER_BLOB {
        cbData: UNIQUE_APP_NAME.len() as u32,
        pbData: UNIQUE_APP_NAME.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: Input buffers live through the call and DPAPI treats them as read-only.
    // The output is immediately wrapped in an owning LocalFree guard.
    unsafe {
        if protect {
            CryptProtectData(
                &input,
                PCWSTR::null(),
                Some(&entropy),
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )?;
        } else {
            CryptUnprotectData(
                &input,
                None,
                Some(&entropy),
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )?;
        }
        let owned = LocalBlob(output);
        if owned.0.cbData == 0 {
            return Ok(Vec::new());
        }
        Ok(std::slice::from_raw_parts(owned.0.pbData, owned.0.cbData as usize).to_vec())
    }
}
/// Encrypt bytes with CurrentUser DPAPI and Lively's optional entropy.
pub fn protect(data: &[u8]) -> Result<Vec<u8>> {
    transform(data, true)
}
/// Decrypt bytes with CurrentUser DPAPI and Lively's optional entropy.
pub fn unprotect(data: &[u8]) -> Result<Vec<u8>> {
    transform(data, false)
}
/// Serialize UTF-8 JSON before protecting it with DPAPI.
pub fn protect_json(value: &impl Serialize) -> Result<Vec<u8>> {
    protect(&serde_json::to_vec(value)?)
}
/// Decrypt DPAPI bytes and deserialize the embedded UTF-8 JSON.
pub fn unprotect_json<T: DeserializeOwned>(data: &[u8]) -> Result<T> {
    Ok(lively_models::from_slice(&unprotect(data)?)?)
}
/// Newtonsoft serializes byte[] as a Base64 JSON string, not an array.
pub fn store(path: &Path, value: &impl Serialize) -> Result<()> {
    JsonStorage::store(path, &STANDARD.encode(protect_json(value)?))
}
/// Read a file into the requested data contract, preserving model extension fields.
pub fn load<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let encoded: String = JsonStorage::load(path)?;
    let bytes = STANDARD
        .decode(encoded)
        .map_err(|e| Error::InvalidInput(e.to_string()))?;
    unprotect_json(&bytes)
}
