//! Which would-be conflicts a dry run compares by their bytes.

use super::*;
use crate::decide::per_file::tests::{d, f, man, mode};
use crate::decide::{FileConflict, Take};

fn conflicts(paths: &[(&str, Option<Take>)]) -> FileOutcome {
    FileOutcome {
        conflicts: paths
            .iter()
            .map(|(p, take)| FileConflict {
                path: p.to_string(),
                take: *take,
            })
            .collect(),
        ..FileOutcome::default()
    }
}

fn rels(v: &[(Entry, Entry)]) -> Vec<&str> {
    v.iter().map(|(h, _)| h.rel.as_str()).collect()
}

#[test]
fn only_open_unskipped_conflicts_between_comparable_files_are_candidates() {
    let home = man(vec![
        f("a", 5, 1),
        f("answered", 5, 1),
        f("skipped", 5, 1),
        f("size", 5, 1),
        mode(f("mode", 5, 1), 0o600),
        d("dir"),
    ]);
    let leaf = man(vec![
        f("a", 5, 2),
        f("answered", 5, 2),
        f("skipped", 5, 2),
        f("size", 4, 2),
        f("mode", 5, 2),
        mode(d("dir"), 0o700),
    ]);
    let out = conflicts(&[
        ("a", None),
        ("answered", Some(Take::Home)),
        ("dir", None),
        ("mode", None),
        ("size", None),
        ("skipped", None),
    ]);
    let c = candidates(&out, &home, &leaf, &["skipped".into()]);
    assert_eq!(c, vec![(f("a", 5, 1), f("a", 5, 2))]);
}

#[test]
fn candidates_stop_at_the_byte_budget_and_smaller_ones_still_fit() {
    let half = COMPARE_BYTES / 2;
    let home = man(vec![
        f("a", half, 1),
        f("b", half + 1, 1),
        f("c", half, 1),
        f("d", 1, 1),
    ]);
    let leaf = man(vec![
        f("a", half, 2),
        f("b", half + 1, 2),
        f("c", half, 2),
        f("d", 1, 2),
    ]);
    let all = [("a", None), ("b", None), ("c", None), ("d", None)];
    let c = candidates(&conflicts(&all), &home, &leaf, &[]);
    // `a` and `c` fill it exactly; `b` and `d` are asked about.
    assert_eq!(rels(&c), ["a", "c"]);
    let c = candidates(&conflicts(&all[1..]), &home, &leaf, &[]);
    assert_eq!(rels(&c), ["b", "d"]);
}
