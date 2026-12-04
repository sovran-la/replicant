//! A unit decided per file in the plan's digest and summary (rev 25): each
//! side's deletions and each file conflict's answer count, its halves' sizes
//! and creates do not; each half counts on its direction's line.

use super::*;
use crate::decide::{FileConflict, Take};

fn per_file(push: &[&str], pull: &[&str], take: Option<Take>) -> PlannedUnit {
    let mut u = unit(
        "work",
        Decision::PerFile {
            resumed: false,
            conflicts: vec![FileConflict {
                path: "both.txt".into(),
                take,
            }],
        },
        &[],
    );
    u.diff = None;
    u.files = Some(FilePlan {
        push: diff(push).unwrap(),
        pull: diff(pull).unwrap(),
        sides: vec![ConflictSides {
            path: "both.txt".into(),
            home: None,
            leaf: None,
        }],
        kept: vec![],
        settles: true,
        same: vec![],
    });
    u
}

#[test]
fn each_sides_deletions_and_each_answer_count() {
    let a = plan(vec![per_file(&["- a", "~ b"], &["- c", "+ d"], None)]).digest();
    let same = plan(vec![per_file(&["- a", "~ b2", "+ e"], &["- c"], None)]);
    assert_eq!(same.digest(), a, "creates and updates do not count");
    let mut sized = plan(vec![per_file(&["- a", "~ b"], &["- c", "+ d"], None)]);
    if let Some(f) = sized.units[0].files.as_mut() {
        f.sides[0].home = Some(crate::native::manifest::Entry {
            rel: "both.txt".into(),
            kind: crate::native::manifest::EntryKind::File,
            size: 9,
            mtime_ns: 1,
            mode: 0o644,
            link: None,
        });
    }
    assert_eq!(
        sized.digest(),
        a,
        "a conflict's sizes and times do not count"
    );
    for (what, other) in [
        (
            "one more push deletion",
            per_file(&["- a", "- z"], &["- c"], None),
        ),
        ("one fewer pull deletion", per_file(&["- a"], &[], None)),
        (
            "a deletion moved to the other side",
            per_file(&[], &["- a", "- c"], None),
        ),
        ("an answer", per_file(&["- a"], &["- c"], Some(Take::Home))),
    ] {
        assert_ne!(plan(vec![other]).digest(), a, "{what}");
    }
    let home = plan(vec![per_file(&["- a"], &["- c"], Some(Take::Home))]).digest();
    let leaf = plan(vec![per_file(&["- a"], &["- c"], Some(Take::Leaf))]).digest();
    assert_ne!(home, leaf, "which copy was taken");
}

#[test]
fn each_half_counts_on_its_directions_line() {
    let p = plan(vec![
        per_file(&["- a", "- b", "~ c"], &["+ d"], None),
        unit("other", Decision::Pull, &["~ x", "- y"]),
    ]);
    assert_eq!(
        p.summary(),
        [
            "pull ← home: 0 repos, 2 files changed, 1 deleted",
            "push → home: 0 repos, 1 files changed, 2 deleted",
        ]
    );
    let quiet = plan(vec![per_file(&[], &[], None)]);
    assert_eq!(quiet.summary(), ["per file: 1 units"]);
}
