//! Pure Windows theme preference interpretation.
use lively_models::AppTheme;
/// Missing preference means Light; a registry read failure means Dark, matching upstream.
pub fn from_registry(value: std::result::Result<Option<u32>, ()>) -> AppTheme {
    match value {
        Ok(None) => AppTheme::Light,
        Ok(Some(value)) if value > 0 => AppTheme::Light,
        _ => AppTheme::Dark,
    }
}
