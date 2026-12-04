//! What stops `sync` before it asks to apply, and whether there is
//! anything to apply at all.

use super::conflicts::Answers;
use crate::decide::Decision;
use crate::guard::Guard;
use crate::plan::apply::confirms;
use crate::plan::{Plan, PlannedUnit};

/// Whether anything but a deletion awaiting confirmation, or a conflict
/// still to be asked about, needs a human. A resume's guardrail 6 is waived
/// by a `--confirm-delete` naming its unit; a conflict the person may
/// resolve, a unit's or a file's (rev 25), blocks only where nobody can be
/// asked (`unasked`), and not once they skipped it (`skipped`).
pub fn blockers(
    p: &Plan,
    confirm: &[String],
    home_dir: &std::path::Path,
    skipped: &Answers,
    unasked: bool,
) -> bool {
    !p.refused.is_empty()
        || p.units.iter().any(|u| {
            let confirmed = confirm.iter().any(|c| confirms(c, u, home_dir));
            let asked = u.resolvable && (!unasked || skipped.skip.contains(&u.rel));
            u.refusals
                .iter()
                .any(|r| !(confirmed && r.guard == Guard::ChangedSinceInterrupted))
                || match &u.decision {
                    Decision::DeletedOn { .. } => false,
                    Decision::Conflict { .. } => !asked,
                    Decision::PerFile { .. } => unasked && open_file(u, skipped),
                    d => d.is_blocking(),
                }
        })
}

/// Whether `u` has a file conflict with no answer that was not skipped.
fn open_file(u: &PlannedUnit, skipped: &Answers) -> bool {
    u.decision.file_conflicts().iter().any(|c| {
        c.take.is_none()
            && !skipped
                .skip_files
                .iter()
                .any(|f| f.rel == u.rel && f.path == c.path)
    })
}

/// Whether applying `p` would do anything but leave the skipped conflicts.
/// A unit decided per file applies when its plan says it writes anything.
pub fn applies(p: &Plan, skip: &[String]) -> bool {
    !p.refused.is_empty()
        || p.units.iter().any(|u| {
            u.decision.applies()
                && !skip.contains(&u.rel)
                && u.files.as_ref().is_none_or(|f| f.settles)
        })
}
