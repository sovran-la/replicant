//! Where a pull into this leaf keeps what it replaces.

use crate::Result;
use crate::marker::Marker;
use crate::plan::PlannedUnit;

/// Where a pull into this leaf keeps what it replaces, if it keeps it: a
/// resolved conflict's new run directory, created before its marker names
/// it (`backup/resolved/<when>/<rel>`), or the one the marker it resumes
/// names. Any other pull keeps nothing; it is held to the target it saw.
pub(super) fn leaf_backup(
    ctx: crate::plan::LeafCtx<'_>,
    u: &PlannedUnit,
    open: Option<&Marker>,
) -> Result<Option<std::path::PathBuf>> {
    if let Some(dir) = open.and_then(|m| m.backup.clone()) {
        return Ok(Some(dir));
    }
    if !matches!(
        u.decision,
        crate::decide::Decision::Resolved {
            take: crate::decide::Take::Home
        }
    ) {
        return Ok(None);
    }
    new_backup(ctx, u).map(Some)
}

/// A new run directory for what a pull into `u` keeps here, created before
/// a marker names it: `backup/resolved/<when>/<rel>`.
pub(super) fn new_backup(
    ctx: crate::plan::LeafCtx<'_>,
    u: &PlannedUnit,
) -> Result<std::path::PathBuf> {
    let dir = ctx
        .backup_dir()
        .join(RESOLVED)
        .join(crate::timefmt::compact(crate::now_secs()))
        .join(&u.rel);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// The leaf's backups of resolved pulls, under [`LeafCtx::backup_dir`].
///
/// [`LeafCtx::backup_dir`]: crate::plan::LeafCtx::backup_dir
pub const RESOLVED: &str = "resolved";
