//! Loose units decided per file, end to end (rev 25): a home and a leaf in
//! one tempdir, home in-process. The fixtures here are shared by the
//! per-file test files below.

use super::*;
use crate::decide::FileConflict;
use crate::testutil::{self, Bed};
pub(crate) use crate::units::UnitKind;
use std::path::PathBuf;

#[path = "apply_files_scenario_tests.rs"]
mod scenario;

/// `work`'s loose unit synced once from home: it holds `files`
/// (`(path, text)`), the leaf pulled them, and the baseline has its
/// manifests. The second after it, so a later write is newer.
pub(crate) fn synced(files: &[(&str, &str)]) -> (Bed, Home) {
    let bed = Bed::enrolled();
    for (p, text) in files {
        testutil::write(&bed.home_hd.join("work").join(p), text);
    }
    let home = bed.home();
    let r = yes(&bed, &home);
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    assert!(
        has_files(&bed),
        "a whole pull of a loose unit records its manifests"
    );
    testutil::next_second();
    (bed, home)
}

/// Whether `work`'s baseline has usable manifests.
pub(crate) fn has_files(bed: &Bed) -> bool {
    let state = bed.leaf_dirs.state();
    let b: Option<Baseline> = crate::baseline::store(&state).get("work").unwrap();
    b.is_some_and(|b| {
        matches!(
            crate::baseline_files::load(&state, &b),
            crate::baseline_files::Loaded::Usable(_)
        )
    })
}

pub(crate) fn home_file(bed: &Bed, rel: &str) -> PathBuf {
    bed.home_hd.join("work").join(rel)
}

pub(crate) fn leaf_file(bed: &Bed, rel: &str) -> PathBuf {
    bed.leaf_hd.join("work").join(rel)
}

pub(crate) fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// `work`'s loose unit in `p`.
pub(crate) fn work(p: &Plan) -> &PlannedUnit {
    unit(p, "work", UnitKind::Loose)
}

pub(crate) fn per_file(conflicts: &[&str]) -> Decision {
    Decision::PerFile {
        resumed: false,
        conflicts: conflicts
            .iter()
            .map(|c| FileConflict {
                path: c.to_string(),
                take: None,
            })
            .collect(),
    }
}

pub(crate) fn lines(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

/// `work` is in sync: the baseline agrees with both sides.
pub(crate) fn settled(bed: &Bed, home: &Home) {
    let p = plan_of(bed, home, true);
    assert_eq!(
        work(&p).decision,
        Decision::Nothing {
            why: "unchanged".into()
        },
        "{:#?}",
        work(&p)
    );
}

/// The file called `name` anywhere under `dir`.
pub(crate) fn find(dir: &Path, name: &str) -> Option<PathBuf> {
    for e in std::fs::read_dir(dir).ok()? {
        let p = e.ok()?.path();
        if p.file_name().is_some_and(|n| n == name) && !p.is_dir() {
            return Some(p);
        }
        if p.is_dir()
            && let Some(f) = find(&p, name)
        {
            return Some(f);
        }
    }
    None
}

pub(crate) fn leaf_markers(bed: &Bed) -> Vec<Marker> {
    crate::marker::store(&bed.leaf_dirs.state()).all().unwrap()
}

pub(crate) fn home_markers(bed: &Bed) -> Vec<Marker> {
    crate::marker::store(&bed.home_dirs.state()).all().unwrap()
}

#[path = "apply_files_rows_tests.rs"]
mod rows;

/// `sync` as `leaf` over `link`.
pub(crate) fn sync_over(
    bed: &Bed,
    link: &dyn crate::plan::HomeLink,
    opts: &SyncOpts,
) -> SyncReport {
    let cfg = bed.leaf_cfg();
    let dirs = bed.leaf_dirs.state();
    let _dog = testutil::watchdog(SYNC_LIMIT, "sync_over".into());
    sync(link, ctx(bed, &cfg, &dirs), opts).unwrap()
}

/// Answers taking `take`'s copy of each file of `work`.
pub(crate) fn taking(files: &[(&str, crate::decide::Take)]) -> SyncOpts {
    SyncOpts {
        resolve: files
            .iter()
            .map(|(p, take)| crate::decide::Resolution {
                rel: "work".into(),
                take: *take,
                path: Some(p.to_string()),
            })
            .collect(),
        ..Default::default()
    }
}

#[path = "apply_files_resume_tests.rs"]
mod resume;

#[path = "apply_files_migrate_tests.rs"]
mod migrate;

#[path = "apply_files_guard_tests.rs"]
mod guards;

#[path = "apply_files_report_tests.rs"]
mod report;

#[path = "apply_files_backup_tests.rs"]
mod backups;

#[path = "apply_files_late_tests.rs"]
mod late;

#[path = "apply_files_same_tests.rs"]
mod same;

#[path = "apply_files_progress_tests.rs"]
mod progress;

#[path = "apply_files_keeps_tests.rs"]
mod keeps;

#[path = "apply_files_moved_tests.rs"]
mod moved;
