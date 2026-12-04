//! A loose unit decided per file (PLAN.md, "Loose units per file", rev 25):
//! each path three ways, its baseline entry on each side against home's
//! and this leaf's entries now.
//!
//! ```text
//! home same,    leaf same       → nothing
//! home changed, leaf same       → home's goes over (pull)
//! home same,    leaf changed    → this leaf's goes over (push)
//! both changed, both gone       → nothing
//! both changed, the same now    → nothing
//! both changed, the same bytes  → nothing (two regular files, one size and mode)
//! both changed, one gone        → the modified copy is kept: it goes to the side that deleted it
//! both changed, differently     → file conflict
//! ```
//!
//! *Changed* compares a side only with its own baseline entry, every field
//! of it; *the same* across the sides is the transfer's comparison
//! ([`crate::native::diff::same`]). *The same bytes* is the one place
//! content is read (owner decision, 2026-12-03): a would-be conflict
//! between two regular files of one size and mode whose bytes the dry run
//! found equal ([`decide_files_with`]). Two tree rules keep it whole: a path
//! whose kind differs between the sides takes its subtree with it into a
//! conflict, and one whose kind change would replace a directory on the
//! other side is a conflict if that side added or modified anything under it
//! (review R0-9: a path gone on both is not a change under it). Directories
//! deleted under a kept path are kept by [`crate::native::select::desired`].

use super::Take;
use crate::baseline_files::Sides;
use crate::native::diff::same;
use crate::native::manifest::{Entry, Manifest};
use crate::paths::is_within;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// One true file conflict, and the person's answer to it if any.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileConflict {
    /// Relative to the unit.
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub take: Option<Take>,
}

/// What the table makes of a unit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileOutcome {
    /// Paths home is to end as this leaf has them (present or gone).
    pub push: BTreeSet<String>,
    /// Paths this leaf is to end as home has them.
    pub pull: BTreeSet<String>,
    /// File conflicts, in path order.
    pub conflicts: Vec<FileConflict>,
    /// Paths the modified-against-deleted row brings back to the side
    /// that deleted them: someone deleted them, and the plan says so.
    pub kept: Vec<String>,
    /// Would-be conflicts settled by their bytes: (home's entry, this
    /// leaf's entry) as they were compared, in path order. Nothing moves;
    /// the baseline records each side's entry.
    pub same: Vec<(Entry, Entry)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    Nothing,
    Push,
    Pull,
    Conflict,
}

/// The same across the sides: one kind, and what the transfer compares.
fn alike(a: Option<&Entry>, b: Option<&Entry>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => a.kind == b.kind && same(a, b),
        _ => false,
    }
}

/// Both sides hold `p` as a regular file of one size and mode: the only
/// would-be conflict whose bytes are worth comparing.
pub fn comparable(h: Option<&Entry>, l: Option<&Entry>) -> bool {
    use crate::native::manifest::EntryKind::File;
    matches!((h, l), (Some(h), Some(l))
        if h.kind == File && l.kind == File && h.size == l.size && h.mode == l.mode)
}

/// Decide every path of a unit. `answers`: the person's take per conflict
/// path (a conflict not named is left as it is).
pub fn decide_files(
    base: &Sides,
    home: &Manifest,
    leaf: &Manifest,
    answers: &[(String, Take)],
) -> FileOutcome {
    decide_files_with(base, home, leaf, answers, &BTreeSet::new())
}

/// [`decide_files`], `same` naming the paths whose bytes were found equal on
/// both sides. Such a path settles only where the table would otherwise
/// call it a file conflict between two [`comparable`] files.
pub fn decide_files_with(
    base: &Sides,
    home: &Manifest,
    leaf: &Manifest,
    answers: &[(String, Take)],
    same: &BTreeSet<String>,
) -> FileOutcome {
    let mut paths: BTreeSet<&str> = BTreeSet::new();
    for e in base.leaf.iter().chain(&base.home) {
        paths.insert(&e.rel);
    }
    for e in home.entries.iter().chain(&leaf.entries) {
        paths.insert(&e.rel);
    }
    let at = |p: &str| (base.home_at(p), base.leaf_at(p), home.get(p), leaf.get(p));
    let changed_under = |root: &str, home_side: bool| {
        paths.iter().any(|q| {
            if *q == root || !is_within(q, root) {
                return false;
            }
            let (bh, bl, h, l) = at(q);
            match home_side {
                true => h.is_some() && h != bh,
                false => l.is_some() && l != bl,
            }
        })
    };
    let mut out = FileOutcome::default();
    // Roots of conflicts that take their whole subtree.
    let mut whole: Vec<String> = Vec::new();
    for p in paths.iter().copied() {
        if whole.iter().any(|w| is_within(p, w)) {
            continue;
        }
        let (bh, bl, h, l) = at(p);
        let (hc, lc) = (h != bh, l != bl);
        let mut row = match (hc, lc) {
            (false, false) => Row::Nothing,
            (true, false) => Row::Pull,
            (false, true) => Row::Push,
            (true, true) if alike(h, l) => Row::Nothing,
            (true, true) if same.contains(p) && comparable(h, l) => {
                if let (Some(h), Some(l)) = (h, l) {
                    out.same.push((h.clone(), l.clone()));
                }
                Row::Nothing
            }
            (true, true) => match (h, l) {
                (None, Some(_)) => {
                    out.kept.push(p.to_string());
                    Row::Push
                }
                (Some(_), None) => {
                    out.kept.push(p.to_string());
                    Row::Pull
                }
                _ => Row::Conflict,
            },
        };
        let dir = |e: Option<&Entry>| e.is_some_and(Entry::is_dir);
        let present_non_dir = |e: Option<&Entry>| e.is_some_and(|e| !e.is_dir());
        // A directory replaced by a file or link on the other side takes
        // whatever that side added or modified under it.
        let replaces_dir = match row {
            Row::Push => dir(h) && present_non_dir(l) && changed_under(p, true),
            Row::Pull => dir(l) && present_non_dir(h) && changed_under(p, false),
            _ => false,
        };
        if replaces_dir {
            // Only the modified-against-deleted row keeps a path, and it
            // has one side absent; a replaced directory has both present
            // (review EXA-03).
            debug_assert!(!out.kept.iter().any(|k| k == p), "{p} kept");
            row = Row::Conflict;
        }
        if row == Row::Conflict {
            let kinds_differ = matches!((h, l), (Some(h), Some(l)) if h.kind != l.kind);
            let subtree = replaces_dir || kinds_differ;
            if subtree {
                whole.push(p.to_string());
            }
            let take = answers.iter().find(|(a, _)| a == p).map(|(_, t)| *t);
            out.conflicts.push(FileConflict {
                path: p.to_string(),
                take,
            });
            let half = match take {
                Some(Take::Leaf) => &mut out.push,
                Some(Take::Home) => &mut out.pull,
                None => continue,
            };
            half.insert(p.to_string());
            if subtree {
                for q in paths.iter().filter(|q| is_within(q, p)) {
                    half.insert(q.to_string());
                }
            }
            continue;
        }
        match row {
            Row::Push => {
                out.push.insert(p.to_string());
            }
            Row::Pull => {
                out.pull.insert(p.to_string());
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
#[path = "per_file_tests.rs"]
pub(crate) mod tests;
