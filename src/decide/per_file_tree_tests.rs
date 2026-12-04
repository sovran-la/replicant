//! The tree rules (a kind change holds its subtree; review R0-09: paths gone
//! on both sides do not) and how answers land in the halves.

use super::*;

#[test]
fn a_directory_mode_conflict_leaves_its_children_to_their_own_rows() {
    let base = vec![d("dm"), f("dm/a", 1, 10)];
    let home = vec![mode(d("dm"), 0o700), f("dm/a", 2, 20)];
    let leaf = vec![mode(d("dm"), 0o750), f("dm/a", 1, 10)];
    let out = run(base, home, leaf);
    assert_eq!(out.conflicts, open(&["dm"]));
    assert_eq!(out.pull, set(&["dm/a"]));
}

#[test]
fn a_kind_change_against_a_change_under_it_is_one_conflict_at_the_path() {
    // The leaf made directory `d` a file; home added `d/new` under it.
    let base = vec![d("d"), f("d/x", 1, 10)];
    let home = vec![d("d"), f("d/x", 1, 10), f("d/new", 1, 20)];
    let leaf = vec![f("d", 5, 30)];
    let out = run(base, home, leaf);
    assert_eq!(out.conflicts, open(&["d"]));
    assert!(out.push.is_empty() && out.pull.is_empty(), "{out:?}");
}

/// The mirror (review R1A-03): home made directory `d` a file; the leaf
/// added `d/new` under it. Taking home's file would delete the leaf's only
/// copy of `d/new`.
#[test]
fn homes_kind_change_against_a_leaf_addition_under_it_is_one_conflict() {
    let base = vec![d("d"), f("d/x", 1, 10)];
    let home = vec![f("d", 5, 30)];
    let leaf = vec![d("d"), f("d/x", 1, 10), f("d/new", 1, 20)];
    let out = run(base, home, leaf);
    assert_eq!(out.conflicts, open(&["d"]));
    assert!(out.push.is_empty() && out.pull.is_empty(), "{out:?}");
}

#[test]
fn a_kind_change_over_paths_gone_on_both_goes_over() {
    let base = vec![d("d"), f("d/x", 1, 10)];
    let home = vec![d("d")];
    let leaf = vec![f("d", 5, 30)];
    let out = run(base, home, leaf);
    assert!(out.conflicts.is_empty(), "{out:?}");
    assert_eq!(out.push, set(&["d"]));
}

/// Review EXA-01: only what the other side added or modified under a
/// replaced directory holds it. The leaf made `d` a file; home left `d/x` as
/// it was (and edited `y`): one side's change, no question.
#[test]
fn a_kind_change_over_an_unchanged_child_goes_over() {
    let base = vec![d("d"), f("d/x", 1, 10), f("y", 1, 10)];
    let home = vec![d("d"), f("d/x", 1, 10), f("y", 2, 20)];
    let leaf = vec![f("d", 5, 30), f("y", 1, 10)];
    let out = run(base, home, leaf);
    assert!(out.conflicts.is_empty(), "{out:?}");
    assert_eq!(out.push, set(&["d", "d/x"]));
    assert_eq!(out.pull, set(&["y"]));
}

/// The mirror: home made `d` a file; the leaf left `d/x` as it was.
#[test]
fn homes_kind_change_over_an_unchanged_child_goes_over() {
    let base = vec![d("d"), f("d/x", 1, 10), f("y", 1, 10)];
    let home = vec![f("d", 5, 30), f("y", 1, 10)];
    let leaf = vec![d("d"), f("d/x", 1, 10), f("y", 2, 20)];
    let out = run(base, home, leaf);
    assert!(out.conflicts.is_empty(), "{out:?}");
    assert_eq!(out.pull, set(&["d", "d/x"]));
    assert_eq!(out.push, set(&["y"]));
}

#[test]
fn kinds_differing_on_both_hold_the_subtree() {
    let base = vec![f("d", 1, 10)];
    let home = vec![f("d", 2, 20)];
    let leaf = vec![d("d"), f("d/new", 1, 20)];
    let out = run(base, home, leaf);
    assert_eq!(out.conflicts, open(&["d"]));
    assert!(out.push.is_empty() && out.pull.is_empty(), "{out:?}");
}

#[test]
fn an_answered_conflict_goes_in_the_half_of_the_copy_taken_and_a_skipped_one_in_none() {
    let base = vec![f("a", 1, 10), f("b", 1, 10), f("c", 1, 10)];
    let home = vec![f("a", 2, 20), f("b", 2, 20), f("c", 2, 20)];
    let leaf = vec![f("a", 3, 30), f("b", 3, 30), f("c", 3, 30)];
    let answers = [("a".to_string(), Take::Home), ("b".to_string(), Take::Leaf)];
    let out = decide_files(&sides(base.clone(), base), &man(home), &man(leaf), &answers);
    assert_eq!(out.pull, set(&["a"]));
    assert_eq!(out.push, set(&["b"]));
    assert_eq!(
        out.conflicts,
        vec![
            FileConflict {
                path: "a".into(),
                take: Some(Take::Home)
            },
            FileConflict {
                path: "b".into(),
                take: Some(Take::Leaf)
            },
            FileConflict {
                path: "c".into(),
                take: None
            },
        ]
    );
}

#[test]
fn an_answer_to_a_subtree_conflict_takes_the_subtree() {
    let base = vec![d("d"), f("d/x", 1, 10)];
    let home = vec![d("d"), f("d/x", 1, 10), f("d/new", 1, 20)];
    let leaf = vec![f("d", 5, 30)];
    let take_home = [("d".to_string(), Take::Home)];
    let out = decide_files(
        &sides(base.clone(), base.clone()),
        &man(home.clone()),
        &man(leaf.clone()),
        &take_home,
    );
    assert_eq!(out.pull, set(&["d", "d/new", "d/x"]));
    assert!(out.push.is_empty());
    let take_leaf = [("d".to_string(), Take::Leaf)];
    let out = decide_files(
        &sides(base.clone(), base),
        &man(home),
        &man(leaf),
        &take_leaf,
    );
    assert_eq!(out.push, set(&["d", "d/new", "d/x"]));
    assert!(out.pull.is_empty());
}

#[test]
fn an_answer_for_a_path_that_is_no_conflict_is_ignored() {
    let base = vec![f("x", 1, 10)];
    let answers = [("x".to_string(), Take::Leaf)];
    let out = decide_files(
        &sides(base.clone(), base.clone()),
        &man(vec![f("x", 2, 20)]),
        &man(base),
        &answers,
    );
    assert_eq!(out.pull, set(&["x"]));
    assert!(out.push.is_empty() && out.conflicts.is_empty());
}
