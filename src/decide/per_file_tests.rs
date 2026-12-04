//! Every row of the per-file table (brief D2), its two tree rules, and the
//! answers.

use super::*;
use crate::native::manifest::EntryKind;

pub(crate) fn f(rel: &str, size: u64, mtime: i64) -> Entry {
    Entry {
        rel: rel.into(),
        kind: EntryKind::File,
        size,
        mtime_ns: mtime,
        mode: 0o644,
        link: None,
    }
}

pub(crate) fn d(rel: &str) -> Entry {
    Entry {
        rel: rel.into(),
        kind: EntryKind::Dir,
        size: 0,
        mtime_ns: 0,
        mode: 0o755,
        link: None,
    }
}

pub(crate) fn ln(rel: &str, to: &str, mode: u32) -> Entry {
    Entry {
        rel: rel.into(),
        kind: EntryKind::Symlink,
        size: 0,
        mtime_ns: 0,
        mode,
        link: Some(to.into()),
    }
}

pub(crate) fn mode(mut e: Entry, m: u32) -> Entry {
    e.mode = m;
    e
}

pub(crate) fn man(mut entries: Vec<Entry>) -> Manifest {
    entries.sort();
    Manifest {
        entries,
        ..Manifest::default()
    }
}

fn sides(home: Vec<Entry>, leaf: Vec<Entry>) -> Sides {
    Sides {
        home: man(home).entries,
        leaf: man(leaf).entries,
        unresolved: vec![],
    }
}

/// Decide with one baseline both sides agreed on.
fn run(base: Vec<Entry>, home: Vec<Entry>, leaf: Vec<Entry>) -> FileOutcome {
    decide_files(&sides(base.clone(), base), &man(home), &man(leaf), &[])
}

fn set(paths: &[&str]) -> BTreeSet<String> {
    paths.iter().map(|p| p.to_string()).collect()
}

fn open(paths: &[&str]) -> Vec<FileConflict> {
    paths
        .iter()
        .map(|p| FileConflict {
            path: p.to_string(),
            take: None,
        })
        .collect()
}

#[test]
fn neither_side_changed_is_nothing() {
    let base = vec![d("a"), f("a/x", 1, 10), ln("l", "a", 0o755)];
    assert_eq!(
        run(base.clone(), base.clone(), base),
        FileOutcome::default()
    );
}

/// Each side is compared with its own baseline entry: a link mode one OS
/// keeps and the other does not is no change on either.
#[test]
fn sides_differing_only_where_they_always_did_are_nothing() {
    let base = sides(vec![ln("l", "a", 0o777)], vec![ln("l", "a", 0o755)]);
    let out = decide_files(
        &base,
        &man(vec![ln("l", "a", 0o777)]),
        &man(vec![ln("l", "a", 0o755)]),
        &[],
    );
    assert_eq!(out, FileOutcome::default());
}

#[test]
fn changed_on_home_only_goes_over_each_way() {
    let base = vec![
        d("a"),
        f("a/mod", 1, 10),
        f("a/del", 1, 10),
        f("mode", 1, 10),
    ];
    let home = vec![
        d("a"),
        f("a/mod", 2, 20),
        f("a/add", 1, 30),
        d("empty"),
        mode(f("mode", 1, 10), 0o600),
    ];
    let out = run(base.clone(), home, base);
    assert_eq!(out.pull, set(&["a/add", "a/del", "a/mod", "empty", "mode"]));
    assert!(out.push.is_empty() && out.conflicts.is_empty() && out.kept.is_empty());
}

#[test]
fn changed_on_the_leaf_only_goes_over_each_way() {
    let base = vec![d("e"), f("x", 1, 10), ln("l", "x", 0o755), d("k")];
    // An empty directory deleted, a link retargeted, a file become a
    // directory, a directory become a link.
    let leaf = vec![
        ln("l", "y", 0o755),
        d("x"),
        f("x/in", 1, 5),
        ln("k", "x", 0o755),
    ];
    let out = run(base.clone(), base, leaf);
    assert_eq!(out.push, set(&["e", "k", "l", "x", "x/in"]));
    assert!(out.pull.is_empty() && out.conflicts.is_empty());
}

#[test]
fn both_gone_and_both_the_same_now_are_nothing() {
    let base = vec![f("gone", 1, 10), f("same", 1, 10)];
    let now = vec![f("same", 2, 20), f("added-alike", 3, 30)];
    let out = run(base, now.clone(), now);
    assert_eq!(out, FileOutcome::default());
}

/// Two machines making the same edit on their own differ in mtime: by its
/// entries alone that is a conflict, never a silent pick. Only the dry run's
/// comparison of the bytes settles it (`per_file_same_tests.rs`).
#[test]
fn the_same_edit_made_twice_is_a_conflict() {
    let base = vec![f("x", 1, 10)];
    let out = run(base, vec![f("x", 2, 20)], vec![f("x", 2, 21)]);
    assert_eq!(out.conflicts, open(&["x"]));
    assert!(out.push.is_empty() && out.pull.is_empty());
}

