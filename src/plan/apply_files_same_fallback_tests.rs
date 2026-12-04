//! When the bytes cannot be compared, or change after they were: the
//! file's question is asked, the sync never fails for it, and nothing is
//! written on the strength of a comparison that no longer holds.

use super::*;
use crate::decide::Take;
use crate::native::conn::Conn;
use crate::native::frame::{Frame, Kind};
use crate::plan::apply::FileRef;
use crate::plan::{DataLink, HomeLink};
use crate::testutil::InProcess;

/// Home refusing every data connection as a 0.4.14 home refuses one under
/// a dry run's queue entry.
struct OldHome<'a>(InProcess<'a>);

impl HomeLink for OldHome<'_> {
    fn call(&self, r: HomeRequest) -> crate::Result<crate::daemon::wire::HomeReply> {
        self.0.call(r)
    }

    fn open_data(&self, _rel: &str) -> crate::Result<DataLink<'_>> {
        let (leaf, mut home) = Conn::pair()?;
        Ok(DataLink {
            conn: leaf,
            serve: Some(Box::new(move || {
                if crate::native::session::hello(&mut home).is_ok() {
                    let why = "lease 1 was taken for a dry-run, which writes nothing";
                    let _ = home.send(&Frame::json(Kind::Refused, &why).unwrap());
                }
            })),
        })
    }
}

/// [`InProcess`], touching `path` (same bytes, another mtime) as each data
/// connection opens: after both manifests were read, before the bytes are.
struct Touching<'a> {
    inner: InProcess<'a>,
    path: PathBuf,
}

impl HomeLink for Touching<'_> {
    fn call(&self, r: HomeRequest) -> crate::Result<crate::daemon::wire::HomeReply> {
        self.inner.call(r)
    }

    fn open_data(&self, rel: &str) -> crate::Result<DataLink<'_>> {
        set_mtime(&self.path, crate::now_secs() - 10, 7);
        self.inner.open_data(rel)
    }
}

#[test]
fn bytes_that_cannot_be_read_ask_the_question_and_fail_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let (bed, home) = synced(&[("keep.txt", "kept\n")]);
    on_both(&bed, "new.txt", "the same\n", "the same\n");
    // Home's side: the connection is cut before anything arrives.
    let cut = Faulty::new(inner(&bed, &home), Fault::CutAfter(0, 0)).at("work");
    assert_eq!(
        work(&plan_over(&bed, &cut)).decision,
        per_file(&["new.txt"])
    );
    // This leaf's side: its copy cannot be opened.
    let f = leaf_file(&bed, "new.txt");
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o000)).unwrap();
    let p = plan_over(&bed, &inner(&bed, &home));
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(work(&p).decision, per_file(&["new.txt"]));
    // Readable again: the same, no question.
    assert_eq!(work(&plan_of(&bed, &home, true)).decision, per_file(&[]));
}

#[test]
fn a_file_changed_after_its_manifest_was_read_asks_the_question() {
    for home_side in [true, false] {
        let (bed, home) = synced(&[("keep.txt", "kept\n")]);
        on_both(&bed, "new.txt", "the same\n", "the same\n");
        let path = match home_side {
            true => home_file(&bed, "new.txt"),
            false => leaf_file(&bed, "new.txt"),
        };
        let link = Touching {
            inner: inner(&bed, &home),
            path,
        };
        let p = plan_over(&bed, &link);
        assert_eq!(
            work(&p).decision,
            per_file(&["new.txt"]),
            "home side {home_side}"
        );
    }
}

/// A 0.4.14 home serves no pull to a dry run: the person is asked, and the
/// sync's own plan, which home does serve, holds the answer or the skip
/// and compares nothing, so it is the plan the person answered.
#[test]
fn against_an_older_home_an_answer_or_a_skip_is_the_plan_applied() {
    let (bed, home) = synced(&[("keep.txt", "kept\n")]);
    on_both(&bed, "a.txt", "the same\n", "the same\n");
    on_both(&bed, "b.txt", "the same\n", "the same\n");
    let old = OldHome(inner(&bed, &home));
    let p = plan_over(&bed, &old);
    assert_eq!(work(&p).decision, per_file(&["a.txt", "b.txt"]));
    // As `sync` at a terminal does: a taken copy is planned again with the
    // skips and what the first plan found the same (nothing, here), and
    // that plan's digest and same bytes are what the sync is held to.
    let mut opts = SyncOpts {
        skip_files: vec![FileRef {
            rel: "work".into(),
            path: "b.txt".into(),
        }],
        ..taking(&[("a.txt", Take::Home)])
    };
    let (cfg, dirs) = (bed.leaf_cfg(), bed.leaf_dirs.state());
    let first = p.same_bytes();
    assert!(first.is_empty(), "{first:#?}");
    let answered = LeafCtx {
        resolve: &opts.resolve,
        skip_files: &opts.skip_files,
        same: Some(&first),
        ..ctx(&bed, &cfg, &dirs)
    };
    let p = crate::plan::plan(&old, answered, true, false).unwrap();
    opts.expect = Some(p.digest());
    opts.same = Some(p.same_bytes());
    let r = sync_over(&bed, &inner(&bed, &home), &opts);
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    // The skipped one is still asked about, by the old home and the new.
    assert_eq!(work(&plan_over(&bed, &old)).decision, per_file(&["b.txt"]));
    assert_eq!(work(&plan_of(&bed, &home, true)).decision, per_file(&[]));
}

