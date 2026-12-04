//! The per-file table's rows carried out (brief D2): one side changed goes
//! over each way, modified against deleted keeps the modified copy, a
//! directory one side deleted stays for what the other added in it, and a
//! true conflict blocks until it is answered or skipped.

use super::*;
use crate::decide::Take;
use crate::plan::apply::FileRef;

const FILES: &[(&str, &str)] = &[
    ("keep.txt", "kept\n"),
    ("home-edits.txt", "v1\n"),
    ("leaf-deletes.txt", "v1\n"),
    ("both.txt", "v1\n"),
    ("other.txt", "v1\n"),
    ("dir/a.txt", "a\n"),
];

#[test]
fn one_side_changed_goes_over_each_way_in_one_sync() {
    let (bed, home) = synced(FILES);
    testutil::write(&home_file(&bed, "home-edits.txt"), "v2 from home\n");
    testutil::write(&home_file(&bed, "home-new.txt"), "new on home\n");
    std::fs::remove_file(leaf_file(&bed, "leaf-deletes.txt")).unwrap();
    testutil::write(&leaf_file(&bed, "leaf-new/x.txt"), "new here\n");
    let p = plan_of(&bed, &home, true);
    let f = work(&p).files.clone().unwrap();
    assert_eq!(work(&p).decision, per_file(&[]));
    assert_eq!(
        f.push.changes,
        lines(&["- leaf-deletes.txt", "+ leaf-new/", "+ leaf-new/x.txt"])
    );
    assert_eq!(
        f.pull.changes,
        lines(&["~ home-edits.txt", "+ home-new.txt"])
    );
    let r = yes(&bed, &home);
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    assert_eq!(read(&leaf_file(&bed, "home-edits.txt")), "v2 from home\n");
    assert_eq!(read(&leaf_file(&bed, "home-new.txt")), "new on home\n");
    assert!(!home_file(&bed, "leaf-deletes.txt").exists());
    assert_eq!(read(&home_file(&bed, "leaf-new/x.txt")), "new here\n");
    settled(&bed, &home);
}

#[test]
fn modified_against_deleted_brings_the_modified_copy_back_both_ways() {
    let (bed, home) = synced(FILES);
    std::fs::remove_file(leaf_file(&bed, "home-edits.txt")).unwrap();
    testutil::write(&home_file(&bed, "home-edits.txt"), "v2 from home\n");
    std::fs::remove_file(home_file(&bed, "other.txt")).unwrap();
    testutil::write(&leaf_file(&bed, "other.txt"), "v2 from the leaf\n");
    let p = plan_of(&bed, &home, true);
    let f = work(&p).files.clone().unwrap();
    assert_eq!(f.kept, lines(&["home-edits.txt", "other.txt"]));
    assert!(!p.blocked());
    assert_eq!(yes(&bed, &home).outcome, Outcome::Done);
    assert_eq!(read(&leaf_file(&bed, "home-edits.txt")), "v2 from home\n");
    assert_eq!(read(&home_file(&bed, "other.txt")), "v2 from the leaf\n");
    settled(&bed, &home);
}

/// The leaf deleted `dir/` while home added `dir/new.txt`: the new file is
/// kept on both sides, and `dir/` with it.
#[test]
fn a_directory_deleted_here_stays_for_a_file_home_added_in_it() {
    let (bed, home) = synced(FILES);
    std::fs::remove_dir_all(leaf_file(&bed, "dir")).unwrap();
    testutil::write(&home_file(&bed, "dir/new.txt"), "added on home\n");
    let p = plan_of(&bed, &home, true);
    let f = work(&p).files.clone().unwrap();
    assert_eq!(f.push.changes, lines(&["- dir/a.txt"]));
    assert_eq!(f.pull.changes, lines(&["+ dir/", "+ dir/new.txt"]));
    assert_eq!(yes(&bed, &home).outcome, Outcome::Done);
    assert_eq!(read(&leaf_file(&bed, "dir/new.txt")), "added on home\n");
    assert!(!home_file(&bed, "dir/a.txt").exists());
    assert!(!leaf_file(&bed, "dir/a.txt").exists());
    settled(&bed, &home);
}

