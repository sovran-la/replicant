//! `sync` without `--dry-run`: plan exactly as the dry run does, and then,
//! under the same queue entry, carry the plan out unit by unit. PLAN.md,
//! "Collect, then apply" and "Interrupted sync".
//!
//! Nothing is written unless the whole plan may go: a blocking unit (a
//! conflict, a quarantine, a guardrail refusal, a deletion nobody
//! confirmed, a broken home root), a refused subscription, or a plan that
//! differs from the one the person confirmed stops the sync before the
//! first marker. Then, per unit in plan order (`apply_unit.rs`): the target
//! side's marker, the transfer, and only once it finished the baselines on both
//! sides, the marker cleared, the journal line. The first unit that does not
//! finish stops the sync; its marker stays, so the next `sync` resumes it,
//! and the units after it are untouched.

use super::{HomeLink, LeafCtx, Mode, Plan, ms, run};
use crate::Result;
use crate::units::UnitKind;
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use std::time::Instant;

pub use super::progress::{Progress, ProgressEvent, UnitOutcome};

#[path = "apply_gate.rs"]
mod gate;
#[path = "apply_unit.rs"]
mod unit;
pub(super) use gate::accepts_rollback;
use gate::gate;
pub use gate::{confirmable, confirms, names};
pub use unit::{RESOLVED, run_made};

/// What `sync` was told.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncOpts {
    /// Fail instead of waiting behind another queue entry.
    pub no_wait: bool,
    /// Units deleted on one side that may be carried out: each a unit path
    /// (`work/r`) or this leaf's path for it (`/Users/x/work/r`, `~/work/r`).
    pub confirm_delete: Vec<String>,
    /// [`Plan::digest`] of the plan the person confirmed. `None` (`--yes`):
    /// whatever this sync plans is what it applies.
    pub expect: Option<String>,
    /// Units whose push home rolled back, for which this host takes home's
    /// copy (review A2): named like `confirm_delete`. `--yes` never does.
    #[serde(default)]
    pub accept_rollback: Vec<String>,
    /// Conflicts the person answered by taking one side's copy (rev 22).
    /// `--yes` never does.
    #[serde(default)]
    pub resolve: Vec<crate::decide::Resolution>,
    /// Conflicts the person answered with skip: left as they are, and no
    /// longer stopping the rest of the plan (PLAN.md, "Skip is not
    /// neutral"). Each must name a conflict this plan may resolve.
    #[serde(default)]
    pub skip: Vec<String>,
    /// File conflicts of units decided per file the person skipped (rev
    /// 25): left as they are while the rest of each unit goes.
    #[serde(default)]
    pub skip_files: Vec<FileRef>,
    /// The would-be file conflicts the confirmed plan found the same bytes
    /// ([`Plan::same_bytes`], rev 25). `Some`: this sync's own plan holds
    /// each while both entries are still as compared, and reads nothing,
    /// so a read failing now cannot change the plan the person confirmed
    /// (review R3-02). `None` (`--yes`): it compares.
    #[serde(default)]
    pub same: Option<Vec<SameRef>>,
}

/// A would-be file conflict a plan found the same bytes on both sides
/// (rev 25): its unit, and each side's entry as it was compared.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SameRef {
    pub rel: String,
    pub home: crate::native::manifest::Entry,
    pub leaf: crate::native::manifest::Entry,
}

/// One file of a unit decided per file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileRef {
    pub rel: String,
    /// Relative to the unit.
    pub path: String,
}

impl std::fmt::Display for FileRef {
    /// `<unit>/<path>`, as the run's end lists it.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.rel, self.path)
    }
}

/// How a sync ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum Outcome {
    /// Every unit that moves was applied (possibly none).
    Done,
    /// Something needs a human. Nothing was written.
    Blocked { why: Vec<String> },
    /// The plan is not the one confirmed. Nothing was written.
    Changed,
    /// `rel`'s transfer did not finish (or its lease was lost): the units
    /// before it are done, its marker stays, the rest are untouched.
    Interrupted {
        rel: String,
        why: String,
        /// Whether home journaled it; if not, the leaf does.
        journaled: bool,
    },
    /// A step around `rel`'s transfer failed (home unreachable, a record that
    /// could not be written). Whatever marker it had stays.
    Failed { rel: String, why: String },
}

impl Outcome {
    /// The process exit code: 0 done, 2 blocked (a human is needed, nothing
    /// written), 1 anything else.
    pub fn exit_code(&self) -> i32 {
        match self {
            Outcome::Done => 0,
            Outcome::Blocked { .. } => 2,
            _ => 1,
        }
    }
}

