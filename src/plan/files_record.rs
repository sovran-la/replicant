//! The baseline a unit decided per file leaves (PLAN.md, "Loose units per
//! file", rev 25), path by path and side by side:
//!
//! - a path a half wrote: on its target, the entry there now, which must be
//!   what was sent (or a directory the receiver kept for what the unit does
//!   not sync, review R0-02); on its source, the entry it was sent as, so a
//!   source changed after it was sent reads as changed and goes next time;
//! - a path the sides hold with the same bytes (rev 25, owner decision
//!   2026-12-03): each side's entry as it was compared, so a change since
//!   reads as changed (and is not exact, below);
//! - a path the sides now hold alike: each side's entry now;
//! - any other (a skipped conflict, a path that moved while the sync ran):
//!   the old baseline's entries, so it reads as changed again.
//!
//! Its hashes are the ones taken after the halves only if every recorded
//! entry is what that side's manifest, read after the hashes, shows
//! (review R0-01): else no side's hash may stand for it, and both are
//! [`crate::baseline_files::UNRESOLVED`].

use crate::baseline_files::Sides;
use crate::native::manifest::{Entry, Manifest};
use crate::native::select::written;
use crate::native::{ChangeList, diff::same};
use std::collections::BTreeSet;

/// One half as it was carried out: its change list and the target it was to
/// make.
#[derive(Clone, Copy)]
pub(crate) struct Half<'a> {
    pub changes: &'a ChangeList,
    pub want: &'a Manifest,
}

/// What a unit's new baseline records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Recorded {
    pub sides: Sides,
    /// Every recorded entry is the side's entry now.
    pub exact: bool,
    /// Paths a half wrote that are not what it sent.
    pub missed: Vec<String>,
}

fn alike(a: Option<&Entry>, b: Option<&Entry>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => a.kind == b.kind && same(a, b),
        _ => false,
    }
}

/// Whether `now` on a half's target is what it sent: the same, or a
/// directory it was to delete that the receiver kept.
fn landed(want: Option<&Entry>, now: Option<&Entry>) -> bool {
    match (want, now) {
        (None, Some(n)) => n.is_dir(),
        (w, n) => alike(w, n),
    }
}

/// The new baseline's sides from the old one `base`, both sides as read
/// after the halves, and the halves carried out (none at plan time, to see
/// what would settle). `unresolved`: the skipped conflicts' paths. `same`:
/// the pairs settled by their bytes, (home's entry, this leaf's) as
/// compared, in path order.
pub(crate) fn record(
    base: &Sides,
    home: &Manifest,
    leaf: &Manifest,
    halves: Option<(Half<'_>, Half<'_>)>,
    unresolved: Vec<String>,
    same: &[(Entry, Entry)],
) -> Recorded {
    let (pushed, pulled) = match halves {
        Some((push, pull)) => (written(push.changes), written(pull.changes)),
        None => (BTreeSet::new(), BTreeSet::new()),
    };
    let mut paths: BTreeSet<&str> = BTreeSet::new();
    for e in base.home.iter().chain(&base.leaf) {
        paths.insert(&e.rel);
    }
    for e in home.entries.iter().chain(&leaf.entries) {
        paths.insert(&e.rel);
    }
    for p in pushed.iter().chain(&pulled) {
        paths.insert(p);
    }
    let mut out = Sides {
        unresolved,
        ..Sides::default()
    };
    let mut missed = Vec::new();
    for p in paths {
        let (h, l) = (home.get(p), leaf.get(p));
        let compared = same
            .binary_search_by(|(sh, _)| sh.rel.as_str().cmp(p))
            .ok()
            .map(|i| &same[i]);
        let (rh, rl) = match (halves, compared) {
            (Some((push, _)), _) if pushed.contains(p) => {
                let sent = push.want.get(p);
                if !landed(sent, h) {
                    missed.push(p.to_string());
                }
                (h, sent)
            }
            (Some((_, pull)), _) if pulled.contains(p) => {
                let sent = pull.want.get(p);
                if !landed(sent, l) {
                    missed.push(p.to_string());
                }
                (sent, l)
            }
            (_, Some((sh, sl))) => (Some(sh), Some(sl)),
            _ if alike(h, l) => (h, l),
            _ => (base.home_at(p), base.leaf_at(p)),
        };
        out.home.extend(rh.cloned());
        out.leaf.extend(rl.cloned());
    }
    out.home.sort();
    out.leaf.sort();
    let exact = out.home == home.entries && out.leaf == leaf.entries;
    Recorded {
        sides: out,
        exact,
        missed,
    }
}

#[cfg(test)]
#[path = "files_record_tests.rs"]
mod tests;
