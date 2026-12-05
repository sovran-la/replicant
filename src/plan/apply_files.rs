//! One loose unit decided per file (PLAN.md, "Loose units per file", rev
//! 25), in two halves:
//!
//! 1. both halves decided again and held to the plan (the same change lists,
//!    no listed path moved since), else nothing of the unit is written;
//! 2. this leaf's marker (`per_file`, record version 2, naming the backup
//!    run when the person took home's copy of a file); then home's marker
//!    and push run, only when the push half moves something or this host
//!    already holds a push marker there (review R0-04);
//! 3. the push half, home keeping what it replaces in the push's backup;
//! 4. the pull half, not begun once the abort is raised (review R1B-06),
//!    held to the target the plan saw; only the files the person took
//!    home's copy of are kept, in this attempt's own run,
//!    `backup/resolved/<when>/<unit>/`, named in this leaf's journal before
//!    its first copy (review R1B-04, rev 25);
//! 5. both sides hashed again, then both manifests read again: every path a
//!    half wrote must be what it sent, or the unit stops interrupted as an
//!    unfinished transfer does, both markers kept;
//! 6. home's copy of the baseline, the sidecar, this leaf's baseline; then
//!    `Settle` with the push half's changes only (review R0-05); then this
//!    leaf's marker. Any error after the halves stops the unit interrupted,
//!    home told what the push half wrote first (review R1B-02).

use super::super::Outcome;
use super::{Done, expect_done, rehash_home, rehash_leaf, stopped_before};
use crate::baseline::{self, Baseline};
use crate::baseline_files::Sides;
use crate::daemon::wire::{HomeReply, HomeRequest};
use crate::marker::{self, Direction, Marker, PER_FILE_VERSION};
use crate::native::transfer::Counts;
use crate::plan::diff::{summarize, target_moved};
use crate::plan::diff_files::{self, Decided, PlannedFiles};
use crate::plan::lease::Watch;
use crate::plan::xfer::{Applied, Ops, Xfer};
use crate::plan::{Planned, PlannedUnit};
use crate::{Error, Result};
use std::time::Instant;

#[path = "apply_files_stop.rs"]
mod stop;
use stop::{interrupted, why};
#[path = "apply_files_finish.rs"]
mod finish;
use finish::{Halves, finish};

/// A directory loose unit both sides already agree about: its two
/// manifests, when they agree path by path (rev 25), to record beside the
/// adopted baseline.
pub(super) fn adopted(ops: &Ops<'_>, f: Option<&PlannedFiles>) -> Result<Option<Sides>> {
    let Some(f) = f else { return Ok(None) };
    let (leaf, home) = ops.manifests(&f.push.xfer)?;
    let agree = leaf.entries.len() == home.entries.len()
        && (leaf.entries.iter().zip(&home.entries))
            .all(|(l, h)| l.rel == h.rel && l.kind == h.kind && crate::native::diff::same(l, h));
    Ok(agree.then(|| Sides {
        leaf: leaf.entries,
        home: home.entries,
        unresolved: vec![],
    }))
}

fn changed(u: &PlannedUnit) -> Done {
    Done::Stopped(Outcome::Failed {
        rel: u.rel.clone(),
        why: "it changed since the plan was made; nothing of it was written. Run `replicant \
              sync` again"
            .into(),
    })
}

