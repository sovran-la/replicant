//! The dry run of a loose unit decided per file (PLAN.md, "Loose units per
//! file", rev 25): both sides read through the unit's excludes, every path
//! decided against the baseline's manifests, and the two halves (a push
//! onto home, a pull onto this leaf) diffed as any transfer is. The
//! guardrails hold per half: 3, 4 and 5 as for a push or a pull, 6 on a
//! resumed unit's pull half. Guardrail 1 has nothing to hold: the repos
//! inside a loose unit are units of their own, which neither half lists.

use super::diff::{changed_since, summarize};
use super::diff_same;
use super::diff_xfer::Scope;
use super::files_record::record;
use super::xfer::{Ops, PlannedXfer, Xfer};
use super::{ConflictSides, FilePlan, PlannedUnit, leaf_case_insensitive};
use crate::baseline::Baseline;
use crate::baseline_files::{self, Loaded, Sides};
use crate::decide::{Decision, FileOutcome, Take, decide_files, decide_files_with};
use crate::guard;
use crate::marker::{Direction, Marker};
use crate::native::manifest::{Entry, Manifest};
use crate::native::select::{desired, half};
use crate::native::transfer::{Diffed, skipped_notes};
use crate::units::SideUnit;
use crate::{Error, Result};

/// What apply keeps of a per-file unit's dry run: each half's transfer and
/// the target it saw.
#[derive(Debug, Clone)]
pub(crate) struct PlannedFiles {
    pub push: PlannedXfer,
    pub pull: PlannedXfer,
    /// The pairs the dry run found the same bytes ([`super::diff_same`]):
    /// apply holds them, unread, while both entries are as compared.
    pub same: Vec<(Entry, Entry)>,
}

/// A per-file unit read and decided.
pub(crate) struct Decided {
    pub base: Sides,
    pub home: Manifest,
    pub leaf: Manifest,
    pub out: FileOutcome,
    pub want_home: Manifest,
    pub want_leaf: Manifest,
    pub push: Diffed,
    pub pull: Diffed,
}

impl Decided {
    /// The skipped conflicts, should the unit be applied: every one without
    /// an answer.
    pub fn open(&self) -> Vec<String> {
        let open = self.out.conflicts.iter().filter(|c| c.take.is_none());
        open.map(|c| c.path.clone()).collect()
    }

    /// The paths whose copy on this leaf the person chose to replace with
    /// home's: kept in the leaf's backup.
    pub fn taken_home(&self) -> Vec<String> {
        let taken = self.out.conflicts.iter();
        let home = taken.filter(|c| c.take == Some(Take::Home));
        home.map(|c| c.path.clone()).collect()
    }
}

/// The baseline's manifests for `rel`, which decided it per file.
pub(crate) fn base_of(state_dir: &std::path::Path, b: Option<&Baseline>) -> Result<Sides> {
    let b = b.ok_or_else(|| Error::Transfer("its baseline is gone".into()))?;
    match baseline_files::load(state_dir, b) {
        Loaded::Usable(s) => Ok(s),
        Loaded::Unusable(why) => Err(Error::Transfer(format!(
            "{}: decided per file, but {why}",
            b.rel
        ))),
    }
}

/// The person's take per file conflict of unit `rel`.
pub(crate) fn answers(ops: &Ops<'_>, rel: &str) -> Vec<(String, Take)> {
    let mine = ops.ctx.resolve.iter().filter(|r| r.rel == rel);
    mine.filter_map(|r| r.path.clone().map(|p| (p, r.take)))
        .collect()
}

/// Read both sides of `x`'s unit (a push: leaf source, home target) and
/// decide every path against `base`. Would-be conflicts between files of
/// one size and mode are compared by content, or, with `carried`, held to
/// what an earlier plan of this sync compared ([`super::diff_same`]).
pub(crate) fn decide(
    ops: &Ops<'_>,
    x: &Xfer,
    base: Sides,
    answers: &[(String, Take)],
    carried: Option<&[(Entry, Entry)]>,
) -> Result<Decided> {
    let (leaf, home) = ops.manifests(x)?;
    let mut out = decide_files(&base, &home, &leaf, answers);
    let skipped = diff_same::skipped(ops, &x.rel);
    let cands = diff_same::candidates(&out, &home, &leaf, &skipped);
    let same = diff_same::same(ops, x, &cands, carried);
    if !same.is_empty() {
        out = decide_files_with(&base, &home, &leaf, answers, &same);
    }
    let want_home = desired(&home, &leaf, &out.push);
    let want_leaf = desired(&leaf, &home, &out.pull);
    let notes = skipped_notes(&leaf, &home);
    let push = half(home.clone(), &want_home, notes.clone());
    let pull = half(leaf.clone(), &want_leaf, notes);
    Ok(Decided {
        base,
        home,
        leaf,
        out,
        want_home,
        want_leaf,
        push,
        pull,
    })
}

