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
//! 4. the pull half, held to the target the plan saw, the files the person
//!    took home's copy of kept in `backup/resolved/<when>/<unit>/`;
//! 5. both sides hashed again, then both manifests read again: every path a
//!    half wrote must be what it sent, or the unit fails as an unfinished
//!    transfer does, both markers kept;
//! 6. home's copy of the baseline, the sidecar, this leaf's baseline; then
//!    `Settle` with the push half's changes only (review R0-05); then this
//!    leaf's marker.

use super::super::{AppliedUnit, Outcome};
use super::{Done, expect_done, rehash_home, rehash_leaf, stopped_before};
use crate::baseline::{self, Baseline};
use crate::baseline_files::{Sides, UNRESOLVED};
use crate::daemon::wire::{HomeReply, HomeRequest};
use crate::marker::{self, Direction, Marker, PER_FILE_VERSION};
use crate::plan::diff::{summarize, target_moved};
use crate::plan::diff_files::{self, Decided, PlannedFiles};
use crate::plan::files_record::{Half, record};
use crate::plan::lease::Watch;
use crate::plan::xfer::{Applied, Ops, Xfer};
use crate::plan::{Planned, PlannedUnit, ms};
use crate::record::RECORD_VERSION;
use crate::state::UnitState;
use crate::{Error, Result};
use std::time::Instant;

#[path = "apply_files_stop.rs"]
mod stop;
use stop::{interrupted, why};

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
    let d = diff_files::decide(ops, &f.push.xfer, base, &diff_files::answers(ops, &u.rel))?;
    if !as_planned(u, f, &d) {
        return Ok(changed(u));
    }
    if watch.abort().raised() {
        return Ok(Done::Stopped(stopped_before(u, watch)));
    }
    let markers = marker::store(ctx.state_dir);
    let open: Option<Marker> = markers.get(&u.rel)?;
    let taken = d.taken_home();
    let backup = match open.as_ref().and_then(|m| m.backup.clone()) {
        Some(dir) => Some(dir),
        None if !taken.is_empty() => Some(super::new_backup(ctx, u)?),
        None => None,
    };
    let mine = Marker {
        version: PER_FILE_VERSION,
        rel: u.rel.clone(),
        direction: Direction::Pull,
        host: ctx.me.into(),
        source_state: u.home.clone(),
        started_at: open.as_ref().map_or_else(crate::now_secs, |m| m.started_at),
        push: None,
        backup: backup.clone(),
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
    let pushed = match fenced {
        true => ops.apply_half(&f.push.xfer, &d.push),
        false => none.clone(),
    };
    let push_changes = summarize(&pushed.itemized).changes;
    if !pushed.ok() {
        let why = why(&pushed, watch);
        return Ok(interrupted(ops, u, &why, Some(&push_changes), None));
    }
    let pull_x = Xfer {
        backup: backup.clone(),
        keep_only: taken,
        ..f.pull.xfer.clone()
    };
    let pulled = match d.pull.changes.is_empty() && d.pull.temps.is_empty() {
        true => none,
        false => ops.apply_half(&pull_x, &d.pull),
    };
    let pull_changes = summarize(&pulled.itemized).changes;
    let both = (fenced.then_some(&push_changes[..]), Some(&pull_changes[..]));
    if !pulled.ok() {
        let why = why(&pulled, watch);
        return Ok(interrupted(ops, u, &why, both.0, both.1));
    }
    if let Err(e) = watch.check() {
        return Ok(interrupted(ops, u, &e.to_string(), both.0, both.1));
    }
    // Hashed first, then read: an edit between the two shows in what is
    // recorded, which then cannot match the hash (review R0-01).
    let home_state = rehash_home(link, p, u, lease)?;
    let leaf_state = rehash_leaf(ctx, p, u)?;
    let (leaf_now, home_now) = ops.manifests(&f.push.xfer)?;
    let halves = (
        Half {
            changes: &d.push.changes,
            want: &d.want_home,
        },
        Half {
            changes: &d.pull.changes,
            want: &d.want_leaf,
        },
    );
    let rec = record(&d.base, &home_now, &leaf_now, Some(halves), d.open());
    if !rec.missed.is_empty() {
        let some: Vec<&str> = rec.missed.iter().take(5).map(String::as_str).collect();
        let why = format!(
            "after the transfer {} paths are not what was sent (changed while it was sent?): {}",
            rec.missed.len(),
            some.join(", ")
        );
        return Ok(interrupted(ops, u, &why, both.0, both.1));
    }
    let unresolved = || UnitState::Present(UNRESOLVED.into());
    let (leaf, home) = match rec.exact {
        true => (leaf_state, home_state),
        false => (unresolved(), unresolved()),
    };
    let nb = Baseline {
        version: RECORD_VERSION,
        rel: u.rel.clone(),
        kind: u.kind,
        leaf,
        home,
        at: crate::now_secs(),
    };
    expect_done(
        link.call(HomeRequest::Agree {
            lease,
            rel: u.rel.clone(),
            baseline: Some(nb.clone()),
            rollback_accepted: crate::plan::apply::accepts_rollback(ctx, &u.rel, &u.leaf_path),
        })?,
        "agree",
    )?;
    baseline::put_with_files(ctx.state_dir, &nb, Some(&rec.sides))?;
    let a = AppliedUnit {
        rel: u.rel.clone(),
        kind: u.kind,
        action: "per file".into(),
        resumed,
        files_changed: summarize(&pushed.itemized).files_changed
            + summarize(&pulled.itemized).files_changed,
        deleted: summarize(&pushed.itemized).deleted + summarize(&pulled.itemized).deleted,
        changes: push_changes.clone(),
        pulled: pull_changes,
        push,
        backup: backup.clone(),
        elapsed_ms: 0,
    };
    let mut detail = format!(
        "per file: push {} lines, pull {} lines, {} skipped {} {}",
        a.changes.len(),
        a.pulled.len(),
        rec.sides.unresolved.len(),
        crate::timefmt::elapsed(ms(started)),
        if resumed { "resumed → ok" } else { "ok" },
    );
    if let Some(dir) = &backup {
        detail.push_str(&format!(" backup:{}", dir.display()));
    }
    expect_done(
        link.call(HomeRequest::Settle {
            lease,
            rel: u.rel.clone(),
            direction: Some(match fenced {
                true => Direction::Push,
                false => Direction::Pull,
            }),
            detail,
            changes: match fenced {
                true => push_changes,
                false => vec![],
            },
        })?,
        "settle",
    )?;
    markers.delete(&u.rel)?;
    Ok(Done::Ran(a))
}
