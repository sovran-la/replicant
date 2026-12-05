//! What a per-file unit's pull half keeps in the leaf's backup: the files
//! the person took home's copy of, and nothing else, also on a resume whose
//! marker names a backup run (review R1B-04); and how a run that holds a
//! copy is found, whatever the attempts after it do (rev 25).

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

/// Take home's `both.txt` with home's `Agree` failing, `answer` given: the
/// attempt is interrupted after both halves ran.
fn cut_at_agree(bed: &Bed, home: &Home, answer: &SyncOpts) -> SyncReport {
    use crate::daemon::wire::HomeRequest;
    let link = Faulty::new(inner(bed, home), Fault::None).on_call(Box::new(|r, _| match r {
        HomeRequest::Agree { rel, .. } if rel == "work" => {
            Err(crate::Error::Remote("injected: home went away".into()))
        }
        _ => Ok(()),
    }));
    let r = sync_over(bed, &link, answer);
    assert!(matches!(r.outcome, Outcome::Interrupted { .. }), "{r:#?}");
    r
}

/// Rev 25 (reviews E3B-01, E3B-02): an attempt that kept the leaf's copy
/// and then failed has its run named in the journal already; a resume that
/// takes nothing and is cut again leaves the marker naming that run (the
/// sweep spares it meanwhile); and once a later resume finishes, reporting
/// no run of its own, the journal still names the run holding the copy.
#[test]
fn a_run_an_attempt_kept_a_copy_in_is_named_whatever_follows() {
    use crate::daemon::journal::Journal;
    let (bed, home) = changed();
    let r = cut_at_agree(&bed, &home, &taking(&[("both.txt", Take::Home)]));
    assert!(r.applied.is_empty(), "no report: {r:#?}");
    let dir = leaf_markers(&bed)[0].backup.clone().expect("named");
    assert_eq!(read(&dir.join("both.txt")), "the leaf's, longer\n");
    assert!(journaled(&bed, &dir), "named although the attempt failed");
    // Nothing to answer now: what moved reads the same.
    cut_at_agree(&bed, &home, &SyncOpts::default());
    let m = leaf_markers(&bed);
    assert_eq!(m.len(), 1, "{m:#?}");
    assert_eq!(m[0].backup.as_ref(), Some(&dir), "still named (E3B-02)");
    let late = crate::now_secs() + 365 * 86_400;
    let j = Journal::at(bed.leaf_dirs.journal());
    let state = bed.leaf_dirs.state();
    let gone = crate::daemon::leaf::sweep::sweep(&bed.leaf_dirs.backup(), &state, &j, "l", late);
    assert_eq!(gone.unwrap(), 0, "an open marker's run is spared");
    let r = sync_with(&bed, &home, &SyncOpts::default()).unwrap();
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    assert_eq!(r.applied[0].backup, None, "this attempt kept nothing");
    assert!(leaf_markers(&bed).is_empty());
    assert_eq!(runs_holding(&bed, "work"), std::slice::from_ref(&dir));
    assert!(journaled(&bed, &dir), "found by its line (E3B-01)");
    assert_eq!(read(&dir.join("both.txt")), "the leaf's, longer\n");
    settled(&bed, &home);
}
