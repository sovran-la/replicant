//! Where a per-file unit stops: why a half did not finish, and what home is
//! told about the halves that ran.

use super::super::Done;
use crate::daemon::wire::HomeRequest;
use crate::marker::Direction;
use crate::plan::PlannedUnit;
use crate::plan::apply::Outcome;
use crate::plan::lease::Watch;
use crate::plan::xfer::{Applied, Ops};

/// Why a half did not finish, as the whole transfer says it.
pub(super) fn why(a: &Applied, watch: &Watch) -> String {
    match (a.stopped, watch.abort().why()) {
        (true, Some(w)) => format!("{w}; transfer stopped"),
        (true, None) => "lease lost; transfer stopped".to_string(),
        _ => a.why(),
    }
}

/// The unit stops here, both markers kept. A push half that ran is
/// journaled first, so home records its run, and rollback knows what it
/// created, even when it is the pull half that failed (review R0-07).
/// `journaled`: home took every line it was sent, and was sent one (review
/// R1B-03).
pub(super) fn interrupted(
    ops: &Ops<'_>,
    u: &PlannedUnit,
    why: &str,
    push: Option<&[String]>,
    pull: Option<&[String]>,
) -> Done {
    let (mut sent, mut journaled) = (false, true);
    for (direction, changes) in [(Direction::Push, push), (Direction::Pull, pull)] {
        let Some(changes) = changes else { continue };
        sent = true;
        journaled &= ops
            .link
            .call(HomeRequest::Interrupted {
                rel: u.rel.clone(),
                direction,
                why: why.to_string(),
                changes: changes.to_vec(),
            })
            .is_ok();
    }
    Done::Stopped(Outcome::Interrupted {
        rel: u.rel.clone(),
        why: why.to_string(),
        journaled: sent && journaled,
    })
}
