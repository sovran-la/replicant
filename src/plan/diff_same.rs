//! Would-be file conflicts settled by their bytes (rev 25, owner decision
//! 2026-12-03). The same bytes on both sides with different mtimes is
//! common (a checkout, a build, one download on both machines), and asking
//! about each is noise. So only where the table calls a path a file
//! conflict between two regular files of one size and mode, and the person
//! has neither answered nor skipped it, are both copies compared; equal
//! bytes settle it. Nothing else reads content.
//!
//! The terminal's first dry run (or `--yes`'s one plan) compares. Every
//! plan after it in that sync carries its result (`carried`) instead of
//! reading again: a dry run planning the person's answers and the sync's
//! own plan ([`confirmed`]), then apply (the plan's pairs). Each holds a
//! pair only while its entries on both sides are still the ones compared
//! ([`held`]). A pair that is not becomes a file conflict again, which the
//! plan the person confirmed did not show, so nothing of it is written.

use super::xfer::{Ops, Xfer};
use crate::decide::{FileOutcome, comparable};
use crate::native::manifest::{Entry, Manifest};
use crate::native::transfer::COMPARE_BYTES;
use std::collections::BTreeSet;

/// The open file conflicts of `out` worth comparing, (home's entry, this
/// leaf's), in path order, within [`COMPARE_BYTES`]: not answered, not in
/// `skipped`, and [`comparable`].
pub(crate) fn candidates(
    out: &FileOutcome,
    home: &Manifest,
    leaf: &Manifest,
    skipped: &[String],
) -> Vec<(Entry, Entry)> {
    let mut budget = COMPARE_BYTES;
    let mut v = Vec::new();
    for c in out.conflicts.iter().filter(|c| c.take.is_none()) {
        let (h, l) = (home.get(&c.path), leaf.get(&c.path));
        if skipped.contains(&c.path) || !comparable(h, l) {
            continue;
        }
        let (Some(h), Some(l)) = (h, l) else { continue };
        if h.size > budget {
            continue;
        }
        budget -= h.size;
        v.push((h.clone(), l.clone()));
    }
    v
}

/// Which of `cands` hold the same bytes: compared over `x`'s unit, or, with
/// `carried` (what the plan compared), those still exactly as compared.
pub(crate) fn same(
    ops: &Ops<'_>,
    x: &Xfer,
    cands: &[(Entry, Entry)],
    carried: Option<&[(Entry, Entry)]>,
) -> BTreeSet<String> {
    match carried {
        Some(was) => held(cands, was),
        None => ops.same_bytes(x, cands),
    }
}

/// The paths of `cands` still exactly as compared: both entries, home's and
/// this leaf's, equal to a pair of `was`. A side that changed since, by so
/// much as its mtime, is not held, so its change is never recorded as
/// synced (review R3-03).
pub(crate) fn held(cands: &[(Entry, Entry)], was: &[(Entry, Entry)]) -> BTreeSet<String> {
    let still = cands.iter().filter(|c| was.contains(c));
    still.map(|(h, _)| h.rel.clone()).collect()
}

/// What the plan the person confirmed found the same bytes in unit `rel`,
/// for this plan to hold instead of comparing (review R3-02); `None` when
/// this plan compares.
pub(crate) fn confirmed(ops: &Ops<'_>, rel: &str) -> Option<Vec<(Entry, Entry)>> {
    let mine = ops.ctx.same?.iter().filter(|s| s.rel == rel);
    Some(mine.map(|s| (s.home.clone(), s.leaf.clone())).collect())
}

/// The file conflicts of unit `rel` the person skipped.
pub(crate) fn skipped(ops: &Ops<'_>, rel: &str) -> Vec<String> {
    let mine = ops.ctx.skip_files.iter().filter(|s| s.rel == rel);
    mine.map(|s| s.path.clone()).collect()
}

#[cfg(test)]
#[path = "diff_same_tests.rs"]
mod tests;
