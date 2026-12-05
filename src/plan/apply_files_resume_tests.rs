//! An interrupted per-file sync resumes per file, never whole in one
//! direction and never as a conflict (brief D5): each half stopped, the
//! push half's run reported when the pull half fails (review R0-07), a
//! `Settle` that fails after the baseline is written (R0-03), home's marker
//! only when the push half moves (R0-04), and guardrail 6 on the resumed
//! pull half.

use super::*;
use crate::daemon::wire::HomeRequest;
use crate::decide::Take;
use crate::marker::{Direction, PER_FILE_VERSION};
use crate::native::tests_fixture::{Fault, Faulty};
use crate::testutil::InProcess;

pub(crate) const FILES: &[(&str, &str)] = &[
    ("pushed.txt", "v1\n"),
    ("pulled.txt", "v1\n"),
    ("both.txt", "v1\n"),
    ("quiet.txt", "q\n"),
];

pub(crate) fn inner<'a>(bed: &Bed, home: &'a Home) -> InProcess<'a> {
    InProcess {
        home,
        host: "leaf".into(),
        home_dir: bed.leaf_hd.clone(),
    }
}

/// Both halves have work: the leaf changed `pushed.txt`, home `pulled.txt`.
pub(crate) fn two_ways() -> (Bed, Home) {
    let (bed, home) = synced(FILES);
    testutil::write(&leaf_file(&bed, "pushed.txt"), "v2 from the leaf\n");
    testutil::write(&home_file(&bed, "pulled.txt"), "v2 from home\n");
    (bed, home)
}

pub(crate) fn resumes_and_settles(bed: &Bed, home: &Home) {
    let p = plan_of(bed, home, true);
    let w = work(&p);
    assert_eq!(
        w.decision,
        Decision::PerFile {
            resumed: true,
            conflicts: vec![]
        },
        "resumed per file, not a conflict: {w:#?}"
    );
    assert_eq!(w.decision.label(), "resume per file");
    let r = yes(bed, home);
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    assert!(r.applied.iter().any(|a| a.rel == "work" && a.resumed));
    assert_eq!(read(&home_file(bed, "pushed.txt")), "v2 from the leaf\n");
    assert_eq!(read(&leaf_file(bed, "pulled.txt")), "v2 from home\n");
    assert!(leaf_markers(bed).is_empty(), "{:#?}", leaf_markers(bed));
    assert!(home_markers(bed).is_empty(), "{:#?}", home_markers(bed));
    settled(bed, home);
}

#[test]
fn a_stopped_push_half_resumes_per_file() {
    let (bed, home) = two_ways();
    let link = Faulty::new(inner(&bed, &home), Fault::CutAfter(0, 0)).at("work");
    let r = sync_over(&bed, &link, &SyncOpts::default());
    assert!(
        matches!(&r.outcome, Outcome::Interrupted { rel, journaled: true, .. } if rel == "work"),
        "{r:#?}"
    );
    // Home was told: the push's run is reported, and journaled (review
    // R1B-03).
    let pushes = home.pushes().unwrap();
    assert!(pushes[0].runs[0].reported, "{pushes:#?}");
    let log = home.log(&Default::default()).unwrap();
    assert!(
        log.iter()
            .any(|l| l.path == "work" && l.detail.starts_with("push interrupted")),
        "{log:#?}"
    );
    let m = leaf_markers(&bed);
    assert_eq!(m.len(), 1);
    assert!(m[0].per_file && m[0].version == PER_FILE_VERSION);
    assert_eq!(
        (m[0].direction, m[0].backup.clone()),
        (Direction::Pull, None)
    );
    let h = home_markers(&bed);
    assert_eq!(h.len(), 1, "home's marker: the push half moves");
    assert_eq!(
        read(&leaf_file(&bed, "pulled.txt")),
        "v1\n",
        "the pull half never ran"
    );
    resumes_and_settles(&bed, &home);
}

/// The pull half fails after the push half finished: home is told about
/// the push half first, so its run is reported and rollback knows what it
/// wrote (review R0-07).
#[test]
fn a_stopped_pull_half_after_the_push_half_resumes_per_file() {
    let (bed, home) = two_ways();
    let link = Faulty::new(inner(&bed, &home), Fault::CutAfter(1, 0)).at("work");
    let r = sync_over(&bed, &link, &SyncOpts::default());
    assert!(
        matches!(&r.outcome, Outcome::Interrupted { rel, .. } if rel == "work"),
        "{r:#?}"
    );
    assert_eq!(read(&home_file(&bed, "pushed.txt")), "v2 from the leaf\n");
    let pushes = home.pushes().unwrap();
    let run = &pushes[0].runs[0];
    assert!(run.reported, "{:#?}", pushes);
    assert_eq!(run.changes, lines(&["~ pushed.txt"]));
    let log = home.log(&Default::default()).unwrap();
    let work_lines: Vec<_> = log.iter().filter(|l| l.path == "work").collect();
    assert!(
        work_lines
            .iter()
            .any(|l| l.detail.starts_with("push interrupted"))
    );
    assert!(
        work_lines
            .iter()
            .any(|l| l.detail.starts_with("pull interrupted"))
    );
    // What already moved reads as changed alike: nothing to ask about.
    resumes_and_settles(&bed, &home);
}

