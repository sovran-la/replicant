//! What a per-file unit must not touch (brief D5): the repos inside it
//! (guardrail 1), a path carved out of it, and on rollback anything its pull
//! half read on home (review R0-05); a rolled-back push holds it; and
//! removing it as unsubscribed drops its manifests and spares its repos
//! (F5).

use super::*;
use crate::daemon::wire::{HomeReply, HomeRequest};
use crate::plan::HomeLink;
use crate::testutil::InProcess;

const FILES: &[(&str, &str)] = &[("pushed.txt", "v1\n"), ("pulled.txt", "v1\n")];

/// A repo inside the unit, dirty on this leaf: neither half lists it, and
/// its work is untouched by the loose unit.
#[test]
fn the_repos_inside_a_per_file_unit_are_left_to_themselves() {
    let (bed, home) = synced(FILES);
    let r = testutil::repo(&home_file(&bed, "r"));
    assert_eq!(yes(&bed, &home).outcome, Outcome::Done);
    testutil::next_second();
    testutil::write(&leaf_file(&bed, "r/README"), "uncommitted here\n");
    testutil::write(&r.join("scratch"), "uncommitted on home\n");
    testutil::write(&leaf_file(&bed, "pushed.txt"), "v2 from the leaf\n");
    testutil::write(&home_file(&bed, "pulled.txt"), "v2 from home\n");
    let p = plan_of(&bed, &home, true);
    let f = work(&p).files.clone().unwrap();
    assert!(
        !f.push
            .changes
            .iter()
            .chain(&f.pull.changes)
            .any(|c| c[2..].starts_with('r')),
        "{f:#?}"
    );
    assert!(matches!(
        unit(&p, "work/r", UnitKind::Repo).decision,
        Decision::Conflict { .. }
    ));
    let skip = SyncOpts {
        skip: vec!["work/r".into()],
        ..Default::default()
    };
    let rep = sync_with(&bed, &home, &skip).unwrap();
    assert_eq!(rep.outcome, Outcome::Done, "{rep:#?}");
    assert_eq!(read(&leaf_file(&bed, "r/README")), "uncommitted here\n");
    assert!(!leaf_file(&bed, "r/scratch").exists());
    assert_eq!(read(&r.join("scratch")), "uncommitted on home\n");
    settled(&bed, &home);
}

/// Review R0-05: rolling back a two-way per-file push undoes only what the
/// push half wrote; what home held for the pull half stays.
#[test]
fn rolling_back_a_two_way_push_leaves_the_pull_halfs_sources() {
    let (bed, home) = synced(FILES);
    testutil::write(&leaf_file(&bed, "pushed.txt"), "v2 from the leaf\n");
    testutil::write(&leaf_file(&bed, "leaf-new.txt"), "new here\n");
    testutil::write(&home_file(&bed, "pulled.txt"), "v2 from home\n");
    testutil::write(&home_file(&bed, "home-new.txt"), "new on home\n");
    let r = yes(&bed, &home);
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    let id = r.applied[0].push.clone().expect("a push run");
    let run = &home.pushes().unwrap()[0].runs[0];
    assert_eq!(run.changes, lines(&["+ leaf-new.txt", "~ pushed.txt"]));
    home.rollback(&id).unwrap();
    assert_eq!(read(&home_file(&bed, "pushed.txt")), "v1\n");
    assert!(!home_file(&bed, "leaf-new.txt").exists());
    assert_eq!(read(&home_file(&bed, "pulled.txt")), "v2 from home\n");
    assert_eq!(read(&home_file(&bed, "home-new.txt")), "new on home\n");

    // The rolled-back push holds the unit, decided per file, as a conflict
    // until this host accepts it.
    testutil::next_second();
    testutil::write(&leaf_file(&bed, "other.txt"), "more work here\n");
    testutil::write(&home_file(&bed, "pulled.txt"), "v3 from home\n");
    let p = plan_of(&bed, &home, true);
    match &work(&p).decision {
        Decision::Conflict { why } => assert!(why.contains("home rolled back your push"), "{why}"),
        d => panic!("{d:?}"),
    }
    let accept = SyncOpts {
        accept_rollback: vec!["work".into()],
        ..Default::default()
    };
    let r = sync_with(&bed, &home, &accept).unwrap();
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    assert_eq!(read(&leaf_file(&bed, "pushed.txt")), "v1\n");
    assert_eq!(read(&home_file(&bed, "other.txt")), "more work here\n");
}

/// An unsubscribed loose unit is removed whole (F5): its removal never
/// names the repo inside it, a repo with unpushed work blocks it, and its
/// manifests go with its baseline.
#[test]
fn removing_an_unsubscribed_per_file_unit_drops_its_manifests_and_spares_its_repos() {
    let (bed, home) = synced(FILES);
    testutil::repo(&home_file(&bed, "r"));
    assert_eq!(yes(&bed, &home).outcome, Outcome::Done);
    assert!(has_files(&bed));
    testutil::write(&leaf_file(&bed, "r/README"), "unpushed\n");
    let link = InProcess {
        home: &home,
        host: "leaf".into(),
        home_dir: bed.leaf_hd.clone(),
    };
    let reply = link
        .call(HomeRequest::Unsubscribe {
            paths: vec![leaf_file(&bed, "").display().to_string()],
        })
        .unwrap();
    assert!(matches!(reply, HomeReply::Unsubscribed(_)), "{reply:?}");
    let p = plan_of(&bed, &home, true);
    assert_eq!(work(&p).decision, Decision::Remove);
    let gone = work(&p).diff.clone().unwrap().changes;
    assert_eq!(
        gone,
        lines(&["- pulled.txt", "- pushed.txt"]),
        "no repo path"
    );
    let r = yes(&bed, &home);
    assert!(matches!(r.outcome, Outcome::Blocked { .. }), "{r:#?}");
    assert!(has_files(&bed), "nothing removed while the repo blocks");
    // Clean again, the repo goes with its own unit, and the loose unit's
    // baseline and manifests go together.
    testutil::git(&leaf_file(&bed, "r"), &["checkout", "--", "README"]);
    let r = yes(&bed, &home);
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    assert!(!leaf_file(&bed, "pushed.txt").exists());
    assert!(!leaf_file(&bed, "pulled.txt").exists());
    let state = bed.leaf_dirs.state();
    let b: Option<Baseline> = crate::baseline::store(&state).get("work").unwrap();
    assert!(b.is_none());
    let left = std::fs::read_dir(state.join("baseline-files"))
        .map(|d| d.count())
        .unwrap_or(0);
    assert_eq!(
        left, 0,
        "the removed unit's manifests went with its baseline"
    );
}

