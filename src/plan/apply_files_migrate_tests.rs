//! A baseline without usable manifests decides its unit whole, once (brief
//! D4); what moves while a per-file sync runs is carried, never lost
//! (review R0-01); and what a person confirmed is what applies (the digest).

use super::*;
use crate::daemon::wire::HomeRequest;
use crate::decide::{Resolution, Take};
use crate::native::tests_fixture::{Fault, Faulty};
use crate::testutil::InProcess;

const FILES: &[(&str, &str)] = &[("a.txt", "a1\n"), ("b.txt", "b1\n"), ("c.txt", "c1\n")];

fn files_dir(bed: &Bed) -> PathBuf {
    bed.leaf_dirs.state().join("baseline-files")
}

/// Both sides changed different files.
fn both_changed(bed: &Bed) {
    testutil::write(&leaf_file(bed, "a.txt"), "a2 from the leaf\n");
    testutil::write(&home_file(bed, "b.txt"), "b2 from home\n");
}

fn whole_conflict(bed: &Bed, home: &Home, why_ends: &str) {
    let p = plan_of(bed, home, true);
    let w = work(&p);
    match &w.decision {
        Decision::Conflict { why } => assert!(
            why.starts_with("both changed since baseline; decided whole: ")
                && why.ends_with(why_ends),
            "{why}"
        ),
        d => panic!("{d:?}"),
    }
    assert!(w.resolvable);
}

/// A baseline an older replicant wrote has no manifests: decided whole, the
/// plan saying why; taking a side writes a baseline that has them, so the
/// next such sync is per file.
#[test]
fn no_manifests_decide_whole_once_and_the_next_baseline_carries_them() {
    let (bed, home) = synced(FILES);
    std::fs::remove_dir_all(files_dir(&bed)).unwrap();
    both_changed(&bed);
    whole_conflict(&bed, &home, "its baseline has no file manifests");
    let take = SyncOpts {
        resolve: vec![Resolution {
            rel: "work".into(),
            take: Take::Leaf,
            path: None,
        }],
        ..Default::default()
    };
    let r = sync_with(&bed, &home, &take).unwrap();
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    assert!(has_files(&bed));
    testutil::next_second();
    both_changed(&bed);
    testutil::write(&home_file(&bed, "c.txt"), "c2 from home\n");
    let p = plan_of(&bed, &home, true);
    assert_eq!(work(&p).decision, per_file(&[]));
}

#[test]
fn corrupt_other_version_and_other_baseline_manifests_decide_whole() {
    let (bed, home) = synced(FILES);
    both_changed(&bed);
    let only = || {
        let unit_dir = std::fs::read_dir(files_dir(&bed))
            .unwrap()
            .next()
            .unwrap()
            .unwrap();
        std::fs::read_dir(unit_dir.path())
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path()
    };
    let file = only();
    let good = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, "{torn").unwrap();
    whole_conflict(
        &bed,
        &home,
        "are unreadable: key must be a string at line 1 column 2",
    );
    std::fs::write(&file, good.replace("\"version\":1", "\"version\":2")).unwrap();
    whole_conflict(&bed, &home, "are version 2, and this build reads 1");
    std::fs::write(&file, good.replace("\"at\":", "\"at\":1")).unwrap();
    whole_conflict(&bed, &home, "belong to another baseline");
    std::fs::write(&file, good).unwrap();
    assert_eq!(work(&plan_of(&bed, &home, true)).decision, per_file(&[]));
}

/// An interrupted per-file sync whose manifests are gone is a whole
/// conflict the person may answer; taking a side ends it, both markers
/// with it.
#[test]
fn a_per_file_marker_without_manifests_is_a_resolvable_whole_conflict() {
    let (bed, home) = synced(FILES);
    both_changed(&bed);
    let inner = InProcess {
        home: &home,
        host: "leaf".into(),
        home_dir: bed.leaf_hd.clone(),
    };
    let link = Faulty::new(inner, Fault::CutAfter(0, 0)).at("work");
    let r = sync_over(&bed, &link, &SyncOpts::default());
    assert!(matches!(r.outcome, Outcome::Interrupted { .. }), "{r:#?}");
    std::fs::remove_dir_all(files_dir(&bed)).unwrap();
    let p = plan_of(&bed, &home, true);
    let w = work(&p);
    assert!(
        matches!(&w.decision, Decision::Conflict { why } if why.contains("an interrupted per-file sync")),
        "{w:#?}"
    );
    assert!(w.resolvable);
    let take = SyncOpts {
        resolve: vec![Resolution {
            rel: "work".into(),
            take: Take::Leaf,
            path: None,
        }],
        ..Default::default()
    };
    let r = sync_with(&bed, &home, &take).unwrap();
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    assert!(leaf_markers(&bed).is_empty() && home_markers(&bed).is_empty());
    assert_eq!(read(&home_file(&bed, "a.txt")), "a2 from the leaf\n");
    settled(&bed, &home);
}

