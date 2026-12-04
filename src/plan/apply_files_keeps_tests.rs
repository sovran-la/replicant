//! Review E2B-01: a take of home's copy that resumes into the backup run an
//! interrupted take named keeps the leaf's newer copy beside the earlier
//! one (`<name>.~2`, `.~3`, …), whether the take is per file or whole; and
//! a backup that cannot keep it stops the unit, the leaf's copy left as is.

use super::resume::inner;
use super::*;
use crate::daemon::wire::HomeRequest;
use crate::decide::{FileConflict, Resolution, Take};
use crate::native::tests_fixture::{Fault, Faulty};
use std::os::unix::fs::PermissionsExt as _;

/// `both.txt` changed on both sides; home also changed `pulled.txt`.
fn both_changed() -> (Bed, Home) {
    let (bed, home) = synced(&[("pulled.txt", "v1\n"), ("both.txt", "v1\n")]);
    testutil::write(&home_file(&bed, "pulled.txt"), "v2 from home\n");
    testutil::write(&home_file(&bed, "both.txt"), "home's\n");
    testutil::write(&leaf_file(&bed, "both.txt"), "L1: the leaf's\n");
    (bed, home)
}

/// The person edits the leaf's `both.txt` again, as an editor saves it.
fn edit(bed: &Bed, text: &str) {
    testutil::next_second();
    std::fs::remove_file(leaf_file(bed, "both.txt")).unwrap();
    testutil::write(&leaf_file(bed, "both.txt"), text);
}

/// Take home's `both.txt`, home's `Agree` failing: both halves run, no
/// baseline is written, and the marker names the backup run.
fn take_cut_at_agree(bed: &Bed, home: &Home) -> PathBuf {
    let link = Faulty::new(inner(bed, home), Fault::None).on_call(Box::new(|r, _| match r {
        HomeRequest::Agree { rel, .. } if rel == "work" => {
            Err(crate::Error::Remote("injected: home went away".into()))
        }
        _ => Ok(()),
    }));
    let r = sync_over(bed, &link, &taking(&[("both.txt", Take::Home)]));
    assert!(matches!(r.outcome, Outcome::Interrupted { .. }), "{r:#?}");
    assert_eq!(read(&leaf_file(bed, "both.txt")), "home's\n", "pulled");
    leaf_markers(bed)[0]
        .backup
        .clone()
        .expect("the marker names the run")
}

/// The resume asks again about `both.txt`, guardrail 6 not in the way.
fn asks_again(bed: &Bed, home: &Home) {
    let p = plan_of(bed, home, true);
    assert_eq!(
        work(&p).decision,
        Decision::PerFile {
            resumed: true,
            conflicts: vec![FileConflict {
                path: "both.txt".into(),
                take: None
            }]
        },
        "{:#?}",
        work(&p)
    );
    assert!(work(&p).refusals.is_empty(), "{:#?}", work(&p));
}

fn take_home(bed: &Bed, home: &Home) -> SyncReport {
    sync_with(bed, home, &taking(&[("both.txt", Take::Home)])).unwrap()
}

#[test]
fn a_resumed_take_keeps_the_newer_edit_beside_the_first() {
    let (bed, home) = both_changed();
    let dir = take_cut_at_agree(&bed, &home);
    assert_eq!(read(&dir.join("both.txt")), "L1: the leaf's\n");
    edit(&bed, "L2: new work, keep me\n");
    asks_again(&bed, &home);
    let r = take_home(&bed, &home);
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    assert_eq!(r.applied[0].backup.as_ref(), Some(&dir), "the marker's run");
    assert_eq!(read(&dir.join("both.txt")), "L1: the leaf's\n");
    assert_eq!(read(&dir.join("both.txt.~2")), "L2: new work, keep me\n");
    assert_eq!(read(&leaf_file(&bed, "both.txt")), "home's\n");
    assert!(leaf_markers(&bed).is_empty(), "{:#?}", leaf_markers(&bed));
    settled(&bed, &home);
}