/// With nothing to push, home is not marked and its unit is not fenced from
/// other leaves (review R0-04); the resume is still per file.
#[test]
fn a_stopped_pull_only_unit_leaves_no_marker_on_home() {
    let (bed, home) = synced(FILES);
    testutil::write(&home_file(&bed, "pulled.txt"), "v2 from home\n");
    testutil::write(&home_file(&bed, "both.txt"), "home's\n");
    testutil::write(&leaf_file(&bed, "both.txt"), "the leaf's, longer\n");
    let take = taking(&[("both.txt", Take::Home)]);
    let link = Faulty::new(inner(&bed, &home), Fault::CutAfter(0, 0)).at("work");
    let r = sync_over(&bed, &link, &take);
    assert!(matches!(r.outcome, Outcome::Interrupted { .. }), "{r:#?}");
    assert!(home_markers(&bed).is_empty());
    assert!(home.pushes().unwrap().is_empty(), "no empty push run");
    let m = leaf_markers(&bed);
    let dir = m[0]
        .backup
        .clone()
        .expect("the marker names the backup run");
    // The answer was not carried out: asked again, and the resume keeps
    // what it replaces in a run of its own (rev 25), the first run never
    // having held anything, nor been named (review R1B-05, M16).
    testutil::next_second();
    let p = plan_of(&bed, &home, true);
    assert_eq!(
        work(&p).decision,
        Decision::PerFile {
            resumed: true,
            conflicts: vec![FileConflict {
                path: "both.txt".into(),
                take: None
            }]
        }
    );
    let r = sync_with(&bed, &home, &take).unwrap();
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    let own = r.applied[0].backup.clone().expect("the resume's run");
    assert_ne!(own, dir);
    assert_eq!(read(&own.join("both.txt")), "the leaf's, longer\n");
    assert_eq!(runs_holding(&bed, "work"), std::slice::from_ref(&own));
    assert!(journaled(&bed, &own) && !journaled(&bed, &dir));
    assert!(leaf_markers(&bed).is_empty());
    settled(&bed, &home);
}

/// Review R0-03: `Settle` fails once the leaf's baseline is written. Both
/// hashes then equal the new baseline; the per-file marker still resumes it
/// per file, moving nothing, and clears both markers. The push half's run
/// is reported as the unit stops, and stays reported (review R1B-02).
#[test]
fn a_failed_settle_resumes_per_file_and_moves_nothing() {
    let (bed, home) = two_ways();
    let link = Faulty::new(inner(&bed, &home), Fault::None).on_call(Box::new(|r, _| match r {
        HomeRequest::Settle { rel, .. } if rel == "work" => {
            Err(crate::Error::Remote("injected: home went away".into()))
        }
        _ => Ok(()),
    }));
    let r = sync_over(&bed, &link, &SyncOpts::default());
    assert!(
        matches!(&r.outcome, Outcome::Interrupted { rel, journaled: true, .. } if rel == "work"),
        "{r:#?}"
    );
    assert_eq!(leaf_markers(&bed).len(), 1);
    assert_eq!(home_markers(&bed).len(), 1);
    let push_run = |n: usize| home.pushes().unwrap()[0].runs[n].clone();
    assert!(push_run(0).reported);
    assert_eq!(push_run(0).changes, lines(&["~ pushed.txt"]));
    let p = plan_of(&bed, &home, true);
    let f = work(&p).files.clone().unwrap();
    assert!(!f.moves(), "{f:#?}");
    assert!(f.settles, "its markers are to be cleared");
    resumes_and_settles(&bed, &home);
    assert_eq!(push_run(0).changes, lines(&["~ pushed.txt"]), "kept");
    assert!(push_run(1).reported && push_run(1).changes.is_empty());
}

/// Guardrail 6 on a resumed unit's pull half: a leaf file the resume would
/// replace that was put there since the interruption (its contents changed
/// with its old size and mtime kept, as `cp -p` or `tar x` would) refuses,
/// until `--confirm-delete` names the unit.
#[test]
fn guardrail_6_holds_the_resumed_pull_half() {
    let (bed, home) = two_ways();
    let link = Faulty::new(inner(&bed, &home), Fault::CutAfter(1, 0)).at("work");
    let r = sync_over(&bed, &link, &SyncOpts::default());
    assert!(matches!(r.outcome, Outcome::Interrupted { .. }));
    testutil::next_second();
    let path = leaf_file(&bed, "pulled.txt");
    let was = std::fs::metadata(&path).unwrap().modified().unwrap();
    std::fs::write(&path, "v9\n").unwrap();
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(was)
        .unwrap();
    let p = plan_of(&bed, &home, true);
    let refused = &work(&p).refusals;
    assert_eq!(refused.len(), 1, "{refused:#?}");
    assert_eq!(
        refused[0].guard,
        crate::guard::Guard::ChangedSinceInterrupted
    );
    assert_eq!(refused[0].detail.len(), 1);
    assert!(refused[0].detail[0].starts_with("pulled.txt: changed here after"));
    let r = yes(&bed, &home);
    assert!(matches!(r.outcome, Outcome::Blocked { .. }), "{r:#?}");
    assert_eq!(read(&path), "v9\n");
    let confirm = SyncOpts {
        confirm_delete: vec!["work".into()],
        ..Default::default()
    };
    let r = sync_with(&bed, &home, &confirm).unwrap();
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    assert_eq!(read(&path), "v2 from home\n");
    settled(&bed, &home);
}
