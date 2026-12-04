//! The same bytes on both sides (rev 25), through the CLI, the leaf daemon
//! and home over mTLS: a file the person answered or skipped is never
//! compared in any plan of that sync, so the plan the sync applies is the
//! one the person answered (review R3-01).

use super::super::test_certs::pair;
use super::super::*;
use crate::cli::render::Style;
use crate::cli::sync::{self, Args, Term};
use crate::native::manifest::tests::set_mtime;
use crate::plan::apply::{FileRef, Outcome, ProgressEvent, SameRef, SyncOpts};
use crate::testutil::{self, Bed};
use std::cell::Cell;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

fn file(root: &std::path::Path, rel: &str) -> PathBuf {
    root.join("work").join(rel)
}

/// `rel` holding `home` on home and `leaf` here, each with an mtime of its
/// own: a would-be file conflict.
fn on_both(bed: &Bed, rel: &str, home: &str, leaf: &str) {
    let (h, l) = (file(&bed.home_hd, rel), file(&bed.leaf_hd, rel));
    testutil::write(&h, home);
    testutil::write(&l, leaf);
    let now = crate::now_secs();
    set_mtime(&h, now - 7200, 1);
    set_mtime(&l, now - 3600, 2);
}

fn chmod(p: &std::path::Path, mode: u32) {
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// `work` synced once through both daemons, then a second later.
fn synced() -> (Bed, Daemon, Daemon) {
    let bed = Bed::enrolled();
    testutil::write(&file(&bed.home_hd, "keep.txt"), "kept\n");
    let (home, leaf) = pair(&bed);
    let first = local::call(
        &bed.leaf_dirs,
        LocalRequest::Sync {
            opts: SyncOpts::default(),
        },
    )
    .unwrap();
    let LocalReply::Synced(r) = first else {
        panic!("{first:?}")
    };
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    testutil::next_second();
    (bed, home, leaf)
}

/// A dry run through the leaf daemon, sent `skip` (paths of `work`) and
/// `same`: `work`'s open file conflicts, and what it found the same.
fn dry_run(bed: &Bed, skip: &[&str], same: Option<Vec<SameRef>>) -> (Vec<String>, Vec<SameRef>) {
    let req = LocalRequest::DryRun {
        no_wait: true,
        accept_rollback: vec![],
        resolve: vec![],
        skip_files: skip
            .iter()
            .map(|p| FileRef {
                rel: "work".into(),
                path: p.to_string(),
            })
            .collect(),
        same,
    };
    let LocalReply::Plan(p) = local::call(&bed.leaf_dirs, req).unwrap() else {
        panic!()
    };
    let work = p.units.iter().find(|u| u.rel == "work").unwrap();
    let open = work.decision.file_conflicts().iter();
    (open.map(|c| c.path.clone()).collect(), p.same_bytes())
}

/// The leaf daemon plans a dry run with the skips and the same bytes it is
/// sent, as it plans a sync with them.
#[test]
fn a_dry_run_holds_the_skips_and_the_same_bytes_it_is_sent() {
    let (bed, home, leaf) = synced();
    on_both(&bed, "b.txt", "the same\n", "the same\n");
    // Nothing sent: compared, and the same.
    let (open, same) = dry_run(&bed, &[], None);
    assert!(open.is_empty(), "{open:?}");
    assert_eq!(same.len(), 1, "{same:#?}");
    // Skipped: never compared.
    assert_eq!(dry_run(&bed, &["b.txt"], None).0, ["b.txt"]);
    // Carried: held; and nothing else is compared.
    assert_eq!(dry_run(&bed, &[], Some(same.clone())), (vec![], same));
    assert_eq!(dry_run(&bed, &[], Some(vec![])).0, ["b.txt"]);
    leaf.stop();
    home.stop();
}

/// The first dry run cannot read this leaf's `b.txt`, so it is asked about
/// with `a.txt`. The person takes home's `a.txt` and skips `b.txt`; the
/// taken copy is planned again, by which time `b.txt` is readable and the
/// same bytes as home's. That plan must not compare it: had it settled
/// there, the sync's own plan, which holds the skip, would differ from the
/// one confirmed, and the take would be lost (`Changed`).
#[test]
fn a_skipped_file_is_not_compared_when_the_answers_are_planned_again() {
    let (bed, home, leaf) = synced();
    on_both(&bed, "a.txt", "home's a\n", "this leaf's a\n");
    on_both(&bed, "b.txt", "the same\n", "the same\n");
    let b = file(&bed.leaf_hd, "b.txt");
    chmod(&b, 0o000);

    let dry_runs = Cell::new(0);
    let call = |req: LocalRequest, on: &mut dyn FnMut(ProgressEvent)| {
        let dry = matches!(req, LocalRequest::DryRun { .. });
        let r = local::call_streaming(&bed.leaf_dirs, req, on);
        if dry {
            dry_runs.set(dry_runs.get() + 1);
            chmod(&b, 0o644);
        }
        r
    };
    let a = Args {
        interactive: true,
        home_dir: bed.leaf_hd.clone(),
        ..Args::default()
    };
    let mut input = std::io::Cursor::new(b"1\ns\ny\n".to_vec());
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = sync::run(
        &a,
        &mut Term {
            input: &mut input,
            out: &mut out,
            err: &mut err,
            style: Style { color: false },
        },
        &call,
    )
    .unwrap();
    let out = String::from_utf8(out).unwrap();
    assert_eq!(dry_runs.get(), 2, "{out}");
    assert!(out.contains("work/b.txt"), "{out}");
    assert!(!out.contains("the plan changed"), "{out}");
    // Skipped, so exit 2; the take applied.
    assert_eq!(code, 2, "{out}");
    assert_eq!(
        std::fs::read_to_string(file(&bed.leaf_hd, "a.txt")).unwrap(),
        "home's a\n"
    );
    leaf.stop();
    home.stop();
}
