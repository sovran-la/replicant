//! What a per-file unit's pull half keeps in the leaf's backup: the files
//! the person took home's copy of, and nothing else, also on a resume whose
//! marker names a backup run (review R1B-04).

use super::resume::inner;
use super::*;
use crate::decide::Take;
use crate::native::tests_fixture::{Fault, Faulty};

const FILES: &[(&str, &str)] = &[
    ("pulled.txt", "v1\n"),
    ("both.txt", "v1\n"),
    ("gone.txt", "g1\n"),
];

/// Home changed `pulled.txt`, both changed `both.txt` differently.
fn changed() -> (Bed, Home) {
    let (bed, home) = synced(FILES);
    testutil::write(&home_file(&bed, "pulled.txt"), "v2 from home\n");
    testutil::write(&home_file(&bed, "both.txt"), "home's\n");
    testutil::write(&leaf_file(&bed, "both.txt"), "the leaf's, longer\n");
    (bed, home)
}

/// A plain pull beside a taken file deletes what home deleted, and keeps
/// only the taken file (review R1B-05, M21).
#[test]
fn a_pulled_deletion_beside_a_taken_file_is_not_kept() {
    let (bed, home) = changed();
    std::fs::remove_file(home_file(&bed, "gone.txt")).unwrap();
    let r = sync_with(&bed, &home, &taking(&[("both.txt", Take::Home)])).unwrap();
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    let dir = r.applied[0].backup.clone().expect("a backup run");
    assert_eq!(read(&dir.join("both.txt")), "the leaf's, longer\n");
    assert!(!leaf_file(&bed, "gone.txt").exists(), "deleted here too");
    assert_eq!(find(&dir, "gone.txt"), None, "not taken: not kept");
    assert_eq!(find(&dir, "pulled.txt"), None, "not taken: not kept");
    assert_eq!(read(&leaf_file(&bed, "pulled.txt")), "v2 from home\n");
    settled(&bed, &home);
}

/// A run that took home's copy is cut before its pull half wrote anything;
/// the resume takes this leaf's copy instead. Its marker still names the
/// backup run, but nothing is taken now: the plain pull of `pulled.txt`
/// keeps nothing (review R1B-04).
#[test]
fn a_resume_that_takes_nothing_keeps_nothing() {
    let (bed, home) = changed();
    let link = Faulty::new(inner(&bed, &home), Fault::CutAfter(0, 0)).at("work");
    let r = sync_over(&bed, &link, &taking(&[("both.txt", Take::Home)]));
    assert!(matches!(r.outcome, Outcome::Interrupted { .. }), "{r:#?}");
    let dir = leaf_markers(&bed)[0].backup.clone().expect("named");
    let r = sync_with(&bed, &home, &taking(&[("both.txt", Take::Leaf)])).unwrap();
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    // Nor says it kept anything there (review E2B-05).
    assert_eq!(r.applied[0].backup, None, "{r:#?}");
    let log = home.log(&Default::default()).unwrap();
    let named = format!(" backup:{}", dir.display());
    assert!(log.iter().all(|l| !l.detail.contains(&named)), "{log:#?}");
    assert_eq!(read(&leaf_file(&bed, "pulled.txt")), "v2 from home\n");
    assert_eq!(read(&home_file(&bed, "both.txt")), "the leaf's, longer\n");
    assert_eq!(find(&dir, "pulled.txt"), None, "not taken: not kept");
    assert!(leaf_markers(&bed).is_empty());
    settled(&bed, &home);
}