/// Review R0-01: a file the push half sent, edited here before the unit was
/// hashed again, must not be taken for agreed. Its baseline cannot take the
/// fast path, and once home changes it too, it is a file conflict, not a
/// pull over the edit.
#[test]
fn an_edit_after_a_file_was_sent_is_never_pulled_over() {
    let (bed, home) = synced(FILES);
    both_changed(&bed);
    let a = leaf_file(&bed, "a.txt");
    let link = Faulty::new(
        InProcess {
            home: &home,
            host: "leaf".into(),
            home_dir: bed.leaf_hd.clone(),
        },
        Fault::None,
    )
    .on_call(Box::new(move |r, _| {
        if matches!(r, HomeRequest::Rehash { rel, .. } if rel == "work") {
            std::fs::write(&a, "a3, edited after it was sent\n").unwrap();
        }
        Ok(())
    }));
    let r = sync_over(&bed, &link, &SyncOpts::default());
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    let b: Baseline = crate::baseline::store(&bed.leaf_dirs.state())
        .get("work")
        .unwrap()
        .unwrap();
    assert_eq!(
        b.leaf,
        crate::state::UnitState::Present("unresolved".into())
    );
    testutil::next_second();
    testutil::write(&home_file(&bed, "a.txt"), "a4 from home, later\n");
    let p = plan_of(&bed, &home, true);
    assert_eq!(work(&p).decision, per_file(&["a.txt"]), "{:#?}", work(&p));
    assert!(matches!(yes(&bed, &home).outcome, Outcome::Blocked { .. }));
    assert_eq!(
        read(&leaf_file(&bed, "a.txt")),
        "a3, edited after it was sent\n"
    );
}

/// A path neither half moves, edited while the sync runs, keeps its old
/// entries and goes over next time.
#[test]
fn a_live_edit_elsewhere_is_carried_next_time() {
    let (bed, home) = synced(FILES);
    both_changed(&bed);
    let c = leaf_file(&bed, "c.txt");
    let link = Faulty::new(
        InProcess {
            home: &home,
            host: "leaf".into(),
            home_dir: bed.leaf_hd.clone(),
        },
        Fault::None,
    )
    .on_call(Box::new(move |r, _| {
        if matches!(r, HomeRequest::Rehash { rel, .. } if rel == "work") {
            std::fs::write(&c, "c2, edited during the sync\n").unwrap();
        }
        Ok(())
    }));
    assert_eq!(
        sync_over(&bed, &link, &SyncOpts::default()).outcome,
        Outcome::Done
    );
    let p = plan_of(&bed, &home, true);
    assert_eq!(
        work(&p).files.as_ref().unwrap().push.changes,
        lines(&["~ c.txt"])
    );
    assert_eq!(yes(&bed, &home).outcome, Outcome::Done);
    assert_eq!(
        read(&home_file(&bed, "c.txt")),
        "c2, edited during the sync\n"
    );
    settled(&bed, &home);
}

/// Between the plan and the unit's first write, home changed a path the
/// push half was to delete: the unit stops with nothing of it written.
#[test]
fn a_half_that_changed_since_the_plan_writes_nothing() {
    let (bed, home) = synced(FILES);
    std::fs::remove_file(leaf_file(&bed, "c.txt")).unwrap();
    testutil::write(&home_file(&bed, "b.txt"), "b2 from home\n");
    let c = home_file(&bed, "c.txt");
    let manifests = std::sync::atomic::AtomicUsize::new(0);
    let link = Faulty::new(
        InProcess {
            home: &home,
            host: "leaf".into(),
            home_dir: bed.leaf_hd.clone(),
        },
        Fault::None,
    )
    .on_call(Box::new(move |r, _| {
        if matches!(r, HomeRequest::Manifest { rel, .. } if rel == "work")
            && manifests.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 1
        {
            std::fs::write(&c, "c2, home's edit after the plan\n").unwrap();
        }
        Ok(())
    }));
    let r = sync_over(&bed, &link, &SyncOpts::default());
    assert!(
        matches!(&r.outcome, Outcome::Failed { why, .. } if why.contains("changed since the plan")),
        "{r:#?}"
    );
    assert!(leaf_markers(&bed).is_empty() && home_markers(&bed).is_empty());
    assert_eq!(
        read(&home_file(&bed, "c.txt")),
        "c2, home's edit after the plan\n"
    );
    assert_eq!(read(&leaf_file(&bed, "b.txt")), "b1\n");
}

/// The digest counts each half's deletions per side: one more on either
/// side stops a confirmed sync; an edit to a file a half carries does not.
#[test]
fn the_digest_counts_each_sides_deletions_not_edits() {
    let (bed, home) = synced(FILES);
    both_changed(&bed);
    let digest = plan_of(&bed, &home, true).digest();
    testutil::write(&leaf_file(&bed, "a.txt"), "a2, edited again before y\n");
    assert_eq!(plan_of(&bed, &home, true).digest(), digest);
    std::fs::remove_file(home_file(&bed, "c.txt")).unwrap();
    let deleted_on_home = plan_of(&bed, &home, true).digest();
    assert_ne!(deleted_on_home, digest, "a pull-half deletion");
    let confirmed = SyncOpts {
        expect: Some(digest),
        ..Default::default()
    };
    let r = sync_with(&bed, &home, &confirmed).unwrap();
    assert_eq!(r.outcome, Outcome::Changed);
    assert!(leaf_file(&bed, "c.txt").exists());
    testutil::write(&home_file(&bed, "c.txt"), "c1\n");
    std::fs::remove_file(leaf_file(&bed, "b.txt")).unwrap();
    std::fs::remove_file(leaf_file(&bed, "c.txt")).unwrap();
    let p = plan_of(&bed, &home, true);
    assert_ne!(p.digest(), deleted_on_home, "a push-half deletion");
    let confirmed = SyncOpts {
        expect: Some(p.digest()),
        ..Default::default()
    };
    assert_eq!(
        sync_with(&bed, &home, &confirmed).unwrap().outcome,
        Outcome::Done
    );
}
