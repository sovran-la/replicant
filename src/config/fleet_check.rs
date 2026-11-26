//! fleet.toml's value checks, for [`super::Fleet::parse`].

use crate::paths;
use std::path::PathBuf;

pub(super) fn absolute(raw: &str) -> std::result::Result<PathBuf, String> {
    let p = PathBuf::from(raw.trim_end_matches('/'));
    if !p.is_absolute() || paths::has_dotdot(raw) {
        return Err(format!("{raw:?} must be an absolute path with no `..`"));
    }
    Ok(p)
}

/// `sha256:` and 64 lowercase hex digits, as `approve` writes it.
pub(super) fn check_fingerprint(raw: &str) -> std::result::Result<(), String> {
    let hex = raw.strip_prefix("sha256:").unwrap_or("");
    let ok = hex.len() == 64
        && hex
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if ok {
        Ok(())
    } else {
        Err(format!(
            "{raw:?} is not a fingerprint; `approve` writes \"sha256:<64 lowercase hex>\""
        ))
    }
}

pub(super) fn check_rels(list: &[String]) -> std::result::Result<Vec<String>, String> {
    list.iter()
        .map(|p| {
            paths::check_rel(p).map_err(|why| format!("{p:?} {why}"))?;
            Ok(p.clone())
        })
        .collect()
}