/// A path carved out of the unit (`unsubscribe work/b`) is no longer
/// synced: neither half lists it, whatever changed in it on either side.
#[test]
fn neither_half_touches_a_path_carved_out_of_the_unit() {
    let (bed, home) = synced(&[("a.txt", "a\n"), ("c.txt", "c\n"), ("b/x.txt", "x\n")]);
    let link = InProcess {
        home: &home,
        host: "leaf".into(),
        home_dir: bed.leaf_hd.clone(),
    };
    let reply = link
        .call(HomeRequest::Unsubscribe {
            paths: vec![leaf_file(&bed, "b").display().to_string()],
        })
        .unwrap();
    assert!(matches!(reply, HomeReply::Unsubscribed(_)), "{reply:?}");
    testutil::write(&leaf_file(&bed, "a.txt"), "a2 from the leaf\n");
    testutil::write(&home_file(&bed, "c.txt"), "c2 from home\n");
    testutil::write(&home_file(&bed, "b/x.txt"), "x2 on home\n");
    testutil::write(&leaf_file(&bed, "b/y.txt"), "new here\n");
    let p = plan_of(&bed, &home, true);
    assert_eq!(work(&p).decision, per_file(&[]), "{:#?}", work(&p));
    let f = work(&p).files.clone().unwrap();
    assert!(
        !f.push
            .changes
            .iter()
            .chain(&f.pull.changes)
            .any(|c| c[2..].starts_with('b')),
        "{f:#?}"
    );
    assert_eq!(f.push.changes, lines(&["~ a.txt"]));
    assert_eq!(f.pull.changes, lines(&["~ c.txt"]));
    let r = yes(&bed, &home);
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    assert_eq!(read(&leaf_file(&bed, "b/x.txt")), "x\n");
    assert!(!home_file(&bed, "b/y.txt").exists());
    assert_eq!(read(&home_file(&bed, "a.txt")), "a2 from the leaf\n");
    assert_eq!(read(&leaf_file(&bed, "c.txt")), "c2 from home\n");
    settled(&bed, &home);
}

/// Review R1A-03, end to end: home made directory `d` a file while the leaf
/// added `d/new` under it. That is one file conflict at `d`; `--yes` blocks,
/// and skipping it leaves the leaf's only copy of `d/new` where it is.
#[test]
fn homes_kind_change_never_deletes_a_file_only_the_leaf_has() {
    let (bed, home) = synced(&[("d/x", "x\n"), ("pulled.txt", "v1\n")]);
    std::fs::remove_dir_all(home_file(&bed, "d")).unwrap();
    testutil::write(&home_file(&bed, "d"), "a file on home now\n");
    testutil::write(&home_file(&bed, "pulled.txt"), "v2 from home\n");
    testutil::write(&leaf_file(&bed, "d/new"), "only here\n");
    assert_eq!(work(&plan_of(&bed, &home, true)).decision, per_file(&["d"]));
    assert!(matches!(yes(&bed, &home).outcome, Outcome::Blocked { .. }));
    let skip = SyncOpts {
        skip_files: vec![crate::plan::apply::FileRef {
            rel: "work".into(),
            path: "d".into(),
        }],
        ..Default::default()
    };
    let r = sync_with(&bed, &home, &skip).unwrap();
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    assert_eq!(read(&leaf_file(&bed, "d/new")), "only here\n");
    assert_eq!(read(&leaf_file(&bed, "pulled.txt")), "v2 from home\n");
    assert_eq!(read(&home_file(&bed, "d")), "a file on home now\n");
}

/// Review E2B-02: the pull half is held to the target the plan saw. A leaf
/// file it would replace, edited after apply decided the unit again (here
/// while home opens the push half's run), is never written over: the unit
/// stops interrupted, the edit kept.
#[test]
fn a_leaf_file_edited_after_the_re_decide_is_not_pulled_over() {
    use super::resume::{inner, two_ways};
    use crate::native::tests_fixture::{Fault, Faulty};
    let (bed, home) = two_ways();
    let pulled = leaf_file(&bed, "pulled.txt");
    let link = Faulty::new(inner(&bed, &home), Fault::None).on_call(Box::new(|r, _| {
        if matches!(r, HomeRequest::BeginPush { rel, .. } if rel == "work") {
            testutil::write(&pulled, "edited mid-apply, longer\n");
        }
        Ok(())
    }));
    let r = sync_over(&bed, &link, &SyncOpts::default());
    assert!(
        matches!(&r.outcome, Outcome::Interrupted { rel, .. } if rel == "work"),
        "{r:#?}"
    );
    assert_eq!(read(&pulled), "edited mid-apply, longer\n");
    assert_eq!(read(&home_file(&bed, "pushed.txt")), "v2 from the leaf\n");
    assert_eq!(leaf_markers(&bed).len(), 1, "kept for the resume");
}
