//! What home is told when a per-file unit stops after its halves, and what
//! is left of its push when the person takes home's copy whole instead
//! (reviews R1B-01, R1B-02).

use super::resume::{inner, resumes_and_settles, two_ways};
use super::*;
use crate::daemon::wire::HomeRequest;
use crate::decide::{Resolution, Take};
use crate::native::tests_fixture::{Fault, Faulty};

/// The push's runs on home, oldest first.
fn runs(home: &Home) -> Vec<crate::daemon::home::Run> {
    let pushes = home.pushes().unwrap();
    assert_eq!(pushes.len(), 1, "{pushes:#?}");
    pushes[0].runs.clone()
}

fn journaled(home: &Home, starts: &str) -> bool {
    let log = home.log(&Default::default()).unwrap();
    log.iter()
        .any(|l| l.path == "work" && l.detail.starts_with(starts))
}

/// Review R1B-02: home's `Rehash`, or its `Agree`, fails once both halves
/// ran. The unit stops interrupted, both markers kept, and home is told
/// what the push half wrote first, so rollback knows; the resume then
/// settles it, that run still reported.
#[test]
fn an_error_after_both_halves_reports_the_push_half() {
    for failing in ["rehash", "agree"] {
        let (bed, home) = two_ways();
        let link =
            Faulty::new(inner(&bed, &home), Fault::None).on_call(Box::new(move |r, _| match r {
                HomeRequest::Rehash { rel, .. } | HomeRequest::Agree { rel, .. }
                    if rel == "work"
                        && (failing == "rehash") == matches!(r, HomeRequest::Rehash { .. }) =>
                {
                    Err(crate::Error::Remote("injected: home went away".into()))
                }
                _ => Ok(()),
            }));
        let r = sync_over(&bed, &link, &SyncOpts::default());
        match &r.outcome {
            Outcome::Interrupted {
                rel,
                why,
                journaled: true,
            } => {
                assert_eq!(rel, "work");
                assert!(why.contains("injected: home went away"), "{why}");
            }
            o => panic!("{failing}: {o:#?}"),
        }
        assert_eq!(read(&home_file(&bed, "pushed.txt")), "v2 from the leaf\n");
        let run = &runs(&home)[0];
        assert!(run.reported, "{failing}: {run:#?}");
        assert_eq!(run.changes, lines(&["~ pushed.txt"]), "{failing}");
        assert!(journaled(&home, "push interrupted"), "{failing}");
        assert!(journaled(&home, "pull interrupted"), "{failing}");
        assert_eq!(leaf_markers(&bed).len(), 1, "{failing}");
        assert_eq!(home_markers(&bed).len(), 1, "{failing}");
        resumes_and_settles(&bed, &home);
        assert_eq!(runs(&home)[0].changes, lines(&["~ pushed.txt"]), "kept");
    }
}

/// Review R1B-01: the push half ran, the pull half was cut, and the
/// baseline's manifests are lost since. Taking home's copy whole ends the
/// per-file sync on both sides: home's push marker goes too, every run of
/// its push reported, so the next sync does not resume a whole push over
/// what home changes later.
#[test]
fn a_whole_take_of_homes_copy_ends_the_push_halfs_marker_on_home() {
    let (bed, home) = two_ways();
    let link = Faulty::new(inner(&bed, &home), Fault::CutAfter(1, 0)).at("work");
    let r = sync_over(&bed, &link, &SyncOpts::default());
    assert!(matches!(r.outcome, Outcome::Interrupted { .. }), "{r:#?}");
    assert_eq!(home_markers(&bed).len(), 1, "the push half's");
    std::fs::remove_dir_all(bed.leaf_dirs.state().join("baseline-files")).unwrap();
    let p = plan_of(&bed, &home, true);
    assert!(work(&p).resolvable, "{:#?}", work(&p));
    let take = SyncOpts {
        resolve: vec![Resolution {
            rel: "work".into(),
            take: Take::Home,
            path: None,
        }],
        ..Default::default()
    };
    let r = sync_with(&bed, &home, &take).unwrap();
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    assert!(leaf_markers(&bed).is_empty(), "{:#?}", leaf_markers(&bed));
    assert!(home_markers(&bed).is_empty(), "{:#?}", home_markers(&bed));
    let runs = runs(&home);
    assert_eq!(runs[0].changes, lines(&["~ pushed.txt"]), "{runs:#?}");
    assert!(runs.iter().all(|r| r.reported), "{runs:#?}");
    assert_eq!(read(&leaf_file(&bed, "pulled.txt")), "v2 from home\n");
    settled(&bed, &home);
    // Home's own later edit is pulled, never pushed over.
    testutil::next_second();
    testutil::write(&home_file(&bed, "quiet.txt"), "q2, edited on home\n");
    let p = plan_of(&bed, &home, true);
    assert_eq!(work(&p).decision, Decision::Pull, "{:#?}", work(&p));
    assert_eq!(yes(&bed, &home).outcome, Outcome::Done);
    assert_eq!(read(&home_file(&bed, "quiet.txt")), "q2, edited on home\n");
    assert_eq!(read(&leaf_file(&bed, "quiet.txt")), "q2, edited on home\n");
    settled(&bed, &home);
}

