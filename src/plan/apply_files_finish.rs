//! A per-file unit once both halves ran (steps 5 and 6): both sides hashed
//! again, then read again; the baseline on both sides and the sidecar; then
//! `Settle` with the push half's changes only (review R0-05). An error here
//! stops the unit as interrupted: the caller tells home what the push half
//! wrote (review R1B-02).

use super::super::Done;
use super::stop::interrupted;
use super::{expect_done, rehash_home, rehash_leaf};
use crate::Result;
use crate::baseline::{self, Baseline};
use crate::baseline_files::UNRESOLVED;
use crate::daemon::wire::HomeRequest;
use crate::marker::Direction;
use crate::plan::apply::AppliedUnit;
use crate::plan::diff::summarize;
use crate::plan::diff_files::{Decided, PlannedFiles};
use crate::plan::files_record::{Half, record};
use crate::plan::lease::Watch;
use crate::plan::xfer::{Applied, Ops};
use crate::plan::{Planned, PlannedUnit, ms};
use crate::record::RECORD_VERSION;
use crate::state::UnitState;
use std::path::PathBuf;
use std::time::Instant;

/// The two halves as they were carried out.
pub(super) struct Halves<'a> {
    pub d: &'a Decided,
    pub pushed: &'a Applied,
    pub pulled: &'a Applied,
    /// Home's push, when the unit was fenced there.
    pub push: Option<String>,
    pub fenced: bool,
    /// The leaf backup run the pull half kept the taken files in: this
    /// attempt's own, when the person took home's copy of any (rev 25).
    pub backup: Option<PathBuf>,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn finish(
    ops: &Ops<'_>,
    watch: &Watch,
    p: &Planned<'_>,
    u: &PlannedUnit,
    f: &PlannedFiles,
    resumed: bool,
    started: Instant,
    h: Halves<'_>,
) -> Result<Done> {
    let (link, ctx, d) = (ops.link, ops.ctx, h.d);
    let lease = watch.id();
    watch.check()?;
    let push_changes = summarize(&h.pushed.itemized).changes;
    let pull_changes = summarize(&h.pulled.itemized).changes;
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
    let rec = record(
        &d.base,
        &home_now,
        &leaf_now,
        Some(halves),
        d.open(),
        &d.out.same,
    );
    if !rec.missed.is_empty() {
        let some: Vec<&str> = rec.missed.iter().take(5).map(String::as_str).collect();
        let why = format!(
            "after the transfer {} paths are not what was sent (changed while it was sent?): {}",
            rec.missed.len(),
            some.join(", ")
        );
        let push = h.fenced.then_some(&push_changes[..]);
        return Ok(interrupted(ops, u, &why, push, Some(&pull_changes)));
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
    let (pushed, pulled) = (summarize(&h.pushed.itemized), summarize(&h.pulled.itemized));
    let a = AppliedUnit {
        rel: u.rel.clone(),
        kind: u.kind,
        action: "per file".into(),
        resumed,
        files_changed: pushed.files_changed + pulled.files_changed,
        deleted: pushed.deleted + pulled.deleted,
        changes: push_changes.clone(),
        pulled: pull_changes,
        push: h.push,
        backup: h.backup.clone(),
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
    if let Some(dir) = &h.backup {
        detail.push_str(&format!(" backup:{}", dir.display()));
    }
    expect_done(
        link.call(HomeRequest::Settle {
            lease,
            rel: u.rel.clone(),
            direction: Some(match h.fenced {
                true => Direction::Push,
                false => Direction::Pull,
            }),
            detail,
            changes: match h.fenced {
                true => push_changes,
                false => vec![],
            },
        })?,
        "settle",
    )?;
    Ok(Done::Ran(a))
}
