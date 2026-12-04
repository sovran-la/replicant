//! The direction table, per unit. PLAN.md, "One command":
//!
//! ```text
//! no baseline, target empty   → pull (or push, whichever side has content)
//! no baseline, both populated → conflict; `--adopt home|leaf` is the bulk answer
//! home same,    leaf same     → nothing to do
//! home changed, leaf same     → pull
//! home same,    leaf changed  → push
//! both changed                → conflict
//! own marker for exactly this unit → resume that direction (review A1:
//!                                    one above or below it is ignored)
//! ```
//!
//! And, from PLAN rev 5 (review F4):
//!
//! ```text
//! unit vanished on one side since baseline → "deleted on X"; never a plain
//!                                            pull/push, explicit confirmation
//! ```
//!
//! "Vanished" is narrow: Present at baseline, Empty now, and the other side
//! unchanged and still populated. A unit that vanished on one side and changed
//! on the other is still a conflict. Everything becoming Empty is far more
//! often a renamed directory or an unmounted volume than a real delete, and
//! as an ordinary change it would plan a whole-unit delete.
//!
//! And, for a baseline home no longer serves (review F5, [`decide_unserved`]):
//!
//! ```text
//! marker over it            → conflict naming the interrupted sync (blocking)
//! unsubscribed, leaf same    → remove from the leaf
//! unsubscribed, leaf changed → conflict: push first, or unsubscribe --force
//! root missing on home       → home root missing (blocking: fix fleet.toml)
//! cap narrowed, excluded,
//!   or not served            → orphaned: never deleted, never blocking;
//!                              red when the leaf changed since baseline
//! ```
//!
//! Plus three rows the plan implies but does not tabulate:
//!
//! - **both empty, no baseline** → nothing (there is nothing to move);
//! - **no baseline, both populated, identical hashes** → nothing. Calling two
//!   byte-identical trees a conflict would make every path of the Syncthing
//!   cutover a prompt; v0.2 adopts the shared state as the first baseline;
//! - **home marker from another leaf** → quarantined (PLAN.md, "Interrupted
//!   sync": pulls of that path by any other leaf are refused).
//!
//! After the table, a push of this host's that home rolled back holds its
//! unit as a conflict wherever the table would write the leaf, until the
//! host passes `--accept-rollback` (review A2, [`hold_rolled_back`]).
//!
//! Marker rows come first: an interrupted sync of exactly this unit is never
//! a conflict, unless its source vanished since (resuming would then delete
//! the unit, which needs a confirmation the marker does not carry).

use crate::baseline::Baseline;
use crate::marker::Marker;
use crate::state::UnitState;

mod decision;
pub mod per_file;
mod resolve;
mod rollback;
mod unserved;
pub use decision::Decision;
pub use per_file::{FileConflict, FileOutcome, comparable, decide_files, decide_files_with};
pub use resolve::{Resolution, Resolvable, Take, resolvable};
pub use rollback::{Held, RolledBackPush, hold_rolled_back};
pub use unserved::{UnservedInputs, UnservedReason, decide_unserved, files_here};

/// What one unit's decision depends on.
#[derive(Debug, Clone, Copy)]
pub struct Inputs<'a> {
    /// The unit's path.
    pub rel: &'a str,
    /// This leaf's fleet name.
    pub me: &'a str,
    /// Home's fleet name.
    pub home_name: &'a str,
    pub leaf: &'a UnitState,
    pub home: &'a UnitState,
    pub baseline: Option<&'a Baseline>,
    /// A marker on this leaf (a dead pull). Only one for exactly `rel`
    /// counts.
    pub leaf_marker: Option<&'a Marker>,
    /// A marker on home (a dead push): another host's covering the unit
    /// quarantines it; this host's own counts only for exactly `rel`.
    pub home_marker: Option<&'a Marker>,
    /// A directory loose unit whose baseline has usable file manifests
    /// (rev 25): both changed, it is decided per file.
    pub per_file: bool,
}

