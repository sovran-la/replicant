//! Would-be conflicts settled by their bytes (rev 25, owner decision
//! 2026-12-03): only between two regular files of one size and mode.

use super::*;

/// Decide with one agreed baseline, `same` found equal by their bytes.
fn with(base: Vec<Entry>, home: Vec<Entry>, leaf: Vec<Entry>, same: &[&str]) -> FileOutcome {
    let base = sides(base.clone(), base);
    decide_files_with(&base, &man(home), &man(leaf), &[], &set(same))
}

#[test]
fn the_same_bytes_added_or_modified_on_both_settle_with_each_sides_entry() {
    let base = vec![f("mod", 1, 10)];
    let home = vec![f("add", 5, 20), f("mod", 2, 20)];
    let leaf = vec![f("add", 5, 31), f("mod", 2, 32)];
    let out = with(base, home, leaf, &["add", "mod"]);
    assert!(out.conflicts.is_empty(), "{out:?}");
    assert!(out.push.is_empty() && out.pull.is_empty() && out.kept.is_empty());
    assert_eq!(
        out.same,
        vec![
            (f("add", 5, 20), f("add", 5, 31)),
            (f("mod", 2, 20), f("mod", 2, 32))
        ]
    );
}

#[test]
fn without_the_bytes_compared_it_is_still_a_conflict() {
    let out = with(vec![], vec![f("x", 5, 20)], vec![f("x", 5, 31)], &[]);
    assert_eq!(out.conflicts, open(&["x"]));
    assert!(out.same.is_empty());
}

/// `same` is no licence: a path it names settles only where the table
/// would ask about two comparable files.
#[test]
fn a_named_path_that_is_not_two_comparable_files_is_decided_as_before() {
    let base = vec![f("pull", 1, 10)];
    let home = vec![
        f("size", 5, 20),
        mode(f("mode", 5, 20), 0o755),
        f("pull", 2, 20),
        ln("link", "a", 0o755),
        d("dir"),
    ];
    let leaf = vec![
        f("size", 6, 31),
        f("mode", 5, 31),
        f("pull", 1, 10),
        ln("link", "b", 0o755),
        mode(d("dir"), 0o700),
    ];
    let all = ["size", "mode", "pull", "link", "dir"];
    let out = with(base, home, leaf, &all);
    assert_eq!(out.conflicts, open(&["dir", "link", "mode", "size"]));
    assert_eq!(out.pull, set(&["pull"]));
    assert!(out.same.is_empty());
}

#[test]
fn comparable_is_two_regular_files_of_one_size_and_mode() {
    let a = f("x", 5, 1);
    assert!(comparable(Some(&a), Some(&f("x", 5, 2))));
    assert!(!comparable(Some(&a), Some(&f("x", 6, 1))));
    assert!(!comparable(Some(&a), Some(&mode(f("x", 5, 1), 0o600))));
    assert!(!comparable(Some(&a), None));
    assert!(!comparable(None, None));
    assert!(!comparable(
        Some(&ln("x", "t", 0o644)),
        Some(&ln("x", "t", 0o644))
    ));
    assert!(!comparable(Some(&d("x")), Some(&d("x"))));
}
