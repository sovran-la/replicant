//! Where a pull into this leaf keeps what it replaces.
//!
//! Rev 25: every attempt that keeps a copy keeps it in a run of its own,
//! made empty when the attempt begins and named for that moment,
//! `backup/resolved/<when>/<rel>`, never in an earlier run; a second run
//! of one unit in the same second is `<when>-2`, `-3`, …. So a run's name
//! is its age, which is what the sweep reads ([`run_made`]).

use crate::Result;
use crate::marker::Marker;
use crate::plan::PlannedUnit;
use std::path::{Path, PathBuf};

/// The most runs of one unit made in one second.
const MOST_RUNS: u32 = 1_000;

/// Where a pull into this leaf keeps what it replaces, if it keeps it: a
/// new run, for a resolved conflict taken now and for the resume of one,
/// whose marker names the run it began (a resume never writes into an
/// earlier run). Any other pull keeps nothing; it is held to the target it
/// saw.
pub(super) fn leaf_backup(
    ctx: crate::plan::LeafCtx<'_>,
    u: &PlannedUnit,
    open: Option<&Marker>,
) -> Result<Option<PathBuf>> {
    let takes = matches!(
        u.decision,
        crate::decide::Decision::Resolved {
            take: crate::decide::Take::Home
        }
    );
    match takes || open.is_some_and(|m| m.backup.is_some()) {
        true => new_backup(ctx, u).map(Some),
        false => Ok(None),
    }
}

/// A new run directory for what a pull into `u` keeps here, made now.
pub(super) fn new_backup(ctx: crate::plan::LeafCtx<'_>, u: &PlannedUnit) -> Result<PathBuf> {
    let when = crate::timefmt::compact(crate::now_secs());
    new_run(&ctx.backup_dir().join(RESOLVED), &when, &u.rel)
}

/// `<root>/<when>/<rel>`, else the first of `<when>-2`, `-3`, … no run of
/// `rel` has: made here, so two attempts never share one.
fn new_run(root: &Path, when: &str, rel: &str) -> Result<PathBuf> {
    for n in 1..=MOST_RUNS {
        let dir = root.join(run_name(when, n)).join(rel);
        if let Some(parent) = dir.parent() {
            std::fs::create_dir_all(parent)?;
        }
        match std::fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
    }
    Err(crate::Error::Transfer(format!(
        "could not make a backup run for {rel}: {MOST_RUNS} were made at {when} already"
    )))
}

/// The `n`th run's name made at `when`.
fn run_name(when: &str, n: u32) -> String {
    match n {
        1 => when.to_string(),
        n => format!("{when}-{n}"),
    }
}

/// When the run named `name` was made: `<when>` or `<when>-<n>`, `n` from
/// 2. Anything else is not a run.
pub fn run_made(name: &str) -> Option<u64> {
    let (when, n) = match name.split_once('-') {
        None => (name, None),
        Some((w, n)) => (w, Some(n)),
    };
    let n_ok = n.is_none_or(|n| n.parse::<u32>().is_ok_and(|v| v >= 2 && v.to_string() == n));
    crate::timefmt::parse_compact(when).filter(|_| n_ok)
}

/// The leaf's backups of resolved pulls, under [`LeafCtx::backup_dir`].
///
/// [`LeafCtx::backup_dir`]: crate::plan::LeafCtx::backup_dir
pub const RESOLVED: &str = "resolved";

#[cfg(test)]
#[path = "apply_backup_tests.rs"]
mod tests;
