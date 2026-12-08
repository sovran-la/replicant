//! How a unit's transfer is built for its dry run: the excludes both sides'
//! walks apply, as the unit's subscription, the plan's repos and worktrees,
//! and both sides' git-ignored paths make them.

use super::PlannedUnit;
use super::xfer::Xfer;
use crate::Result;
use crate::daemon::wire::HomeSnapshot;
use crate::marker::Direction;
use crate::units::{self, SideUnit, SubSpec};
use crate::{exclude, paths};

/// What every unit's transfer of one plan is built from.
pub(super) struct Scope<'a> {
    pub snap: &'a HomeSnapshot,
    /// Both sides' repos.
    pub union: &'a [String],
    /// Both sides' worktrees.
    pub worktrees: &'a [String],
    /// Subscriptions home no longer serves.
    pub unserved: &'a [SubSpec],
}

impl Scope<'_> {
    /// Unit `p`'s transfer in `direction`: `l` and `h` its two sides,
    /// `removed` the leaf's copy a removal would delete.
    pub fn xfer(
        &self,
        p: &PlannedUnit,
        l: Option<&SideUnit>,
        h: Option<&SideUnit>,
        removed: Option<&SideUnit>,
        direction: Direction,
    ) -> Result<Xfer> {
        let remove = p.decision == crate::decide::Decision::Remove;
        // A unit home no longer serves keeps the excludes home reports
        // for it, so removing a loose unit spares the repos inside it.
        let spec = super::diff::spec_for(&self.snap.specs, &p.rel)
            .or_else(|| super::diff::spec_for(self.unserved, &p.rel));
        let excludes = match spec {
            Some(s) => units::excludes(s, &p.rel, p.kind, self.union, self.worktrees)?,
            None => exclude::Excludes::for_root(&[])?,
        };
        // Git-ignored paths on either side never move: the source's are
        // not sent, the target's are not deleted for being absent.
        let ignored: Vec<String> = l
            .into_iter()
            .chain(h)
            .chain(removed)
            .flat_map(|u| u.ignored.iter().cloned())
            .collect();
        let excludes = units::with_ignored(excludes, &ignored);
        let source = match direction {
            Direction::Pull => h,
            Direction::Push => l,
        };
        let is_file = l.is_some_and(|u| u.is_file)
            || h.is_some_and(|u| u.is_file)
            || (remove && p.leaf_path.is_file());
        let source_absent = remove || source.is_none_or(|u| u.state.is_empty());
        // A repo's pull settles index files that differ only as cache
        // against home's state, hashed on the leaf with the excludes
        // discovery used (rev 26).
        let settle = match (direction, p.kind, h, spec) {
            (Direction::Pull, units::UnitKind::Repo, Some(h), Some(s)) if !source_absent => {
                Some(crate::native::transfer::Settle {
                    home: h.state.clone(),
                    excludes: units::excludes(s, &p.rel, p.kind, self.union, &[])?,
                })
            }
            _ => None,
        };
        let within = |v: &[String]| -> Vec<String> {
            v.iter()
                .filter(|r| paths::is_within(r, &p.rel))
                .cloned()
                .collect()
        };
        Ok(Xfer {
            direction,
            rel: p.rel.clone(),
            kind: p.kind,
            leaf_path: p.leaf_path.clone(),
            is_file,
            source_absent,
            excludes,
            union: match p.kind {
                units::UnitKind::Loose => within(self.union),
                units::UnitKind::Repo => vec![],
            },
            worktrees: within(self.worktrees),
            ignored,
            backup: None,
            keep_only: vec![],
            named_in: None,
            settle,
        })
    }
}