/// Review R0-02: a directory one side deleted that the other side's
/// receiver keeps, since it holds what the unit does not sync (here the
/// root's excluded `target`), settles in one sync, both ways.
#[test]
fn a_deleted_directory_holding_excluded_content_settles_in_one_sync() {
    let (bed, home) = synced(&[("foo/x", "x\n"), ("bar/y", "y\n"), ("other.txt", "o\n")]);
    testutil::write(&home_file(&bed, "foo/target/junk"), "build output\n");
    testutil::write(&leaf_file(&bed, "bar/target/junk"), "build output\n");
    std::fs::remove_dir_all(leaf_file(&bed, "foo")).unwrap();
    std::fs::remove_dir_all(home_file(&bed, "bar")).unwrap();
    // Both changed, so the unit is per file.
    testutil::write(&home_file(&bed, "other.txt"), "o2\n");
    let p = plan_of(&bed, &home, true);
    assert_eq!(work(&p).decision, per_file(&[]), "{:#?}", work(&p));
    let r = yes(&bed, &home);
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    assert!(home_file(&bed, "foo/target/junk").exists());
    assert!(!home_file(&bed, "foo/x").exists());
    assert!(leaf_file(&bed, "bar/target/junk").exists());
    assert!(!leaf_file(&bed, "bar/y").exists());
    settled(&bed, &home);
}

fn conflicted() -> (Bed, Home) {
    let (bed, home) = synced(FILES);
    testutil::write(&home_file(&bed, "both.txt"), "home's v2\n");
    testutil::write(&leaf_file(&bed, "both.txt"), "the leaf's v2, longer\n");
    testutil::write(&home_file(&bed, "home-edits.txt"), "v2 from home\n");
    (bed, home)
}

/// Without an answer (`--yes`, or no terminal), a file conflict blocks the
/// whole sync: nothing written, not even a marker.
#[test]
fn an_open_file_conflict_blocks_and_nothing_is_written() {
    let (bed, home) = conflicted();
    let p = plan_of(&bed, &home, true);
    assert_eq!(work(&p).decision, per_file(&["both.txt"]));
    assert_eq!(work(&p).decision.label(), "per file (1 file conflict)");
    assert!(p.blocked());
    let f = work(&p).files.clone().unwrap();
    assert_eq!(f.sides.len(), 1);
    assert_eq!(f.sides[0].home.as_ref().map(|e| e.size), Some(10));
    assert_eq!(f.sides[0].leaf.as_ref().map(|e| e.size), Some(22));
    let before: Baseline = crate::baseline::store(&bed.leaf_dirs.state())
        .get("work")
        .unwrap()
        .unwrap();
    let r = yes(&bed, &home);
    match &r.outcome {
        Outcome::Blocked { why } => {
            assert!(
                why.iter().any(|w| w == "work: 1 file conflict: both.txt"),
                "{why:?}"
            )
        }
        o => panic!("{o:?}"),
    }
    assert_eq!(r.outcome.exit_code(), 2);
    assert!(r.applied.is_empty());
    assert_eq!(read(&leaf_file(&bed, "home-edits.txt")), "v1\n");
    assert!(leaf_markers(&bed).is_empty() && home_markers(&bed).is_empty());
    let after: Baseline = crate::baseline::store(&bed.leaf_dirs.state())
        .get("work")
        .unwrap()
        .unwrap();
    assert_eq!(before, after);
}

#[test]
fn taking_homes_copy_pulls_it_and_keeps_the_leafs_in_a_backup_here() {
    let (bed, home) = conflicted();
    let r = sync_with(&bed, &home, &taking(&[("both.txt", Take::Home)])).unwrap();
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    let a = r.applied.iter().find(|a| a.rel == "work").unwrap();
    let dir = a.backup.clone().expect("a backup run here");
    assert!(dir.starts_with(bed.leaf_dirs.backup().join("resolved")));
    assert_eq!(read(&dir.join("both.txt")), "the leaf's v2, longer\n");
    // A file the table pulled by itself is not kept: the leaf had not
    // changed it since the baseline.
    assert!(!dir.join("home-edits.txt").exists());
    assert_eq!(read(&leaf_file(&bed, "both.txt")), "home's v2\n");
    assert_eq!(read(&leaf_file(&bed, "home-edits.txt")), "v2 from home\n");
    settled(&bed, &home);
}

#[test]
fn taking_this_copy_pushes_it_and_home_keeps_its_own_in_the_push_backup() {
    let (bed, home) = conflicted();
    let r = sync_with(&bed, &home, &taking(&[("both.txt", Take::Leaf)])).unwrap();
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    let a = r.applied.iter().find(|a| a.rel == "work").unwrap();
    assert!(a.push.is_some() && a.backup.is_none());
    assert_eq!(
        read(&home_file(&bed, "both.txt")),
        "the leaf's v2, longer\n"
    );
    let kept = find(&bed.home_dirs.backup(), "both.txt").expect("push backup");
    assert_eq!(read(&kept), "home's v2\n");
    settled(&bed, &home);
}

