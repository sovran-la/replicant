//! Review E2B-01 under rev 25's two rules: each attempt that takes home's
//! copy keeps the leaf's copy in a run of its own, made when it begins and
//! never one an earlier attempt made, whether the take is per file or
//! whole; each run is named in this leaf's journal as its first copy is
//! kept, whatever the attempt then does; and a backup that cannot keep the
//! copy stops the unit, the leaf's copy left as is.

use super::resume::inner;
use super::*;
use crate::daemon::journal::Journal;
use crate::daemon::leaf::sweep::{KEEP_DAYS, sweep};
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
/// baseline is written, and the run the attempt kept the leaf's copy in,
/// which the marker names, is returned.
fn take_cut_at_agree(bed: &Bed, home: &Home) -> PathBuf {
    let link = Faulty::new(inner(bed, home), Fault::None).on_call(Box::new(|r, _| match r {
        HomeRequest::Agree { rel, .. } if rel == "work" => {
            Err(crate::Error::Remote("injected: home went away".into()))
        }
        _ => Ok(()),
    }));
    let r = sync_over(bed, &link, &taking(&[("both.txt", Take::Home)]));
    assert!(matches!(r.outcome, Outcome::Interrupted { .. }), "{r:#?}");
    assert!(r.applied.is_empty(), "no report names the run: {r:#?}");
    assert_eq!(read(&leaf_file(bed, "both.txt")), "home's\n", "pulled");
    let dir = leaf_markers(bed)[0]
        .backup
        .clone()
        .expect("the marker names the run");
    assert!(journaled(bed, &dir), "named as its first copy was kept");
    dir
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

/// Take home's `both.txt` again: done, its run of its own returned.
fn take_home(bed: &Bed, home: &Home) -> PathBuf {
    let r = sync_with(bed, home, &taking(&[("both.txt", Take::Home)])).unwrap();
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    let dir = r.applied[0].backup.clone().expect("this attempt's run");
    assert!(journaled(bed, &dir));
    dir
}

/// The E2B-01 sequence: take, stop before the baseline, re-edit, resume,
/// take again. L1 stays in the first run, L2 goes in the second.
#[test]
fn a_resumed_take_keeps_the_newer_edit_in_a_run_of_its_own() {
    let (bed, home) = both_changed();
    let a = take_cut_at_agree(&bed, &home);
    assert_eq!(read(&a.join("both.txt")), "L1: the leaf's\n");
    edit(&bed, "L2: new work, keep me\n");
    asks_again(&bed, &home);
    let b = take_home(&bed, &home);
    assert_ne!(a, b, "never the earlier attempt's run");
    assert_eq!(read(&a.join("both.txt")), "L1: the leaf's\n");
    assert_eq!(read(&b.join("both.txt")), "L2: new work, keep me\n");
    assert_eq!(runs_holding(&bed, "work"), [a.clone(), b.clone()]);
    assert!(journaled(&bed, &a) && journaled(&bed, &b));
    assert_eq!(read(&leaf_file(&bed, "both.txt")), "home's\n");
    assert!(leaf_markers(&bed).is_empty(), "{:#?}", leaf_markers(&bed));
    settled(&bed, &home);
}

#[test]
fn every_take_keeps_its_copy_in_a_run_of_its_own() {
    let (bed, home) = both_changed();
    let a = take_cut_at_agree(&bed, &home);
    edit(&bed, "L2\n");
    asks_again(&bed, &home);
    let b = take_cut_at_agree(&bed, &home);
    edit(&bed, "L3\n");
    asks_again(&bed, &home);
    let c = take_home(&bed, &home);
    assert_eq!(
        runs_holding(&bed, "work"),
        [a.clone(), b.clone(), c.clone()]
    );
    for (dir, text) in [(&a, "L1: the leaf's\n"), (&b, "L2\n"), (&c, "L3\n")] {
        assert_eq!(read(&dir.join("both.txt")), text);
        assert_eq!(find(dir, "pulled.txt"), None, "not taken: not kept");
    }
    assert_eq!(read(&leaf_file(&bed, "both.txt")), "home's\n");
    settled(&bed, &home);
}

/// Review R5-01: a copy kept late is kept 14 days from its own keep, not
/// from the first attempt's. The first attempt is aged 20 days (its run
/// named so, and the marker), as if the resume came that much later.
#[test]
fn a_copy_kept_late_is_kept_14_days_from_its_own_keep() {
    let (bed, home) = both_changed();
    let first = take_cut_at_agree(&bed, &home);
    let now = crate::now_secs();
    let day = 86_400;
    let aged = bed
        .leaf_dirs
        .backup()
        .join(crate::plan::apply::RESOLVED)
        .join(crate::timefmt::compact(now - 20 * day));
    std::fs::rename(first.parent().unwrap(), &aged).unwrap();
    let a = aged.join("work");
    let mut m = leaf_markers(&bed).remove(0);
    m.backup = Some(a.clone());
    crate::marker::store(&bed.leaf_dirs.state())
        .put(&m)
        .unwrap();
    let swept = |at: u64| {
        let j = Journal::at(bed.leaf_dirs.journal());
        sweep(
            &bed.leaf_dirs.backup(),
            &bed.leaf_dirs.state(),
            &j,
            "leaf",
            at,
        )
        .unwrap()
    };
    assert_eq!(swept(now), 0, "named by the open marker: spared");
    edit(&bed, "L2: kept 20 days after the first\n");
    asks_again(&bed, &home);
    let b = take_home(&bed, &home);
    assert_eq!(
        read(&b.join("both.txt")),
        "L2: kept 20 days after the first\n"
    );
    assert_eq!(swept(now), 1, "the first run, 20 days old, no marker now");
    assert!(!a.exists());
    assert_eq!(swept(now + (KEEP_DAYS - 1) * day), 0);
    assert_eq!(
        read(&b.join("both.txt")),
        "L2: kept 20 days after the first\n"
    );
    assert_eq!(swept(now + (KEEP_DAYS + 1) * day), 1);
    assert!(!b.exists());
}

/// The whole-take twin: the unit taken whole under the per-file marker,
/// whose first run already holds `both.txt`. Guardrail 6 holds the resumed
/// pull until the person lets it replace what changed here; what it
/// replaces is kept in the whole take's own run.
#[test]
fn a_whole_take_after_a_per_file_one_keeps_the_newer_edit_in_its_own_run() {
    let (bed, home) = both_changed();
    let a = take_cut_at_agree(&bed, &home);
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
    let b = r.applied[0].backup.clone().expect("the whole take's run");
    assert_ne!(a, b);
    assert_eq!(read(&a.join("both.txt")), "L1: the leaf's\n");
    assert_eq!(read(&b.join("both.txt")), "L2: new work, keep me\n");
    assert!(journaled(&bed, &a) && journaled(&bed, &b));
    assert_eq!(read(&leaf_file(&bed, "both.txt")), "home's\n");
    settled(&bed, &home);
}

/// A run that cannot be named in the journal keeps nothing: the unit
/// stops, saying why, the leaf's copy and the markers left as they were;
/// once it can, the next take keeps it.
#[test]
fn a_take_whose_copy_cannot_be_kept_stops_and_leaves_the_leafs_copy() {
    let (bed, home) = both_changed();
    let a = take_cut_at_agree(&bed, &home);
    edit(&bed, "L2: new work, keep me\n");
    let journal = bed.leaf_dirs.journal();
    let mode = |m: u32| std::fs::set_permissions(&journal, std::fs::Permissions::from_mode(m));
    mode(0o444).unwrap();
    let r = sync_with(&bed, &home, &taking(&[("both.txt", Take::Home)])).unwrap();
    mode(0o644).unwrap();
    match &r.outcome {
        Outcome::Interrupted { rel, why, .. } => {
            assert_eq!(rel, "work");
            assert!(why.contains("could not back up both.txt"), "{why}");
            assert!(why.contains("named in the journal"), "{why}");
        }
        o => panic!("{o:#?}"),
    }
    assert_eq!(
        read(&leaf_file(&bed, "both.txt")),
        "L2: new work, keep me\n"
    );
    assert_eq!(read(&a.join("both.txt")), "L1: the leaf's\n");
    assert_eq!(
        runs_holding(&bed, "work"),
        std::slice::from_ref(&a),
        "nothing unnamed"
    );
    let m = leaf_markers(&bed);
    assert!(m.len() == 1 && m[0].per_file, "{m:#?}");
    asks_again(&bed, &home);
    let b = take_home(&bed, &home);
    assert_eq!(read(&b.join("both.txt")), "L2: new work, keep me\n");
    settled(&bed, &home);
}
