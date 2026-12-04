//! The manifests a loose unit's baseline was agreed on (PLAN.md, "Loose
//! units per file", rev 25): its *sidecar*, kept beside the baseline on
//! this leaf only, in
//! `state/baseline-files/<hash of the unit>/<hash of the baseline>.json`.
//!
//! The [`Baseline`] record is unchanged (home keeps a copy of it, and every
//! plan reads them all); a sidecar is read only for a loose unit both sides
//! changed, to decide it per file. It holds each side's transfer manifest
//! entries: once where the two sides' entries are equal in every field,
//! else each side's own. It names the baseline it belongs to (its unit, its
//! `at`, both states) and counts only for that one; anything else (none, an
//! unreadable one, another version's, another baseline's) is
//! [`Loaded::Unusable`], never an error: the unit is then decided whole.
//!
//! Written ahead of its baseline, under a name no other baseline has; the
//! unit's other sidecars are pruned once the baseline is written
//! ([`crate::baseline::put_with_files`]). A crash anywhere between leaves
//! either the old pair or the new one.

use crate::Result;
use crate::baseline::Baseline;
use crate::native::manifest::Entry;
use crate::state::UnitState;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// The state a baseline records for both sides when it leaves a path
/// unsettled (a skipped file conflict, a path that moved while the sync
/// ran): no side's hash equals it, so the next sync decides the unit per
/// file again rather than take the fast path past that path. A `Present`
/// state, as 0.4.14 reads one (review R0-08); it cannot be a hash.
pub const UNRESOLVED: &str = "unresolved";

/// The sidecar format this build reads and writes.
pub const SIDECAR_VERSION: u32 = 1;

/// The sidecar as stored. Short field names: a loose unit lists tens of
/// thousands of entries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Stored {
    version: u32,
    rel: String,
    at: u64,
    leaf: UnitState,
    home: UnitState,
    /// Entries both sides hold, equal in every field.
    #[serde(rename = "c", default)]
    common: Vec<Entry>,
    /// The rest of each side's entries.
    #[serde(rename = "l", default)]
    leaf_own: Vec<Entry>,
    #[serde(rename = "h", default)]
    home_own: Vec<Entry>,
    /// File conflicts the person skipped when this baseline was written.
    #[serde(rename = "u", default, skip_serializing_if = "Vec::is_empty")]
    unresolved: Vec<String>,
}

/// Each side's entries at a baseline, sorted by path, and the paths left
/// unresolved by a skipped file conflict (what `status` shows in red).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sides {
    pub leaf: Vec<Entry>,
    pub home: Vec<Entry>,
    pub unresolved: Vec<String>,
}

fn find<'e>(entries: &'e [Entry], rel: &str) -> Option<&'e Entry> {
    entries
        .binary_search_by(|e| e.rel.as_str().cmp(rel))
        .ok()
        .map(|i| &entries[i])
}

impl Sides {
    pub fn leaf_at(&self, rel: &str) -> Option<&Entry> {
        find(&self.leaf, rel)
    }
    pub fn home_at(&self, rel: &str) -> Option<&Entry> {
        find(&self.home, rel)
    }
}

/// What [`load`] found for a baseline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Loaded {
    Usable(Sides),
    /// Why the unit is decided whole.
    Unusable(String),
}

fn hex16(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .take(16)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// `state/baseline-files/<hash of rel>`.
fn dir(state_dir: &Path, rel: &str) -> PathBuf {
    state_dir.join("baseline-files").join(hex16(rel.as_bytes()))
}

/// The file `b`'s sidecar is in: a name no other baseline of the unit has.
fn file(state_dir: &Path, b: &Baseline) -> PathBuf {
    let key = serde_json::to_string(&(&b.rel, b.at, &b.leaf, &b.home)).unwrap_or_default();
    dir(state_dir, &b.rel).join(format!("{}.json", hex16(key.as_bytes())))
}

/// `b`'s sidecar, if there is a usable one.
pub fn load(state_dir: &Path, b: &Baseline) -> Loaded {
    let path = file(state_dir, b);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Loaded::Unusable("its baseline has no file manifests".into());
        }
        Err(e) => return Loaded::Unusable(format!("its file manifests are unreadable: {e}")),
    };
    let s: Stored = match serde_json::from_str(&text) {
        Ok(s) => s,
        Err(e) => return Loaded::Unusable(format!("its file manifests are unreadable: {e}")),
    };
    if s.version != SIDECAR_VERSION {
        return Loaded::Unusable(format!(
            "its file manifests are version {}, and this build reads {SIDECAR_VERSION}",
            s.version
        ));
    }
    if s.rel != b.rel || s.at != b.at || s.leaf != b.leaf || s.home != b.home {
        return Loaded::Unusable("its file manifests belong to another baseline".into());
    }
    let side = |own: Vec<Entry>| {
        let mut v: Vec<Entry> = s.common.iter().cloned().chain(own).collect();
        v.sort();
        v.dedup_by(|a, b| a.rel == b.rel);
        v
    };
    Loaded::Usable(Sides {
        leaf: side(s.leaf_own.clone()),
        home: side(s.home_own.clone()),
        unresolved: s.unresolved,
    })
}

/// Write `sides` as `b`'s sidecar, under its own name; the baseline is
/// written after it and the unit's others pruned after that.
pub fn write(state_dir: &Path, b: &Baseline, sides: &Sides) -> Result<()> {
    let (mut common, mut leaf_own, mut home_own) = (vec![], vec![], vec![]);
    for e in &sides.leaf {
        match find(&sides.home, &e.rel) {
            // Equal in every field: a link's mode one OS keeps and the other
            // does not is a difference (review R0-10).
            Some(h) if h == e => common.push(e.clone()),
            _ => leaf_own.push(e.clone()),
        }
    }
    for e in &sides.home {
        if find(&sides.leaf, &e.rel) != Some(e) {
            home_own.push(e.clone());
        }
    }
    common.sort();
    leaf_own.sort();
    home_own.sort();
    let s = Stored {
        version: SIDECAR_VERSION,
        rel: b.rel.clone(),
        at: b.at,
        leaf: b.leaf.clone(),
        home: b.home.clone(),
        common,
        leaf_own,
        home_own,
        unresolved: sides.unresolved.clone(),
    };
    let text = serde_json::to_string(&s)
        .map_err(|e| crate::Error::Config(format!("could not serialize file manifests: {e}")))?;
    crate::config::write_atomic(&file(state_dir, b), &text)
}

/// Remove every sidecar of `b`'s unit but `b`'s own.
pub fn prune(state_dir: &Path, b: &Baseline) -> Result<()> {
    let keep = file(state_dir, b);
    let entries = match std::fs::read_dir(dir(state_dir, &b.rel)) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    for item in entries {
        let path = item?.path();
        if path != keep {
            crate::native::backup::remove_tree(&path)?;
        }
    }
    Ok(())
}

/// Remove every sidecar of unit `rel`: its baseline is gone, or written
/// without one.
pub fn drop_all(state_dir: &Path, rel: &str) -> Result<()> {
    crate::native::backup::remove_tree(&dir(state_dir, rel))
}

#[cfg(test)]
#[path = "baseline_files_tests.rs"]
mod tests;