/// Whether the fresh decision is the one the plan showed.
fn as_planned(u: &PlannedUnit, f: &PlannedFiles, d: &Decided) -> bool {
    let Some(plan) = &u.files else { return false };
    let conflicts = match &u.decision {
        crate::decide::Decision::PerFile { conflicts, .. } => conflicts,
        _ => return false,
    };
    plan.push.changes == summarize(&d.push.itemized).changes
        && plan.pull.changes == summarize(&d.pull.itemized).changes
        && *conflicts == d.out.conflicts
        && !target_moved(&f.push.target, &d.push)
        && !target_moved(&f.pull.target, &d.pull)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn apply(
    ops: &Ops<'_>,
    watch: &Watch,
    p: &Planned<'_>,
    u: &PlannedUnit,
    f: &PlannedFiles,
    resumed: bool,
    started: Instant,
) -> Result<Done> {
    let (link, ctx) = (ops.link, ops.ctx);
    let lease = watch.id();
    let b: Option<Baseline> = baseline::store(ctx.state_dir).get(&u.rel)?;
    let base = diff_files::base_of(ctx.state_dir, b.as_ref())?;
    let answers = diff_files::answers(ops, &u.rel);
    let d = diff_files::decide(ops, &f.push.xfer, base, &answers, Some(&f.same))?;
    if !as_planned(u, f, &d) {
        return Ok(changed(u));
    }
    if watch.abort().raised() {
        return Ok(Done::Stopped(stopped_before(u, watch)));
    }
    let markers = marker::store(ctx.state_dir);
    let open: Option<Marker> = markers.get(&u.rel)?;
    let taken = d.taken_home();
    // A take keeps the leaf's copies in a run of this attempt's own (rev
    // 25); the marker names it, else keeps naming an earlier attempt's.
    let run = match taken.is_empty() {
        true => None,
        false => Some(super::new_backup(ctx, u)?),
    };
    let mine = Marker {
        version: PER_FILE_VERSION,
        rel: u.rel.clone(),
        direction: Direction::Pull,
        host: ctx.me.into(),
        source_state: u.home.clone(),
        started_at: open.as_ref().map_or_else(crate::now_secs, |m| m.started_at),
        push: None,
        backup: run
            .clone()
            .or_else(|| open.as_ref().and_then(|m| m.backup.clone())),
        per_file: true,
    };
    if open.as_ref() != Some(&mine) {
        markers.put(&mine)?;
    }
    let own_push = p
        .snap
        .markers
        .iter()
        .any(|m| m.rel == u.rel && m.host == ctx.me && m.direction == Direction::Push);
    let fenced = !d.push.changes.is_empty() || own_push;
    let mut push = None;
    if fenced {
        let reply = link.call(HomeRequest::BeginPush {
            lease,
            rel: u.rel.clone(),
            source_state: u.leaf.clone(),
            is_file: false,
        })?;
        let HomeReply::Begun { push: id } = reply else {
            return Err(Error::Remote(format!(
                "unexpected reply to begin-push: {reply:?}"
            )));
        };
        push = Some(id);
    }
    let none = Applied {
        itemized: Default::default(),
        failure: None,
        stopped: false,
        verified: None,
    };
    let pulls = !(d.pull.changes.is_empty() && d.pull.temps.is_empty());
    let sent = |runs: bool, half: &crate::native::transfer::Diffed| match runs {
        true => half.changes.totals(),
        false => (0, 0),
    };
    let (push_n, pull_n) = (sent(fenced, &d.push), sent(pulls, &d.pull));
    let all = (push_n.0 + pull_n.0, push_n.1 + pull_n.1);
    let push_counts = counting(ops, (0, 0), all);
    let pushed = match fenced {
        true => ops
            .with_progress(&push_counts)
            .apply_half(&f.push.xfer, &d.push),
        false => none.clone(),
    };
    let push_changes = summarize(&pushed.itemized).changes;
    if !pushed.ok() {
        let why = why(&pushed, watch);
        return Ok(interrupted(ops, u, &why, Some(&push_changes), None));
    }
    // What a pull replaces is kept only for the files the person took
    // home's copy of (review R1B-04).
    let pull_x = Xfer {
        backup: run.clone(),
        keep_only: taken,
        named_in: Some(ctx.journal()),
        ..f.pull.xfer.clone()
    };
    let pull_counts = counting(ops, push_n, all);
    let pulled = match pulls {
        false => none,
        true => ops.with_progress(&pull_counts).apply_half(&pull_x, &d.pull),
    };
    let pull_changes = summarize(&pulled.itemized).changes;
    let both = (fenced.then_some(&push_changes[..]), Some(&pull_changes[..]));
    if !pulled.ok() {
        let why = why(&pulled, watch);
        return Ok(interrupted(ops, u, &why, both.0, both.1));
    }
    // From here on the halves ran: whatever stops the unit, home is told
    // what the push half wrote before it stops (review R1B-02).
    let halves = Halves {
        d: &d,
        pushed: &pushed,
        pulled: &pulled,
        push,
        fenced,
        // This attempt's run, if it took anything (review E2B-05); an
        // earlier attempt's is in the journal already (review E3B-01).
        backup: run,
    };
    match finish(ops, watch, p, u, f, resumed, started, halves) {
        Ok(Done::Ran(a)) => {
            markers.delete(&u.rel)?;
            Ok(Done::Ran(a))
        }
        Ok(stopped) => Ok(stopped),
        Err(e) => Ok(interrupted(ops, u, &e.to_string(), both.0, both.1)),
    }
}

/// The unit's live counters over both halves (review EXB-04): a half's
/// counts after the `before` of the halves ahead of it, against both
/// halves' totals `all`, so they only rise and end at the unit's totals, as
/// a whole transfer's do.
fn counting<'o>(
    ops: &'o Ops<'o>,
    before: (u64, u64),
    all: (u64, u64),
) -> impl Fn(Counts) + Sync + 'o {
    move |c: Counts| {
        (ops.progress)(Counts {
            files_done: before.0 + c.files_done,
            files_total: all.0,
            bytes_done: before.1 + c.bytes_done,
            bytes_total: all.1,
        })
    }
}
