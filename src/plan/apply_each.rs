//! Apply's loop: every unit of the plan in order, each announced as it
//! starts and as it ends ([`Progress`]), stopping at the first that does not
//! finish. Once the abort is raised (the lease lost, the CLI gone), the
//! running transfer is stopped and no later unit begins; a unit it is raised
//! for before its marker (as it is announced) writes nothing at all.

use super::super::{AppliedUnit, Outcome, Progress, ProgressEvent, Stash, UnitOutcome};
use super::plan_step::{Step, step};
use super::{Done, adopt, failed, files, transfer};
use crate::baseline::{self, Baseline};
use crate::marker::Direction;
use crate::plan::lease::Watch;
use crate::plan::xfer::Ops;
use crate::plan::{HomeLink, LeafCtx, Planned, PlannedUnit, ms};
use std::sync::Mutex;
use std::time::Instant;

/// Apply every unit of the plan in order, stopping at the first that does
/// not finish. Records each finished unit in `stash` as it goes.
pub(in crate::plan) fn apply_all(
    link: &dyn HomeLink,
    ctx: LeafCtx<'_>,
    watch: &Watch,
    p: &Planned<'_>,
    stash: &Mutex<Stash>,
    progress: &Progress<'_>,
) -> Outcome {
    // What each unit will do, first, so the count is known before the first
    // starts. A baseline that cannot be read fails its unit when it is
    // reached, as before: the units ahead of it still go.
    let store = baseline::store(ctx.state_dir);
    let mut work = Vec::new();
    for (i, u) in p.plan.units.iter().enumerate() {
        match store.get::<Baseline>(&u.rel) {
            Ok(b) => match step(
                ctx,
                u,
                p.transfers[i].as_ref(),
                p.files[i].as_ref(),
                b.as_ref(),
            ) {
                Step::Skip => {}
                s => work.push((u, Ok(s))),
            },
            Err(e) => work.push((u, Err(e))),
        }
    }
    let total = work.len();
    for (n, (u, s)) in work.into_iter().enumerate() {
        if watch.abort().raised() {
            return stopped_before(u, watch);
        }
        let s = match s {
            Ok(s) => s,
            Err(e) => return failed(u, e),
        };
        let (action, direction) = match &s {
            Step::Transfer { t, action, .. } => (*action, Some(t.xfer.direction)),
            Step::Adopt(_) => ("adopt", None),
            Step::Forget => ("forget", None),
            Step::Files { .. } => ("per file", None),
            Step::Skip => unreachable!("skipped units are not in the work"),
        };
        progress.emit(ProgressEvent::UnitStarted {
            rel: u.rel.clone(),
            action: action.into(),
            direction,
            index: n + 1,
            total,
        });
        let started = Instant::now();
        // The announcement blocks while the CLI does not read (suspended,
        // its terminal paused) and raises the abort if the CLI is gone: an
        // abort raised meanwhile stops this unit before any of it is written.
        let ops = Ops::new(link, ctx, watch.id(), watch.abort(), p.streams);
        let r = match s {
            _ if watch.abort().raised() => Ok(Done::Stopped(stopped_before(u, watch))),
            Step::Adopt(f) => files::adopted(&ops, f)
                .and_then(|sides| adopt(link, ctx, watch, u, false, sides.as_ref()))
                .map(Done::Ran),
            Step::Forget => adopt(link, ctx, watch, u, true, None).map(Done::Ran),
            Step::Files { f, resumed } => files::apply(&ops, watch, p, u, f, resumed, started),
            Step::Transfer {
                t,
                action,
                resumed,
                deleting,
            } => {
                // The unit's live counters, as its start line's fields.
                let counts = |c: crate::native::transfer::Counts| {
                    progress.emit(ProgressEvent::UnitProgress {
                        rel: u.rel.clone(),
                        action: action.into(),
                        index: n + 1,
                        total,
                        files_done: c.files_done,
                        files_total: c.files_total,
                        bytes_done: c.bytes_done,
                        bytes_total: c.bytes_total,
                    })
                };
                let ops = Ops {
                    progress: &counts,
                    ..Ops::new(link, ctx, watch.id(), watch.abort(), p.streams)
                };
                transfer(&ops, watch, p, u, t, deleting, action, resumed, started)
            }
            Step::Skip => unreachable!("skipped units are not in the work"),
        };
        let done = UnitEnd {
            u,
            action,
            direction,
            elapsed_ms: ms(started),
        };
        match r {
            Ok(Done::Ran(mut a)) => {
                a.elapsed_ms = done.elapsed_ms;
                progress.emit(done.event(Some(&a), UnitOutcome::Applied));
                stash
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .applied
                    .push(a);
            }
            Ok(Done::Stopped(o)) => {
                progress.emit(done.event(None, unit_outcome(&o)));
                return o;
            }
            Err(e) => {
                let o = failed(u, e);
                progress.emit(done.event(None, unit_outcome(&o)));
                return o;
            }
        }
    }
    Outcome::Done
}

/// What every `UnitDone` of one unit shares.
struct UnitEnd<'u> {
    u: &'u PlannedUnit,
    action: &'static str,
    direction: Option<Direction>,
    elapsed_ms: u64,
}

impl UnitEnd<'_> {
    fn event(&self, a: Option<&AppliedUnit>, outcome: UnitOutcome) -> ProgressEvent {
        ProgressEvent::UnitDone {
            rel: self.u.rel.clone(),
            action: self.action.into(),
            direction: self.direction,
            files_changed: a.map_or(0, |a| a.files_changed),
            deleted: a.map_or(0, |a| a.deleted),
            elapsed_ms: self.elapsed_ms,
            push: a.and_then(|a| a.push.clone()),
            outcome,
        }
    }
}

fn unit_outcome(o: &Outcome) -> UnitOutcome {
    match o {
        Outcome::Interrupted { why, .. } => UnitOutcome::Interrupted { why: why.clone() },
        Outcome::Failed { why, .. } => UnitOutcome::Failed { why: why.clone() },
        other => UnitOutcome::Failed {
            why: format!("{other:?}"),
        },
    }
}

/// The abort was raised between units, or as `u` was announced: `u` never
/// began, so nothing of it (not even a marker) was written.
pub(super) fn stopped_before(u: &PlannedUnit, watch: &Watch) -> Outcome {
    let why = match watch.check() {
        Err(e) => e.to_string(),
        Ok(()) => watch.abort().why().unwrap_or_else(|| "stopped".to_string()),
    };
    Outcome::Failed {
        rel: u.rel.clone(),
        why: format!("{why}; stopped before this unit began, nothing of it written"),
    }
}
