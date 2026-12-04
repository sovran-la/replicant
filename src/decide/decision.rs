//! What the direction table decides for one unit ([`super::decide`]).

use super::{FileConflict, Take, UnservedReason};
use crate::marker::Direction;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "decision")]
pub enum Decision {
    Nothing {
        why: String,
    },
    Pull,
    Push,
    Conflict {
        why: String,
    },
    /// A conflict the person resolved by taking `take`'s copy whole: a
    /// push or a pull over what the other side changed ([`resolve`]).
    Resolved {
        take: Take,
    },
    /// Rerun an interrupted transfer in its original direction.
    Resume {
        direction: Direction,
    },
    /// Home holds another leaf's dead push of this path.
    Quarantined {
        by: String,
        since: u64,
    },
    /// Explicitly unsubscribed, and a baseline says this leaf has it,
    /// unchanged: the next sync deletes the leaf's copy (through guardrail 1).
    /// See [`decide_unserved`] for when it is not.
    Remove,
    /// Present at baseline, now empty on `host`, and unchanged on the other
    /// side. Never a plain pull or push: carrying it out removes the whole
    /// unit on the other side, so it needs explicit confirmation, and has no
    /// [`Decision::direction`].
    DeletedOn {
        host: String,
    },
    /// Home no longer serves this path, for a reason that is home's policy
    /// rather than this host's choice (a cap narrowed, an exclude added, a
    /// path dropped from fleet.toml), and nothing is marked over it. Never
    /// moves data and never blocks; `changed` means the leaf holds work
    /// since baseline that home will not accept (rendered red).
    Orphaned {
        reason: UnservedReason,
        #[serde(default)]
        changed: bool,
    },
    /// Home's fleet.toml has no root for this path: almost always a broken
    /// config on home, not a decision. Blocking.
    HomeRootMissing {
        why: String,
    },
    /// A loose unit both sides changed, decided file by file against its
    /// baseline's manifests (rev 25): a push half onto home and a pull
    /// half onto this leaf, either possibly empty. `resumed`: an
    /// interrupted one, decided again. `conflicts` are the files both sides
    /// changed differently, known once the dry run has read both sides;
    /// one without an answer blocks unless the person skipped it.
    PerFile {
        #[serde(default)]
        resumed: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        conflicts: Vec<FileConflict>,
    },
}

impl Decision {
    /// The direction a transfer would run, if any.
    pub fn direction(&self) -> Option<Direction> {
        match self {
            Decision::Pull => Some(Direction::Pull),
            Decision::Push => Some(Direction::Push),
            Decision::Resume { direction } => Some(*direction),
            Decision::Resolved { take } => Some(take.direction()),
            _ => None,
        }
    }

    /// Whether this unit needs a human: conflicts, quarantines, and deletions
    /// awaiting confirmation.
    pub fn is_blocking(&self) -> bool {
        matches!(
            self,
            Decision::Conflict { .. }
                | Decision::Quarantined { .. }
                | Decision::DeletedOn { .. }
                | Decision::HomeRootMissing { .. }
        ) || self.open_files() > 0
    }

    /// A per-file unit's file conflicts that have no answer.
    pub fn open_files(&self) -> usize {
        self.file_conflicts()
            .iter()
            .filter(|c| c.take.is_none())
            .count()
    }

    /// A per-file unit's file conflicts, answered or not; none for any other
    /// decision.
    pub fn file_conflicts(&self) -> &[FileConflict] {
        match self {
            Decision::PerFile { conflicts, .. } => conflicts,
            _ => &[],
        }
    }

    /// Whether applying the plan would do anything for this unit: a
    /// transfer, a deletion, or the bookkeeping `Nothing` rows carry (an
    /// `identical` or `both changed identically` unit records its baseline;
    /// a `both empty` one drops the stale baseline that named it). Only a
    /// unit the baseline already agrees about (`unchanged`), and one home
    /// does not serve, are settled. A plan with no unit to apply is not
    /// worth a question (the "Apply this plan?" over "nothing to do").
    pub fn applies(&self) -> bool {
        match self {
            Decision::Nothing { why } => why != "unchanged",
            Decision::Orphaned { .. } => false,
            _ => true,
        }
    }

    pub fn label(&self) -> String {
        match self {
            Decision::Nothing { why } => format!("nothing ({why})"),
            Decision::Pull => "pull".into(),
            Decision::Push => "push".into(),
            Decision::Conflict { why } => format!("conflict ({why})"),
            Decision::Resolved { take: Take::Leaf } => "push (resolved: this copy)".into(),
            Decision::Resolved { take: Take::Home } => "pull (resolved: home's copy)".into(),
            Decision::Resume { direction } => format!("resume {direction}"),
            Decision::Quarantined { by, .. } => format!("quarantined (dead push by {by})"),
            Decision::Remove => "remove (unsubscribed)".into(),
            Decision::DeletedOn { host } => format!("deleted on {host}"),
            Decision::Orphaned {
                reason,
                changed: false,
            } => format!("orphaned ({reason})"),
            Decision::Orphaned {
                reason,
                changed: true,
            } => format!("orphaned, changed ({reason})"),
            Decision::HomeRootMissing { .. } => "home root missing".into(),
            Decision::PerFile { resumed, conflicts } => {
                let head = match resumed {
                    true => "resume per file",
                    false => "per file",
                };
                match conflicts.len() {
                    0 => head.into(),
                    1 => format!("{head} (1 file conflict)"),
                    n => format!("{head} ({n} file conflicts)"),
                }
            }
        }
    }
}