#[test]
fn a_third_take_keeps_its_copy_under_the_next_name() {
    let (bed, home) = both_changed();
    let dir = take_cut_at_agree(&bed, &home);
    edit(&bed, "L2\n");
    asks_again(&bed, &home);
    assert_eq!(take_cut_at_agree(&bed, &home), dir, "the same run");
    // Named by the open marker: never swept, its newer copies with it.
    let journal = crate::daemon::journal::Journal::at(bed.leaf_dirs.state().join("j.jsonl"));
    let late = crate::now_secs() + 365 * 86_400;
    let gone = crate::daemon::leaf::sweep::sweep(
        &bed.leaf_dirs.backup(),
        &bed.leaf_dirs.state(),
        &journal,
        "leaf",
        late,
    );
    assert_eq!(gone.unwrap(), 0);
    assert_eq!(read(&dir.join("both.txt.~2")), "L2\n");
    edit(&bed, "L3\n");
    asks_again(&bed, &home);
    assert_eq!(take_home(&bed, &home).outcome, Outcome::Done);
    assert_eq!(read(&dir.join("both.txt")), "L1: the leaf's\n");
    assert_eq!(read(&dir.join("both.txt.~2")), "L2\n");
    assert_eq!(read(&dir.join("both.txt.~3")), "L3\n");
    assert_eq!(read(&leaf_file(&bed, "both.txt")), "home's\n");
    settled(&bed, &home);
}

/// The whole-take twin: the unit taken whole under the per-file marker,
/// whose run already holds `both.txt`. Guardrail 6 holds the resumed pull
/// until the person lets it replace what changed here; what it replaces is
/// still kept.
#[test]
fn a_whole_take_into_the_markers_run_keeps_the_newer_edit_too() {
    let (bed, home) = both_changed();
    let dir = take_cut_at_agree(&bed, &home);
    edit(&bed, "L2: new work, keep me\n");
    std::fs::remove_dir_all(bed.leaf_dirs.state().join("baseline-files")).unwrap();
    assert!(work(&plan_of(&bed, &home, true)).resolvable);
    let whole = SyncOpts {
        resolve: vec![Resolution {
            rel: "work".into(),
            take: Take::Home,
            path: None,
        }],
        ..Default::default()
    };
    let r = sync_with(&bed, &home, &whole).unwrap();
    assert!(matches!(r.outcome, Outcome::Blocked { .. }), "{r:#?}");
    let whole = SyncOpts {
        confirm_delete: vec!["work".into()],
        ..whole
    };
    let r = sync_with(&bed, &home, &whole).unwrap();
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    assert_eq!(r.applied[0].backup.as_ref(), Some(&dir), "the marker's run");
    assert_eq!(read(&dir.join("both.txt")), "L1: the leaf's\n");
    assert_eq!(read(&dir.join("both.txt.~2")), "L2: new work, keep me\n");
    assert_eq!(read(&leaf_file(&bed, "both.txt")), "home's\n");
    settled(&bed, &home);
}

/// A run the copy cannot be kept in: the unit stops, saying why, the
/// leaf's copy and the markers left as they were; once it can, the next
/// take keeps it.
#[test]
fn a_take_whose_copy_cannot_be_kept_stops_and_leaves_the_leafs_copy() {
    let (bed, home) = both_changed();
    let dir = take_cut_at_agree(&bed, &home);
    edit(&bed, "L2: new work, keep me\n");
    let mode = |m: u32| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(m));
    mode(0o555).unwrap();
    let r = take_home(&bed, &home);
    mode(0o755).unwrap();
    match &r.outcome {
        Outcome::Interrupted { rel, why, .. } => {
            assert_eq!(rel, "work");
            assert!(why.contains("could not back up both.txt"), "{why}");
        }
        o => panic!("{o:#?}"),
    }
    assert_eq!(
        read(&leaf_file(&bed, "both.txt")),
        "L2: new work, keep me\n"
    );
    assert_eq!(read(&dir.join("both.txt")), "L1: the leaf's\n");
    assert_eq!(find(&dir, "both.txt.~2"), None);
    let m = leaf_markers(&bed);
    assert!(m.len() == 1 && m[0].per_file, "{m:#?}");
    assert_eq!(m[0].backup.as_ref(), Some(&dir));
    asks_again(&bed, &home);
    assert_eq!(take_home(&bed, &home).outcome, Outcome::Done);
    assert_eq!(read(&dir.join("both.txt.~2")), "L2: new work, keep me\n");
    settled(&bed, &home);
}