/// A directory loose unit that applying would adopt: both sides hold it, and
/// the table says nothing is to move.
fn adoptable(p: &PlannedUnit, l: Option<&SideUnit>, h: Option<&SideUnit>) -> bool {
    let dir = |u: Option<&SideUnit>| u.is_some_and(|u| !u.is_file && !u.state.is_empty());
    p.kind == crate::units::UnitKind::Loose
        && matches!(&p.decision, Decision::Nothing { why } if why != "unchanged")
        && dir(l)
        && dir(h)
}

/// The dry run of every unit decided per file in `planned`, index-aligned,
/// and the transfer of each loose unit applying would adopt.
pub(super) fn run(
    ops: &Ops<'_>,
    scope: &Scope<'_>,
    leaf_units: &[SideUnit],
    planned: &mut [PlannedUnit],
    leaf_markers: &[Marker],
    (sub_rels, excepts): (&[String], &[String]),
    baselines: &[Baseline],
) -> Result<Vec<Option<PlannedFiles>>> {
    let mut out = vec![None; planned.len()];
    for (i, p) in planned.iter_mut().enumerate() {
        let l = leaf_units
            .iter()
            .find(|u| u.rel == p.rel && u.kind == p.kind);
        let h = scope
            .snap
            .units
            .iter()
            .find(|u| u.rel == p.rel && u.kind == p.kind);
        // Only a unit decided per file, and a directory loose unit both
        // sides agree about, need the transfer (review R1A-08).
        let adopt = adoptable(p, l, h);
        if !adopt && !matches!(p.decision, Decision::PerFile { .. }) {
            continue;
        }
        let x = scope.xfer(p, l, h, None, Direction::Push)?;
        // The adopted one is adopted with its manifests, read when it is
        // (rev 25).
        if adopt {
            let seen = PlannedXfer {
                xfer: x,
                target: Manifest::default(),
            };
            out[i] = Some(PlannedFiles {
                push: seen.clone(),
                pull: seen,
                same: vec![],
            });
            continue;
        }
        let Decision::PerFile { resumed, .. } = p.decision else {
            continue;
        };
        let base = base_of(ops.ctx.state_dir, baselines.iter().find(|b| b.rel == p.rel))?;
        let carried = diff_same::confirmed(ops, &p.rel);
        let d = decide(ops, &x, base, &answers(ops, &p.rel), carried.as_deref())?;
        let settled =
            record(&d.base, &d.home, &d.leaf, None, d.open(), &d.out.same).sides != d.base;
        let files = FilePlan {
            push: summarize(&d.push.itemized),
            pull: summarize(&d.pull.itemized),
            sides: d
                .out
                .conflicts
                .iter()
                .map(|c| ConflictSides {
                    path: c.path.clone(),
                    home: d.home.get(&c.path).cloned(),
                    leaf: d.leaf.get(&c.path).cloned(),
                })
                .collect(),
            kept: d.out.kept.clone(),
            settles: false,
            same: d.out.same.clone(),
        };
        let settles = files.moves() || resumed || settled;
        let mut refusals = Vec::new();
        refusals.extend(guard::bounds(&p.rel, sub_rels, excepts, None));
        for (half, source, direction) in
            [(&d.push, l, Direction::Push), (&d.pull, h, Direction::Pull)]
        {
            if half.changes.is_empty() {
                continue;
            }
            refusals.extend(guard::diff_bounds(&p.rel, &half.itemized));
            refusals.extend(source.and_then(guard::source_mid_write));
            if let Some(h) = h {
                refusals.extend(guard::case_collision(h, direction, leaf_case_insensitive()));
            }
        }
        // Guardrail 6: a resumed unit's pull half replaces or deletes what
        // the leaf may have written since it was interrupted; the files the
        // person took home's copy of are kept in a backup instead, beside
        // any copy the run kept earlier; one the backup cannot keep stops
        // the unit before it is replaced (review E2B-01).
        if let Some(m) = leaf_markers.iter().find(|m| m.rel == p.rel && m.per_file) {
            let taken = d.taken_home();
            let late: Vec<String> = changed_since(p, false, &d.pull.itemized, m.started_at)
                .into_iter()
                .filter(|q| !taken.iter().any(|t| crate::paths::is_within(q, t)))
                .collect();
            refusals.extend(guard::changed_since_interrupted(&p.rel, m.started_at, late));
        }
        p.decision = Decision::PerFile {
            resumed,
            conflicts: d.out.conflicts.clone(),
        };
        p.refusals = refusals;
        p.files = Some(FilePlan { settles, ..files });
        let pull_x = Xfer {
            direction: Direction::Pull,
            source_absent: h.is_none_or(|u| u.state.is_empty()),
            ..x.clone()
        };
        out[i] = Some(PlannedFiles {
            push: PlannedXfer {
                xfer: x,
                target: d.home,
            },
            pull: PlannedXfer {
                xfer: pull_x,
                target: d.leaf,
            },
            same: d.out.same,
        });
    }
    Ok(out)
}