/// The per-file sync of `two_ways` stopped after its push half, its
/// manifests lost since: the leaf's marker is per file and names no backup,
/// and the unit is the whole conflict, resolvable (rev 25).
fn stopped_and_whole() -> (Bed, Home) {
    let (bed, home) = two_ways();
    {
        let link = Faulty::new(inner(&bed, &home), Fault::CutAfter(1, 0)).at("work");
        let r = sync_over(&bed, &link, &SyncOpts::default());
        assert!(matches!(r.outcome, Outcome::Interrupted { .. }), "{r:#?}");
    }
    let m = leaf_markers(&bed);
    assert!(
        m.len() == 1 && m[0].per_file && m[0].backup.is_none(),
        "{m:#?}"
    );
    std::fs::remove_dir_all(bed.leaf_dirs.state().join("baseline-files")).unwrap();
    assert!(work(&plan_of(&bed, &home, true)).resolvable);
    (bed, home)
}

fn take_home() -> SyncOpts {
    SyncOpts {
        resolve: vec![Resolution {
            rel: "work".into(),
            take: Take::Home,
            path: None,
        }],
        ..Default::default()
    }
}

/// A link to home on which `failing` requests for `work` fail.
fn failing<'a>(bed: &Bed, home: &'a Home, failing: &'static [&'static str]) -> Faulty<'a> {
    Faulty::new(inner(bed, home), Fault::None).on_call(Box::new(move |r, _| {
        let name = match r {
            HomeRequest::Agree { rel, .. } if rel == "work" => "agree",
            HomeRequest::BeginPush { rel, .. } if rel == "work" => "begin-push",
            HomeRequest::Settle { rel, .. } if rel == "work" => "settle",
            _ => return Ok(()),
        };
        match failing.contains(&name) {
            true => Err(crate::Error::Remote("injected: home went away".into())),
            false => Ok(()),
        }
    }))
}

/// Review EXB-01 under rev 25: taking home's copy whole under an open
/// per-file marker keeps the leaf's copies in a new run, named in this
/// leaf's journal as its first copy goes in. When `Agree` then fails, the
/// run is found by that line, not by the marker, which is not put again;
/// the next take keeps what it replaces in a run of its own.
#[test]
fn a_whole_take_under_a_per_file_marker_names_its_run_in_the_journal() {
    let (bed, home) = stopped_and_whole();
    let r = sync_over(&bed, &failing(&bed, &home, &["agree"]), &take_home());
    assert!(matches!(r.outcome, Outcome::Failed { .. }), "{r:#?}");
    let m = leaf_markers(&bed);
    assert_eq!(m.len(), 1, "{m:#?}");
    assert!(
        m[0].per_file && m[0].backup.is_none(),
        "not put again: {m:#?}"
    );
    let runs = runs_holding(&bed, "work");
    assert_eq!(runs.len(), 1, "{runs:#?}");
    let dir = runs[0].clone();
    assert!(super::super::journaled(&bed, &dir), "found by its line");
    assert_eq!(read(&dir.join("pulled.txt")), "v1\n", "the leaf's copy");
    let r = sync_with(&bed, &home, &take_home()).unwrap();
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    let own = r.applied[0].backup.clone().expect("the take's own run");
    assert_ne!(own, dir, "never the earlier attempt's run");
    assert_eq!(read(&dir.join("pulled.txt")), "v1\n", "still kept");
    for run in runs_holding(&bed, "work") {
        assert!(super::super::journaled(&bed, &run), "{run:?}");
    }
    assert!(leaf_markers(&bed).is_empty(), "{:#?}", leaf_markers(&bed));
    assert!(home_markers(&bed).is_empty(), "{:#?}", home_markers(&bed));
    settled(&bed, &home);
}

/// Review EXB-02: a whole take of home's copy that replaces a per-file sync
/// keeps the leaf's per-file marker until home settled the take. When home's
/// `BeginPush` or `Settle` fails, the marker stays and the next sync resumes
/// per file, never a whole push over what home changes meanwhile.
#[test]
fn a_whole_take_whose_settle_fails_keeps_the_per_file_marker() {
    for fails in [&["begin-push"][..], &["settle"]] {
        let (bed, home) = stopped_and_whole();
        let r = sync_over(&bed, &failing(&bed, &home, fails), &take_home());
        assert!(
            matches!(r.outcome, Outcome::Failed { .. }),
            "{fails:?}: {r:#?}"
        );
        let m = leaf_markers(&bed);
        assert!(m.len() == 1 && m[0].per_file, "{fails:?}: {m:#?}");
        testutil::next_second();
        testutil::write(&home_file(&bed, "quiet.txt"), "q2, edited on home\n");
        let p = plan_of(&bed, &home, true);
        let d = &work(&p).decision;
        assert!(
            matches!(d, Decision::PerFile { resumed: true, .. }),
            "{fails:?}: per file, not a whole push: {d:#?}"
        );
        assert_eq!(yes(&bed, &home).outcome, Outcome::Done, "{fails:?}");
        assert_eq!(read(&home_file(&bed, "quiet.txt")), "q2, edited on home\n");
        assert_eq!(read(&leaf_file(&bed, "quiet.txt")), "q2, edited on home\n");
        assert!(leaf_markers(&bed).is_empty(), "{fails:?}");
        assert!(home_markers(&bed).is_empty(), "{fails:?}");
        settled(&bed, &home);
    }
}