pub fn decide(i: Inputs<'_>) -> Decision {
    if let Some(m) = i.home_marker.filter(|m| m.host != i.me) {
        return Decision::Quarantined {
            by: m.host.clone(),
            since: m.started_at,
        };
    }
    // This leaf's own marker (a dead pull here, or its dead push on home)
    // resumes exactly its own unit (review A1). One above or below it (a
    // loose unit holding a marked repo, or a repo inside a marked loose unit)
    // says nothing about this unit's direction: resuming it would pull
    // home's copy over work only the leaf has. Such a unit is decided by the
    // table below; the loose transfer already leaves the repos inside it
    // alone, so neither unit's resume needs the other's marker.
    let leaf_own = i.leaf_marker.filter(|m| m.rel == i.rel);
    let home_own = i.home_marker.filter(|m| m.rel == i.rel);
    // A per-file sync of this unit was interrupted (rev 25): only this
    // leaf's per-file marker says so (review R0-11), and it is decided per
    // file again, never rerun whole in either direction.
    if leaf_own.is_some_and(|m| m.per_file) {
        return resume_per_file(&i);
    }
    // A marker is resumed, never read as a conflict, unless the source it
    // was copying from has since vanished: rerunning it now would be a
    // whole-unit delete nobody confirmed (review F4).
    for (m, source) in [(leaf_own, i.home), (home_own, i.leaf)] {
        let Some(m) = m else { continue };
        if source.is_empty() && !m.source_state.is_empty() {
            return Decision::Conflict {
                why: format!(
                    "an interrupted {} by {} is marked here, and its source has vanished \
                     since; restore it, or roll the sync back",
                    m.direction, m.host
                ),
            };
        }
        return Decision::Resume {
            direction: m.direction,
        };
    }

    let Some(b) = i.baseline else {
        return match (i.leaf.is_empty(), i.home.is_empty()) {
            (true, true) => Decision::Nothing {
                why: "both empty".into(),
            },
            (true, false) => Decision::Pull,
            (false, true) => Decision::Push,
            (false, false) if i.leaf == i.home => Decision::Nothing {
                why: "identical".into(),
            },
            (false, false) => Decision::Conflict {
                why: "no baseline, both populated".into(),
            },
        };
    };

    let home_changed = *i.home != b.home;
    let leaf_changed = *i.leaf != b.leaf;
    match (home_changed, leaf_changed) {
        (false, false) => Decision::Nothing {
            why: "unchanged".into(),
        },
        // Changed means it was Present at baseline; the other side still
        // holds it. Carved out of the pull and push rows (review F4).
        (true, false) if i.home.is_empty() && !i.leaf.is_empty() => Decision::DeletedOn {
            host: i.home_name.into(),
        },
        (false, true) if i.leaf.is_empty() && !i.home.is_empty() => {
            Decision::DeletedOn { host: i.me.into() }
        }
        (true, false) => Decision::Pull,
        (false, true) => Decision::Push,
        (true, true) if i.leaf == i.home => Decision::Nothing {
            why: "both changed identically".into(),
        },
        (true, true) if i.per_file && !i.leaf.is_empty() && !i.home.is_empty() => {
            Decision::PerFile {
                resumed: false,
                conflicts: vec![],
            }
        }
        (true, true) => Decision::Conflict {
            why: "both changed since baseline".into(),
        },
    }
}

/// An interrupted per-file sync of this unit: decided per file again, unless
/// that cannot be (a side now empty, or its baseline's manifests gone),
/// which is a conflict; the second the person may answer by taking one
/// side's copy whole.
fn resume_per_file(i: &Inputs<'_>) -> Decision {
    if i.leaf.is_empty() || i.home.is_empty() {
        return Decision::Conflict {
            why: "an interrupted per-file sync is marked here, and one side is empty since; \
                  restore it, or roll the sync back"
                .into(),
        };
    }
    if !i.per_file {
        return Decision::Conflict {
            why: "an interrupted per-file sync is marked here, and its baseline has no usable \
                  file manifests"
                .into(),
        };
    }
    Decision::PerFile {
        resumed: true,
        conflicts: vec![],
    }
}

#[cfg(test)]
#[path = "decide_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "decide_unserved_tests.rs"]
mod unserved_tests;

#[cfg(test)]
#[path = "decide_resume_tests.rs"]
mod resume_tests;

#[cfg(test)]
#[path = "decide_per_file_tests.rs"]
mod per_file_tests;
