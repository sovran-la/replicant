//! Review E3B-03: apply decides both halves again and holds each to the
//! target the plan saw. A taken file edited between the sync's plan and
//! apply leaves the change lists as they were, so only that check stops
//! the unit: nothing of it is written, and the edit stays.

use super::resume::inner;
use super::*;
use crate::daemon::wire::HomeRequest;
use crate::decide::Take;
use crate::native::tests_fixture::{Fault, Faulty};
use std::sync::atomic::{AtomicUsize, Ordering};

/// `both.txt` changed on both sides, the same length on neither.
fn both_changed() -> (Bed, Home) {
    let (bed, home) = synced(&[("pulled.txt", "v1\n"), ("both.txt", "v1\n")]);
    testutil::write(&home_file(&bed, "pulled.txt"), "v2 from home\n");
    testutil::write(&home_file(&bed, "both.txt"), "home's\n");
    testutil::write(&leaf_file(&bed, "both.txt"), "the leaf's, longer\n");
    (bed, home)
}

/// Sync taking `take`'s `both.txt`, `edit` run as home is asked for the
/// unit's manifest the `at`th time: 0, the sync's plan, once it walked this
/// leaf's side; 1, apply, before home walks its side again.
fn sync_editing(
    bed: &Bed,
    home: &Home,
    take: Take,
    at: usize,
    edit: &(dyn Fn() + Sync),
) -> SyncReport {
    let seen = AtomicUsize::new(0);
    let link = Faulty::new(inner(bed, home), Fault::None).on_call(Box::new(|r, _| {
        if matches!(r, HomeRequest::Manifest { rel, .. } if rel == "work")
            && seen.fetch_add(1, Ordering::SeqCst) == at
        {
            testutil::next_second();
            edit();
        }
        Ok(())
    }));
    let r = sync_over(bed, &link, &taking(&[("both.txt", take)]));
    assert_eq!(seen.load(Ordering::SeqCst), 2, "the plan's, then apply's");
    r
}

fn nothing_written(bed: &Bed, r: &SyncReport) {
    match &r.outcome {
        Outcome::Failed { rel, why } => {
            assert_eq!(rel, "work");
            assert!(why.contains("changed since the plan"), "{why}");
        }
        o => panic!("{o:#?}"),
    }
    assert!(leaf_markers(bed).is_empty(), "{:#?}", leaf_markers(bed));
    assert!(home_markers(bed).is_empty(), "{:#?}", home_markers(bed));
    assert_eq!(read(&leaf_file(bed, "pulled.txt")), "v1\n", "not pulled");
}

/// Home's copy taken; the leaf's copy, which the pull half would replace,
/// edited after the plan (M17).
#[test]
fn a_taken_leaf_file_edited_after_the_plan_stops_the_unit() {
    let (bed, home) = both_changed();
    let leaf = leaf_file(&bed, "both.txt");
    let r = sync_editing(&bed, &home, Take::Home, 0, &|| {
        testutil::write(&leaf, "the leaf's, edited\n")
    });
    nothing_written(&bed, &r);
    assert_eq!(read(&leaf), "the leaf's, edited\n");
    assert!(runs_holding(&bed, "work").is_empty(), "nothing kept");
}

/// The leaf's copy taken; home's copy, which the push half would replace,
/// edited on home after the plan (M18).
#[test]
fn a_taken_home_file_edited_after_the_plan_stops_the_unit() {
    let (bed, home) = both_changed();
    let on_home = home_file(&bed, "both.txt");
    let r = sync_editing(&bed, &home, Take::Leaf, 1, &|| {
        testutil::write(&on_home, "home's, edited\n")
    });
    nothing_written(&bed, &r);
    assert_eq!(read(&on_home), "home's, edited\n");
    assert!(home.pushes().unwrap().is_empty(), "no push run");
}