/// Skip is not neutral: the rest of the unit goes, the skipped file is left
/// as it is on both sides, the baseline cannot take the fast path past it,
/// `status` shows it in red, and the next sync asks again.
#[test]
fn a_skipped_file_conflict_leaves_the_file_and_the_rest_goes() {
    let (bed, home) = conflicted();
    let skip = SyncOpts {
        skip_files: vec![FileRef {
            rel: "work".into(),
            path: "both.txt".into(),
        }],
        ..Default::default()
    };
    let r = sync_with(&bed, &home, &skip).unwrap();
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    assert_eq!(read(&leaf_file(&bed, "home-edits.txt")), "v2 from home\n");
    assert_eq!(
        read(&leaf_file(&bed, "both.txt")),
        "the leaf's v2, longer\n"
    );
    assert_eq!(read(&home_file(&bed, "both.txt")), "home's v2\n");
    let b: Baseline = crate::baseline::store(&bed.leaf_dirs.state())
        .get("work")
        .unwrap()
        .unwrap();
    let unresolved = crate::state::UnitState::Present("unresolved".into());
    assert_eq!((&b.leaf, &b.home), (&unresolved, &unresolved));
    let status = plan_of(&bed, &home, false);
    assert_eq!(work(&status).unresolved, lines(&["both.txt"]));
    let p = plan_of(&bed, &home, true);
    assert_eq!(work(&p).decision, per_file(&["both.txt"]), "asked again");
    // Answered now, it settles, and the red list goes.
    let r = sync_with(&bed, &home, &taking(&[("both.txt", Take::Leaf)])).unwrap();
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    settled(&bed, &home);
    assert!(work(&plan_of(&bed, &home, false)).unresolved.is_empty());
}

/// An answer or a skip naming no open file conflict is the plan having
/// changed under it: nothing is written.
#[test]
fn answers_that_name_no_file_conflict_block() {
    let (bed, home) = conflicted();
    let r = sync_with(&bed, &home, &taking(&[("keep.txt", Take::Leaf)])).unwrap();
    match &r.outcome {
        Outcome::Blocked { why } => assert!(
            why.iter()
                .any(|w| w.starts_with("work/keep.txt: answered as a file conflict")),
            "{why:?}"
        ),
        o => panic!("{o:?}"),
    }
    let skip = SyncOpts {
        skip_files: vec![FileRef {
            rel: "work".into(),
            path: "keep.txt".into(),
        }],
        ..Default::default()
    };
    let r = sync_with(&bed, &home, &skip).unwrap();
    assert!(matches!(r.outcome, Outcome::Blocked { .. }), "{r:#?}");
    // Beside a skip of the open conflict, a stale skip still blocks, for
    // itself (review R1A-05).
    let skip = SyncOpts {
        skip_files: ["both.txt", "keep.txt"]
            .iter()
            .map(|p| FileRef {
                rel: "work".into(),
                path: p.to_string(),
            })
            .collect(),
        ..Default::default()
    };
    let r = sync_with(&bed, &home, &skip).unwrap();
    match &r.outcome {
        Outcome::Blocked { why } => assert_eq!(
            why,
            &lines(&[
                "work/keep.txt: skipped as a file conflict, but it is none now; run \
                      `replicant sync` again"
            ])
        ),
        o => panic!("{o:?}"),
    }
    assert!(leaf_markers(&bed).is_empty());
    assert_eq!(read(&leaf_file(&bed, "home-edits.txt")), "v1\n");
}

/// The smallest skip (review R1A-04): one file changed on both sides and
/// nothing else. Only the baseline would change, so the unit still
/// applies: its skipped file is recorded, and `status` shows it in red.
#[test]
fn a_lone_skip_is_still_shown_unresolved() {
    let (bed, home) = synced(FILES);
    testutil::write(&home_file(&bed, "both.txt"), "home's v2\n");
    testutil::write(&leaf_file(&bed, "both.txt"), "the leaf's v2, longer\n");
    let skip = SyncOpts {
        skip_files: vec![FileRef {
            rel: "work".into(),
            path: "both.txt".into(),
        }],
        ..Default::default()
    };
    let r = sync_with(&bed, &home, &skip).unwrap();
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    assert_eq!(
        work(&plan_of(&bed, &home, false)).unresolved,
        lines(&["both.txt"])
    );
    assert_eq!(read(&home_file(&bed, "both.txt")), "home's v2\n");
}