/// One unit `sync` carried out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppliedUnit {
    pub rel: String,
    pub kind: UnitKind,
    /// `pull`, `push`, `remove`, `delete on home`, `delete here`, `adopt`.
    pub action: String,
    pub resumed: bool,
    /// What the transfer did, in the dry run's notation.
    pub changes: Vec<String>,
    pub files_changed: usize,
    pub deleted: usize,
    /// A push's id on home: its backup, for `replicant rollback`.
    #[serde(default)]
    pub push: Option<String>,
    /// A resolved pull's backup on this leaf: what it replaced or deleted
    /// here (rev 22).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup: Option<std::path::PathBuf>,
    /// A unit decided per file (rev 25): what its pull half did here, in
    /// the dry run's notation; `changes` is then its push half, on home.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pulled: Vec<String>,
    /// From the unit's start (its marker, or a push's dry run) to its
    /// journal line.
    #[serde(default)]
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncReport {
    pub plan: Plan,
    pub outcome: Outcome,
    pub applied: Vec<AppliedUnit>,
    /// The whole sync: planning again, then applying.
    #[serde(default)]
    pub elapsed_ms: u64,
}

/// What the apply closure leaves behind, so it survives a lost lease
/// (which fails `run` itself).
#[derive(Default)]
pub(super) struct Stash {
    pub plan: Option<Plan>,
    pub applied: Vec<AppliedUnit>,
    pub outcome: Option<Outcome>,
}

/// Plan, and apply what may be applied. `Err` only when nothing was
/// written (home unreachable, a refused queue entry, a plan that failed);
/// every outcome once apply began is in the report.
pub fn sync(link: &dyn HomeLink, ctx: LeafCtx<'_>, opts: &SyncOpts) -> Result<SyncReport> {
    sync_with(link, ctx, opts, &Progress::silent())
}

/// [`sync`], announcing each unit to `progress` as it starts and ends. Its
/// abort, once raised, stops the plan's dry runs (planning fails, nothing
/// written) or the unit's (interrupted, its marker kept), and no later
/// unit begins.
pub fn sync_with(
    link: &dyn HomeLink,
    ctx: LeafCtx<'_>,
    opts: &SyncOpts,
    progress: &Progress<'_>,
) -> Result<SyncReport> {
    let began = Instant::now();
    let stash: Mutex<Stash> = Mutex::default();
    let ctx = LeafCtx {
        accept_rollback: &opts.accept_rollback,
        resolve: &opts.resolve,
        skip_files: &opts.skip_files,
        same: opts.same.as_deref(),
        ..ctx
    };
    let abort = progress.abort().clone();
    let result = run(link, ctx, Mode::Sync, opts.no_wait, abort, |watch, p| {
        stash.lock().unwrap_or_else(|e| e.into_inner()).plan = Some(p.plan.clone());
        let outcome = match gate(p.plan, opts, ctx.home_dir, &p.snap.rolled_back) {
            Some(o) => o,
            None => unit::apply_all(link, ctx, watch, &p, &stash, progress),
        };
        stash.lock().unwrap_or_else(|e| e.into_inner()).outcome = Some(outcome);
        Ok(())
    });
    let st = std::mem::take(&mut *stash.lock().unwrap_or_else(|e| e.into_inner()));
    let (plan, outcome) = match (result, st.plan, st.outcome) {
        (Ok((plan, ())), _, Some(o)) => (plan, o),
        // Lost after apply began: what was applied stands, and is reported.
        (Err(e), Some(plan), Some(o)) => match o {
            Outcome::Done => (
                plan,
                Outcome::Failed {
                    rel: "-".into(),
                    why: e.to_string(),
                },
            ),
            other => (plan, other),
        },
        (Err(e), _, _) => return Err(e),
        (Ok(_), _, None) => unreachable!("run's closure always records an outcome"),
    };
    let applied = st.applied;
    let elapsed_ms = ms(began);
    let summary = summary(&outcome, &applied, elapsed_ms);
    let ok = outcome == Outcome::Done;
    super::report(link, ctx, "sync", &plan, summary, Some(ok));
    Ok(SyncReport {
        plan,
        outcome,
        applied,
        elapsed_ms,
    })
}

fn summary(outcome: &Outcome, applied: &[AppliedUnit], elapsed_ms: u64) -> String {
    let files: usize = applied.iter().map(|a| a.files_changed).sum();
    let del: usize = applied.iter().map(|a| a.deleted).sum();
    let head = format!(
        "{} units, {files} files, {del} del in {}",
        applied.len(),
        crate::timefmt::elapsed(elapsed_ms)
    );
    match outcome {
        Outcome::Done => format!("{head}; ok"),
        Outcome::Blocked { why } => format!("blocked, nothing written: {}", why.join("; ")),
        Outcome::Changed => "the plan changed since it was confirmed; nothing written".into(),
        Outcome::Interrupted { rel, why, .. } => format!("{head}; interrupted at {rel} ({why})"),
        Outcome::Failed { rel, why } => format!("{head}; failed at {rel}: {why}"),
    }
}

#[cfg(test)]
#[path = "apply_tests.rs"]
pub(crate) mod tests;
