//! Would-be file conflicts settled by their bytes (rev 25, owner decision
//! 2026-12-03). The same bytes on both sides with different mtimes is
//! common (a checkout, a build, one download on both machines), and asking
//! about each is noise. So only where the table calls a path a file
//! conflict between two regular files of one size and mode, and the person
//! has neither answered nor skipped it, are both copies compared; equal
//! bytes settle it. Nothing else reads content.
//!
//! A dry run compares; apply carries its result (`carried`) instead of
//! reading again, and holds it only for a pair whose entries on both sides
//! are still the ones compared. A pair that is not becomes a file conflict
//! again, which the plan did not show, so nothing of the unit is written.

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
        Some(was) => cands
            .iter()
            .filter(|c| was.contains(c))
            .map(|(h, _)| h.rel.clone())
            .collect(),
        None => ops.same_bytes(x, cands),
    }
}

/// The file conflicts of unit `rel` the person skipped.
pub(crate) fn skipped(ops: &Ops<'_>, rel: &str) -> Vec<String> {
    let mine = ops.ctx.skip_files.iter().filter(|s| s.rel == rel);
    mine.map(|s| s.path.clone()).collect()
}

#[cfg(test)]
#[path = "diff_same_tests.rs"]
mod tests;