#[test]
fn modified_against_deleted_keeps_the_modified_copy_both_ways() {
    let base = vec![f("h-mod", 1, 10), f("l-mod", 1, 10)];
    let home = vec![f("h-mod", 2, 20)];
    let leaf = vec![f("l-mod", 2, 20)];
    let out = run(base, home, leaf);
    assert_eq!(out.pull, set(&["h-mod"]));
    assert_eq!(out.push, set(&["l-mod"]));
    assert_eq!(out.kept, vec!["h-mod".to_string(), "l-mod".to_string()]);
    assert!(out.conflicts.is_empty());
}

/// The leaf deleted a directory while home changed a file in it: the file
/// comes back, and the directory's deletion goes to home, where
/// [`crate::native::select::desired`] keeps it for the child.
#[test]
fn a_directory_deleted_while_a_file_under_it_changed_keeps_the_file() {
    let base = vec![d("dir"), f("dir/x", 1, 10), f("dir/y", 1, 10)];
    let home = vec![d("dir"), f("dir/x", 2, 20), f("dir/y", 1, 10)];
    let out = run(base, home, vec![]);
    assert_eq!(out.pull, set(&["dir/x"]));
    assert_eq!(out.push, set(&["dir", "dir/y"]));
    assert_eq!(out.kept, vec!["dir/x".to_string()]);
}

#[test]
fn added_on_both_alike_is_nothing_and_differently_a_conflict() {
    let out = run(vec![], vec![f("x", 1, 10)], vec![f("x", 1, 10)]);
    assert_eq!(out, FileOutcome::default());
    let out = run(vec![], vec![f("x", 1, 10)], vec![f("x", 2, 10)]);
    assert_eq!(out.conflicts, open(&["x"]));
}

#[test]
fn modified_differently_on_both_is_a_conflict_and_modes_count() {
    let base = vec![f("x", 1, 10), f("m", 1, 10), d("dm")];
    let home = vec![
        f("x", 2, 20),
        mode(f("m", 1, 10), 0o600),
        mode(d("dm"), 0o700),
    ];
    let leaf = vec![
        f("x", 3, 30),
        mode(f("m", 1, 10), 0o640),
        mode(d("dm"), 0o750),
    ];
    let out = run(base, home, leaf);
    assert_eq!(out.conflicts, open(&["dm", "m", "x"]));
}

/// A directory conflicting only in its mode does not hold its children:
/// they are decided by themselves.
/// Review R0-09: a path gone on both sides is no change under the kind
/// change, which goes over.
/// Kinds that differ on both sides: the conflict holds the subtree, so a
/// child added under one side's directory does not go over by itself.
/// The answer to a conflict holding a subtree takes the whole subtree.
/// An answer naming no conflict moves nothing.
/// Changed compares the whole entry against the side's own baseline; the
/// same across sides is the transfer's comparison, so a link's mode alone
/// does not make two equal links differ.
#[test]
fn changed_uses_the_whole_entry_and_the_same_the_transfers_fields() {
    let base = sides(vec![ln("l", "a", 0o777)], vec![ln("l", "a", 0o755)]);
    // Both retarget to `b`; the modes stay each side's.
    let out = decide_files(
        &base,
        &man(vec![ln("l", "b", 0o777)]),
        &man(vec![ln("l", "b", 0o755)]),
        &[],
    );
    assert_eq!(out, FileOutcome::default());
    // The leaf's link mode alone changed: a change of the leaf's.
    let out = decide_files(
        &base,
        &man(vec![ln("l", "a", 0o777)]),
        &man(vec![ln("l", "a", 0o700)]),
        &[],
    );
    assert_eq!(out.push, set(&["l"]));
}

/// A path neither walk lists (a repo the unit now leaves out) is not
/// decided: gone from both now, it is "both gone".
#[test]
fn a_path_both_walks_leave_out_is_not_moved() {
    let base = vec![d("r"), f("r/x", 1, 10), f("keep", 1, 10)];
    let now = vec![f("keep", 1, 10)];
    let out = run(base, now.clone(), now);
    assert_eq!(out, FileOutcome::default());
}

/// The 2026-12-03 case, as the table sees it: the leaf moved four scripts
/// into a new repo (which its walk leaves out) and deleted `stignore`;
/// home changed `slab-adb.sh`.
#[test]
fn the_december_third_case_is_five_push_deletes_and_one_pull() {
    let base = vec![
        d("personal"),
        f("personal/a.sh", 1, 10),
        f("personal/b.sh", 1, 10),
        f("personal/c.sh", 1, 10),
        f("personal/d.sh", 1, 10),
        f("personal/slab-adb.sh", 1, 10),
        f("stignore", 1, 10),
    ];
    let home = {
        let mut h = base.clone();
        h.retain(|e| e.rel != "personal/slab-adb.sh");
        h.push(f("personal/slab-adb.sh", 2, 20));
        h
    };
    let leaf = vec![d("personal"), f("personal/slab-adb.sh", 1, 10)];
    let out = run(base, home, leaf);
    assert_eq!(
        out.push,
        set(&[
            "personal/a.sh",
            "personal/b.sh",
            "personal/c.sh",
            "personal/d.sh",
            "stignore"
        ])
    );
    assert_eq!(out.pull, set(&["personal/slab-adb.sh"]));
    assert!(out.conflicts.is_empty() && out.kept.is_empty());
}

#[path = "per_file_tree_tests.rs"]
mod tree;

#[path = "per_file_same_tests.rs"]
mod same;
