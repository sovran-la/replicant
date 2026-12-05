//! A run's name is the time it was made, and two runs never share one.

use super::*;
use crate::timefmt::{compact, parse_compact};

/// Two attempts in the same second get runs of their own, each named so
/// the sweep reads the second it was made; another unit's run that second
/// keeps the plain name.
#[test]
fn runs_made_in_one_second_are_each_their_own() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().join(RESOLVED);
    let when = compact(1_800_000_000);
    let a = new_run(&root, &when, "work").unwrap();
    let b = new_run(&root, &when, "work").unwrap();
    let c = new_run(&root, &when, "work").unwrap();
    let other = new_run(&root, &when, "notes/todo.md").unwrap();
    assert_eq!(a, root.join(&when).join("work"));
    assert_eq!(b, root.join(format!("{when}-2")).join("work"));
    assert_eq!(c, root.join(format!("{when}-3")).join("work"));
    assert_eq!(other, root.join(&when).join("notes/todo.md"));
    for d in [&a, &b, &c, &other] {
        assert!(d.is_dir(), "{}", d.display());
        let name = d.strip_prefix(&root).unwrap().components().next().unwrap();
        let name = name.as_os_str().to_str().unwrap();
        assert_eq!(run_made(name), Some(1_800_000_000), "{name}");
    }
}

/// What is in the way of a run is never taken over.
#[test]
fn a_name_already_there_is_never_reused() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().join(RESOLVED);
    let when = compact(1_800_000_000);
    crate::testutil::write(&root.join(&when).join("work"), "a file, not a run");
    let a = new_run(&root, &when, "work").unwrap();
    assert_eq!(a, root.join(format!("{when}-2")).join("work"));
    assert_eq!(
        std::fs::read_to_string(root.join(&when).join("work")).unwrap(),
        "a file, not a run"
    );
}

#[test]
fn run_made_reads_a_runs_name_and_nothing_looser() {
    let t = 1_800_000_000;
    let when = compact(t);
    assert_eq!(parse_compact(&when), Some(t));
    for good in [when.clone(), format!("{when}-2"), format!("{when}-999")] {
        assert_eq!(run_made(&good), Some(t), "{good}");
    }
    for bad in [
        String::new(),
        format!("{when}-"),
        format!("{when}-1"),
        format!("{when}-0"),
        format!("{when}-02"),
        format!("{when}-2-3"),
        format!("{when}-x"),
        format!("{when}-+2"),
        "19700101T000000".into(),
        "-2".into(),
        "../../etc".into(),
    ] {
        assert_eq!(run_made(&bad), None, "{bad}");
    }
}
