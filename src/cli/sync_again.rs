//! What the plan of the person's answers shows before "Apply this plan?"
//! (brief D5; review EXA-04): the units the answers resolve, with what they
//! overwrite, and every other unit whose plan is not the one shown first,
//! so nothing is confirmed unseen, a deletion least of all.

use super::conflicts::Answers;
use super::render::{self, Style};
use crate::plan::{Plan, PlannedUnit};

/// The units of `again` to show: those `answers` resolve, then those whose
/// plan differs from `first`'s. Units that plan alike are not shown again.
pub(super) fn shown(
    first: &Plan,
    again: &Plan,
    answers: &Answers,
    verbose: bool,
    st: Style,
) -> String {
    let mut s = String::from("resolved:\n");
    let (taken, other): (Vec<_>, Vec<_>) = again.units.iter().partition(|u| answers.takes(&u.rel));
    for u in taken {
        s.push_str(&render::unit(again, u, verbose, st));
    }
    let changed: Vec<_> = other
        .into_iter()
        .filter(|u| differs(first, again, u))
        .collect();
    if !changed.is_empty() {
        s.push_str("changed since the plan above:\n");
    }
    for u in changed {
        s.push_str(&render::unit(again, u, verbose, st));
    }
    s
}

/// Whether `u` of `again` plans other than its unit in `first` did: what it
/// does, what refuses it, what it changes and deletes on either side.
fn differs(first: &Plan, again: &Plan, u: &PlannedUnit) -> bool {
    let view = |p: &Plan, u: &PlannedUnit| {
        (
            u.decision.clone(),
            u.refusals.clone(),
            u.diff.as_ref().map(|d| d.changes.clone()),
            u.files
                .as_ref()
                .map(|f| (f.push.changes.clone(), f.pull.changes.clone())),
            u.deletion_note(&p.me, &p.home),
        )
    };
    first
        .units
        .iter()
        .find(|w| w.rel == u.rel)
        .is_none_or(|w| view(first, w) != view(again, u))
}
