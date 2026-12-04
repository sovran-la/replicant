//! A file conflict's question (rev 25): each side's copy by size and mtime,
//! a directory as `directory`, a link by its target, a deleted one as
//! `deleted`; then the same three choices as a unit's.

use super::super::render::{Style, bytes};
use crate::native::manifest::{Entry, EntryKind};
use crate::plan::{Plan, PlannedUnit};
use std::fmt::Write as _;

pub fn question(p: &Plan, u: &PlannedUnit, path: &str, st: Style) -> String {
    let (me, home) = (p.me.as_str(), p.home.as_str());
    let w = me.len().max(home.len());
    let sides = (u.files.as_ref()).and_then(|f| f.sides.iter().find(|c| c.path == path));
    let mut s = String::new();
    let _ = writeln!(
        s,
        "{}",
        st.red(&format!(
            "File conflict: {}/{path} (both changed since baseline)",
            u.rel
        ))
    );
    let _ = writeln!(
        s,
        "  {home:<w$}  {}",
        side(sides.and_then(|c| c.home.as_ref()))
    );
    let _ = writeln!(
        s,
        "  {me:<w$}  {}",
        side(sides.and_then(|c| c.leaf.as_ref()))
    );
    super::choices(&mut s, me, home);
    s
}

/// One side's copy of a file conflict's path.
pub fn side(e: Option<&Entry>) -> String {
    let Some(e) = e else {
        return "deleted".into();
    };
    match e.kind {
        EntryKind::Dir => "directory".into(),
        EntryKind::Symlink => format!("link → {}", e.link.as_deref().unwrap_or("")),
        EntryKind::File => format!(
            "{}  {}",
            bytes(e.size),
            crate::timefmt::iso(u64::try_from(e.mtime_ns.max(0) / 1_000_000_000).unwrap_or(0))
        ),
    }
}

#[cfg(test)]
#[path = "sync_conflicts_files_tests.rs"]
mod tests;
