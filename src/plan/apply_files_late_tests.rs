//! A per-file unit stopped late or early: a pulled file home changed after
//! it was sent, a pushed one that is not what was sent, an abort before the
//! unit's first write, and a second interruption (review R1B-05).

use super::resume::{inner, two_ways};
use super::*;
use crate::abort::Abort;
use crate::daemon::wire::{HomeReply, HomeRequest};
use crate::native::tests_fixture::{Fault, Faulty};
use crate::plan::HomeLink;
use crate::plan::apply::{Progress, ProgressEvent};
use std::sync::atomic::{AtomicBool, Ordering};

/// Faulty, editing `path` (one of home's files) as home is asked to hash
/// `work` again after the halves.
fn editing_home_at_rehash<'a>(bed: &Bed, home: &'a Home, path: PathBuf) -> Faulty<'a> {
    Faulty::new(inner(bed, home), Fault::None).on_call(Box::new(move |r, _| {
        if matches!(r, HomeRequest::Rehash { rel, .. } if rel == "work") {
            std::fs::write(&path, "v3, home's edit after it was sent\n").unwrap();
        }
        Ok(())
    }))
}

/// The mirror of R0-01's test (M11b): home edits a file the pull half sent
/// before home hashes it again. Its baseline cannot stand for that edit,
/// so the edit is pulled next time.
#[test]
fn a_home_edit_after_a_file_was_pulled_is_pulled_next_time() {
    let (bed, home) = two_ways();
    let link = editing_home_at_rehash(&bed, &home, home_file(&bed, "pulled.txt"));
    assert_eq!(
        sync_over(&bed, &link, &SyncOpts::default()).outcome,
        Outcome::Done
    );
    let b: Baseline = crate::baseline::store(&bed.leaf_dirs.state())
        .get("work")
        .unwrap()
        .unwrap();
    assert_eq!(
        b.home,
        crate::state::UnitState::Present("unresolved".into())
    );
    let p = plan_of(&bed, &home, true);
    let f = work(&p).files.clone().expect("per file");
    assert_eq!(f.pull.changes, lines(&["~ pulled.txt"]), "{f:#?}");
    assert_eq!(yes(&bed, &home).outcome, Outcome::Done);
    assert_eq!(
        read(&leaf_file(&bed, "pulled.txt")),
        "v3, home's edit after it was sent\n"
    );
    settled(&bed, &home);
}

/// M18: a file the push half sent is not what home holds when it is read
/// again (home's edit). The unit stops interrupted, both markers kept, and
/// the edit is asked about, never pushed over.
#[test]
fn a_pushed_file_not_as_sent_stops_the_unit() {
    let (bed, home) = two_ways();
    let link = editing_home_at_rehash(&bed, &home, home_file(&bed, "pushed.txt"));
    let r = sync_over(&bed, &link, &SyncOpts::default());
    match &r.outcome {
        Outcome::Interrupted { why, .. } => {
            assert!(why.contains("1 paths are not what was sent"), "{why}");
            assert!(why.ends_with("pushed.txt"), "{why}");
        }
        o => panic!("{o:#?}"),
    }
    assert_eq!(leaf_markers(&bed).len(), 1);
    assert_eq!(home_markers(&bed).len(), 1);
    // Review R2-01: home is told what the push half wrote, so rollback
    // knows, as on every stop after the halves.
    let pushes = home.pushes().unwrap();
    assert_eq!(pushes.len(), 1, "{pushes:#?}");
    assert!(pushes[0].runs[0].reported, "{pushes:#?}");
    assert_eq!(pushes[0].runs[0].changes, lines(&["~ pushed.txt"]));
    let log = home.log(&Default::default()).unwrap();
    assert!(
        log.iter()
            .any(|l| l.path == "work" && l.detail.starts_with("push interrupted")),
        "{log:#?}"
    );
    let p = plan_of(&bed, &home, true);
    let w = work(&p);
    assert!(
        matches!(&w.decision, Decision::PerFile { resumed: true, conflicts } if conflicts.len() == 1 && conflicts[0].path == "pushed.txt"),
        "{w:#?}"
    );
    assert_eq!(
        read(&home_file(&bed, "pushed.txt")),
        "v3, home's edit after it was sent\n"
    );
}

/// M17: a resumed unit interrupted again keeps the marker's first start,
/// so guardrail 6 still sees every leaf write since the first interruption.
#[test]
fn a_second_interruption_keeps_the_first_start() {
    let (bed, home) = two_ways();
    let link = Faulty::new(inner(&bed, &home), Fault::CutAfter(1, 0)).at("work");
    let r = sync_over(&bed, &link, &SyncOpts::default());
    assert!(matches!(r.outcome, Outcome::Interrupted { .. }), "{r:#?}");
    let first = leaf_markers(&bed)[0].started_at;
    testutil::next_second();
    // The push half is done: the pull half's is the first connection now.
    let link = Faulty::new(inner(&bed, &home), Fault::CutAfter(0, 0)).at("work");
    let r = sync_over(&bed, &link, &SyncOpts::default());
    assert!(matches!(r.outcome, Outcome::Interrupted { .. }), "{r:#?}");
    let m = leaf_markers(&bed);
    assert_eq!(m.len(), 1);
    assert!(m[0].per_file);
    assert_eq!(m[0].started_at, first);
}

/// Home, raising this sync's abort once it answers `work`'s manifest after
/// the unit was announced: between the decision made again and the unit's
/// first write.
struct RaiseOnManifest<'a> {
    inner: InProcess<'a>,
    abort: Abort,
    announced: &'a AtomicBool,
}