/// `on_call` editing `path` (with `text`) as home is asked for `work`'s
/// manifest once the comparison's connection opened: apply deciding again.
fn editing_at_apply<'a>(
    bed: &Bed,
    home: &'a Home,
    path: PathBuf,
    text: &'static str,
) -> Faulty<'a> {
    Faulty::new(inner(bed, home), Fault::None)
        .at("work")
        .on_call(Box::new(move |r, opened| {
            if matches!(r, HomeRequest::Manifest { rel, .. } if rel == "work") && opened == 1 {
                std::fs::write(&path, text).unwrap();
            }
            Ok(())
        }))
}

/// Home's copy changes between the plan's comparison and apply, to other
/// bytes of the same size (so it is still worth comparing): apply does not
/// read again, its entry is not the one compared, so the comparison does
/// not hold, and nothing of the unit is written, the pull beside it
/// included.
#[test]
fn a_comparison_gone_stale_before_apply_writes_nothing() {
    let (bed, home) = synced(&[("keep.txt", "kept\n"), ("other.txt", "v1\n")]);
    on_both(&bed, "new.txt", "the same\n", "the same\n");
    testutil::write(&home_file(&bed, "other.txt"), "v2 from home\n");
    let link = editing_at_apply(&bed, &home, home_file(&bed, "new.txt"), "NOT same\n");
    let r = sync_over(&bed, &link, &SyncOpts::default());
    match &r.outcome {
        Outcome::Failed { rel, why } => {
            assert_eq!(rel, "work");
            assert!(why.contains("changed since the plan was made"), "{why}");
        }
        o => panic!("{o:#?}"),
    }
    assert_eq!(read(&leaf_file(&bed, "other.txt")), "v1\n");
    assert_eq!(read(&leaf_file(&bed, "new.txt")), "the same\n");
    assert!(leaf_markers(&bed).is_empty() && home_markers(&bed).is_empty());
    assert_eq!(
        work(&plan_of(&bed, &home, true)).decision,
        per_file(&["new.txt"])
    );
}

/// This leaf's copy changes once apply read its manifest: the baseline
/// records the entry compared, which the leaf no longer holds, so it is
/// not exact (review R0-01), and the edit is pushed next time.
#[test]
fn an_edit_after_the_comparison_is_never_lost() {
    let (bed, home) = synced(&[("keep.txt", "kept\n"), ("other.txt", "v1\n")]);
    on_both(&bed, "new.txt", "the same\n", "the same\n");
    testutil::write(&home_file(&bed, "other.txt"), "v2 from home\n");
    let link = editing_at_apply(
        &bed,
        &home,
        leaf_file(&bed, "new.txt"),
        "leaf's later edit\n",
    );
    let r = sync_over(&bed, &link, &SyncOpts::default());
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    assert_eq!(read(&leaf_file(&bed, "other.txt")), "v2 from home\n");
    let b: Baseline = crate::baseline::store(&bed.leaf_dirs.state())
        .get("work")
        .unwrap()
        .unwrap();
    assert_eq!(
        b.leaf,
        crate::state::UnitState::Present("unresolved".into())
    );
    let p = plan_of(&bed, &home, true);
    let f = work(&p).files.clone().expect("per file");
    assert_eq!(work(&p).decision, per_file(&[]));
    assert_eq!(f.push.changes, lines(&["~ new.txt"]), "{f:#?}");
    assert_eq!(yes(&bed, &home).outcome, Outcome::Done);
    assert_eq!(read(&home_file(&bed, "new.txt")), "leaf's later edit\n");
    settled(&bed, &home);
}
