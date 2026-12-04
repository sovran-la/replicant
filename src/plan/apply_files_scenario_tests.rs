//! The 2026-12-03 case (brief, Acceptance): the leaf moved four loose
//! scripts into a new repo and deleted `stignore`; home changed
//! `slab-adb.sh`. Per file, none of the six is a conflict.

use super::*;

const FILES: &[(&str, &str)] = &[
    ("personal/a.sh", "a\n"),
    ("personal/b.sh", "b\n"),
    ("personal/c.sh", "c\n"),
    ("personal/d.sh", "d\n"),
    ("personal/slab-adb.sh", "adb, as both had it\n"),
    ("stignore", "// syncthing\n"),
];

fn moved_and_changed() -> (Bed, Home) {
    let (bed, home) = synced(FILES);
    let setup = testutil::repo(&leaf_file(&bed, "personal/setup"));
    for n in ["a", "b", "c", "d"] {
        std::fs::rename(
            leaf_file(&bed, &format!("personal/{n}.sh")),
            setup.join(format!("{n}.sh")),
        )
        .unwrap();
    }
    testutil::git(&setup, &["add", "."]);
    testutil::git(&setup, &["commit", "-qm", "setup scripts"]);
    std::fs::remove_file(leaf_file(&bed, "stignore")).unwrap();
    testutil::write(
        &home_file(&bed, "personal/slab-adb.sh"),
        "adb, home's newer copy\n",
    );
    (bed, home)
}

#[test]
fn it_is_five_push_deletes_and_one_pull_with_no_question() {
    let (bed, home) = moved_and_changed();
    let p = plan_of(&bed, &home, true);
    let w = work(&p);
    assert_eq!(w.decision, per_file(&[]), "{w:#?}");
    assert!(w.decision.direction().is_none());
    let f = w.files.as_ref().expect("the dry run's halves");
    assert_eq!(
        f.push.changes,
        lines(&[
            "- personal/a.sh",
            "- personal/b.sh",
            "- personal/c.sh",
            "- personal/d.sh",
            "- stignore"
        ])
    );
    assert_eq!(f.pull.changes, lines(&["~ personal/slab-adb.sh"]));
    assert!(f.sides.is_empty() && f.kept.is_empty() && f.settles);
    assert!(w.refusals.is_empty(), "{:#?}", w.refusals);
    assert!(!p.blocked(), "no question: {p:#?}");
    // The new repo is its own unit, which the loose halves leave alone.
    let repo = unit(&p, "work/personal/setup", UnitKind::Repo);
    assert_eq!(repo.decision, Decision::Push);
    assert!(
        !f.push
            .changes
            .iter()
            .chain(&f.pull.changes)
            .any(|c| c.contains("setup")),
        "{f:#?}"
    );
    // Each half on its direction's line; the push line also carries the
    // new repo (its files, `.git` included), and the halves' deletions.
    let s = p.summary();
    assert_eq!(s[0], "pull ← home: 0 repos, 1 files changed, 0 deleted");
    assert!(
        s[1].starts_with("push → home: 1 repos, ") && s[1].ends_with(", 5 deleted"),
        "{s:?}"
    );
}

#[test]
fn it_applies_both_halves_and_the_next_plan_is_unchanged() {
    let (bed, home) = moved_and_changed();
    let r = yes(&bed, &home);
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    let a = r.applied.iter().find(|a| a.rel == "work").unwrap();
    assert_eq!(a.action, "per file");
    assert_eq!((a.files_changed, a.deleted), (1, 5));
    assert_eq!(a.pulled, lines(&["~ personal/slab-adb.sh"]));
    assert!(a.push.is_some(), "home's push run keeps what it deleted");
    assert!(a.backup.is_none(), "nothing was taken over the leaf's copy");

    for n in ["a", "b", "c", "d"] {
        assert!(!home_file(&bed, &format!("personal/{n}.sh")).exists());
        assert_eq!(
            read(&home_file(&bed, &format!("personal/setup/{n}.sh"))),
            format!("{n}\n"),
            "the repo went over as a unit of its own"
        );
        let kept = find(&bed.home_dirs.backup(), &format!("{n}.sh")).expect("push backup");
        assert_eq!(read(&kept), format!("{n}\n"));
    }
    assert!(!home_file(&bed, "stignore").exists());
    assert!(find(&bed.home_dirs.backup(), "stignore").is_some());
    assert_eq!(
        read(&leaf_file(&bed, "personal/slab-adb.sh")),
        "adb, home's newer copy\n"
    );
    assert!(leaf_markers(&bed).is_empty() && home_markers(&bed).is_empty());
    assert!(has_files(&bed));
    settled(&bed, &home);
    let p = plan_of(&bed, &home, true);
    assert_eq!(
        unit(&p, "work/personal/setup", UnitKind::Repo).decision,
        Decision::Nothing {
            why: "unchanged".into()
        }
    );
    assert!(!p.applies_anything(), "{:#?}", p.summary());
}