impl HomeLink for RaiseOnManifest<'_> {
    fn call(&self, r: HomeRequest) -> crate::Result<HomeReply> {
        let raise =
            matches!(&r, HomeRequest::Manifest { .. }) && self.announced.load(Ordering::SeqCst);
        let reply = self.inner.call(r);
        if raise {
            self.abort.raise_because(crate::daemon::local::HANGUP);
        }
        reply
    }

    fn open_data(&self, rel: &str) -> crate::Result<crate::plan::DataLink<'_>> {
        self.inner.open_data(rel)
    }
}

/// M27: the abort is raised while the unit decides itself again. Nothing of
/// it is written: no marker on either side, no push, no file.
#[test]
fn an_abort_before_the_first_write_writes_nothing() {
    let (bed, home) = two_ways();
    let before = (
        testutil::fingerprint(&bed.leaf_hd),
        testutil::fingerprint(&bed.home_hd),
    );
    let abort = Abort::default();
    let announced = AtomicBool::new(false);
    let link = RaiseOnManifest {
        inner: inner(&bed, &home),
        abort: abort.clone(),
        announced: &announced,
    };
    let emit = |e: ProgressEvent| {
        if matches!(&e, ProgressEvent::UnitStarted { rel, .. } if rel == "work") {
            announced.store(true, Ordering::SeqCst);
        }
    };
    let progress = Progress::new(&emit, abort);
    let cfg = bed.leaf_cfg();
    let dirs = bed.leaf_dirs.state();
    let opts = SyncOpts::default();
    let r = crate::plan::apply::sync_with(&link, ctx(&bed, &cfg, &dirs), &opts, &progress).unwrap();
    match &r.outcome {
        Outcome::Failed { rel, why } => {
            assert_eq!(rel, "work");
            assert!(why.ends_with("nothing of it written"), "{why}");
        }
        o => panic!("{o:#?}"),
    }
    assert!(announced.load(Ordering::SeqCst));
    assert!(leaf_markers(&bed).is_empty() && home_markers(&bed).is_empty());
    assert!(home.pushes().unwrap().is_empty());
    let after = (
        testutil::fingerprint(&bed.leaf_hd),
        testutil::fingerprint(&bed.home_hd),
    );
    assert_eq!(after, before);
}

/// Review R1A-07: a whole push of `work` was verified, then home edited a
/// file before home hashed it again. The hash then stands for an edit its
/// manifests lack: neither side's hash may stand. Once the leaf changes the
/// same file, it is a file conflict, not a whole push over home's edit.
#[test]
fn a_home_edit_after_a_whole_push_was_verified_is_never_pushed_over() {
    let (bed, home) = synced(super::resume::FILES);
    testutil::write(&leaf_file(&bed, "pushed.txt"), "v2 from the leaf\n");
    assert_eq!(work(&plan_of(&bed, &home, true)).decision, Decision::Push);
    let link = editing_home_at_rehash(&bed, &home, home_file(&bed, "quiet.txt"));
    let r = sync_over(&bed, &link, &SyncOpts::default());
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    assert_eq!(r.applied[0].action, "push");
    let b: Baseline = crate::baseline::store(&bed.leaf_dirs.state())
        .get("work")
        .unwrap()
        .unwrap();
    let unresolved = crate::state::UnitState::Present("unresolved".into());
    assert_eq!((&b.leaf, &b.home), (&unresolved, &unresolved));
    assert!(has_files(&bed));
    testutil::next_second();
    testutil::write(&leaf_file(&bed, "quiet.txt"), "q2 from the leaf\n");
    let p = plan_of(&bed, &home, true);
    assert_eq!(
        work(&p).decision,
        per_file(&["quiet.txt"]),
        "{:#?}",
        work(&p)
    );
    assert!(matches!(yes(&bed, &home).outcome, Outcome::Blocked { .. }));
    assert_eq!(
        read(&home_file(&bed, "quiet.txt")),
        "v3, home's edit after it was sent\n"
    );
}

/// Review EXB-03: a file the push half deleted is back on home before home
/// hashes the unit again. It is not what was sent: the unit stops
/// interrupted, and the resume decides it per file, so the file is never
/// recorded on home alone, left where no later sync moves it.
#[test]
fn a_file_the_push_half_deleted_back_on_home_stops_the_unit() {
    let (bed, home) = synced(super::resume::FILES);
    std::fs::remove_file(leaf_file(&bed, "pushed.txt")).unwrap();
    testutil::write(&home_file(&bed, "pulled.txt"), "v2 from home\n");
    let link = editing_home_at_rehash(&bed, &home, home_file(&bed, "pushed.txt"));
    let r = sync_over(&bed, &link, &SyncOpts::default());
    match &r.outcome {
        Outcome::Interrupted { why, .. } => {
            assert!(why.contains("1 paths are not what was sent"), "{why}");
            assert!(why.ends_with("pushed.txt"), "{why}");
        }
        o => panic!("{o:#?}"),
    }
    assert_eq!(leaf_markers(&bed).len(), 1);
    let p = plan_of(&bed, &home, true);
    let w = work(&p);
    assert!(
        matches!(&w.decision, Decision::PerFile { resumed: true, .. }),
        "{w:#?}"
    );
    assert!(home_file(&bed, "pushed.txt").exists());
    assert!(!leaf_file(&bed, "pushed.txt").exists());
}
