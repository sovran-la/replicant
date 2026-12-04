//! After a unit's transfer: the baseline it leaves, an adoption (no transfer at
//! all), and what the report says it did.

use super::super::AppliedUnit;
use super::expect_done;
use crate::baseline::{self, Baseline};
use crate::baseline_files::Sides;
use crate::daemon::wire::{HomeReply, HomeRequest};
use crate::decide::Decision;
use crate::marker::Direction;
use crate::plan::lease::Watch;
use crate::plan::xfer::Applied;
use crate::plan::xfer::Xfer;
use crate::plan::{HomeLink, LeafCtx, Planned, PlannedUnit, diff};
use crate::record::RECORD_VERSION;
use crate::state::UnitState;
use crate::units::UnitKind;
use crate::{Error, Result, paths, units};

/// The baseline after a transfer: the source as planned, the target hashed
/// again now.
pub(super) fn after(
    link: &dyn HomeLink,
    ctx: LeafCtx<'_>,
    p: &Planned<'_>,
    u: &PlannedUnit,
    direction: Direction,
    lease: u64,
) -> Result<Baseline> {
    let (leaf, home) = match direction {
        Direction::Pull => (rehash_leaf(ctx, p, u)?, u.home.clone()),
        Direction::Push => (u.leaf.clone(), rehash_home(link, p, u, lease)?),
    };
    Ok(Baseline {
        version: RECORD_VERSION,
        rel: u.rel.clone(),
        kind: u.kind,
        leaf,
        home,
        at: crate::now_secs(),
    })
}

fn within(p: &Planned<'_>, u: &PlannedUnit) -> Vec<String> {
    p.union
        .iter()
        .filter(|r| paths::is_within(r, &u.rel))
        .cloned()
        .collect()
}

/// This leaf's side of `u` hashed again, as the plan hashes it.
pub(super) fn rehash_leaf(ctx: LeafCtx<'_>, p: &Planned<'_>, u: &PlannedUnit) -> Result<UnitState> {
    let spec = diff::spec_for(&p.snap.specs, &u.rel).ok_or_else(|| {
        Error::Refused(format!(
            "{} is not under any subscription home serves",
            u.rel
        ))
    })?;
    let sub_abs = ctx.cfg.local_path(&spec.rel, ctx.home_dir);
    Ok(units::rehash(spec, &sub_abs, &u.rel, u.kind, &within(p, u))?.state)
}

/// Home's side of `u` hashed again by home.
pub(super) fn rehash_home(
    link: &dyn HomeLink,
    p: &Planned<'_>,
    u: &PlannedUnit,
    lease: u64,
) -> Result<UnitState> {
    let reply = link.call(HomeRequest::Rehash {
        lease,
        rel: u.rel.clone(),
        kind: u.kind,
        union: within(p, u),
    })?;
    let HomeReply::Rehashed { state } = reply else {
        return Err(Error::Remote(format!(
            "unexpected reply to rehash: {reply:?}"
        )));
    };
    Ok(state)
}

/// What a whole transfer of a directory loose unit leaves beside its
/// baseline (rev 25): both sides as its verification read them, so the
/// unit's next both-changed sync is decided per file.
pub(super) fn whole_files(u: &PlannedUnit, x: &Xfer, ran: &Applied) -> Option<Sides> {
    if u.kind != UnitKind::Loose || x.is_file {
        return None;
    }
    let (source, target) = ran.verified.as_deref()?;
    let (leaf, home) = match x.direction {
        Direction::Push => (source, target),
        Direction::Pull => (target, source),
    };
    Some(Sides {
        leaf: leaf.entries.clone(),
        home: home.entries.clone(),
        unresolved: vec![],
    })
}

/// Both sides already hold the same thing: that is the baseline. Or, with
/// `forget`, neither holds anything any more: the baseline goes.
pub(super) fn adopt(
    link: &dyn HomeLink,
    ctx: LeafCtx<'_>,
    watch: &Watch,
    u: &PlannedUnit,
    forget: bool,
    files: Option<&Sides>,
) -> Result<AppliedUnit> {
    watch.check()?;
    let b = (!forget).then(|| Baseline {
        version: RECORD_VERSION,
        rel: u.rel.clone(),
        kind: u.kind,
        leaf: u.leaf.clone(),
        home: u.home.clone(),
        at: crate::now_secs(),
    });
    expect_done(
        link.call(HomeRequest::Agree {
            lease: watch.id(),
            rel: u.rel.clone(),
            baseline: b.clone(),
            rollback_accepted: crate::plan::apply::accepts_rollback(ctx, &u.rel, &u.leaf_path),
        })?,
        "agree",
    )?;
    match &b {
        Some(b) => baseline::put_with_files(ctx.state_dir, b, files)?,
        None => baseline::remove(ctx.state_dir, &u.rel)?,
    }
    let why = match &u.decision {
        Decision::Nothing { why } => why.clone(),
        d => d.label(),
    };
    let (action, detail) = match forget {
        false => ("adopt", format!("{why}; recorded as the baseline")),
        true => (
            "forget",
            format!("{why}; gone on both sides, baseline dropped"),
        ),
    };
    expect_done(
        link.call(HomeRequest::Note {
            event: "adopt".into(),
            rel: u.rel.clone(),
            detail,
        })?,
        "note",
    )?;
    Ok(AppliedUnit {
        rel: u.rel.clone(),
        kind: u.kind,
        action: action.into(),
        resumed: false,
        changes: vec![],
        files_changed: 0,
        deleted: 0,
        push: None,
        backup: None,
        pulled: vec![],
        elapsed_ms: 0,
    })
}

pub(super) fn applied(u: &PlannedUnit, action: &str, resumed: bool, ran: &Applied) -> AppliedUnit {
    let d = diff::summarize(&ran.itemized);
    AppliedUnit {
        rel: u.rel.clone(),
        kind: u.kind,
        action: action.into(),
        resumed,
        changes: d.changes,
        files_changed: d.files_changed,
        deleted: d.deleted,
        push: None,
        backup: None,
        pulled: vec![],
        elapsed_ms: 0,
    }
}
