//! A file conflict's question and answers (rev 25, brief D3).

use super::super::tests::{PLAIN, ask_with, conflict, plan};
use super::super::{Answers, unresolved};
use super::*;
use crate::decide::{Decision, FileConflict, Resolution, Take};
use crate::plan::apply::FileRef;
use crate::plan::{ConflictSides, FilePlan};
use crate::units::UnitKind;

fn file(size: u64, secs: i64) -> Entry {
    Entry {
        rel: "x".into(),
        kind: EntryKind::File,
        size,
        mtime_ns: secs * 1_000_000_000 + 7,
        mode: 0o644,
        link: None,
    }
}

/// `work`, decided per file, with a file conflict at each of `paths`.
fn per_file(paths: &[(&str, Option<Entry>, Option<Entry>)]) -> PlannedUnit {
    let mut u = conflict("work", UnitKind::Loose);
    u.decision = Decision::PerFile {
        resumed: false,
        conflicts: paths
            .iter()
            .map(|(p, _, _)| FileConflict {
                path: p.to_string(),
                take: None,
            })
            .collect(),
    };
    u.files = Some(FilePlan {
        sides: paths
            .iter()
            .map(|(p, home, leaf)| ConflictSides {
                path: p.to_string(),
                home: home.clone(),
                leaf: leaf.clone(),
            })
            .collect(),
        ..Default::default()
    });
    u
}

#[test]
fn the_question_shows_each_copys_size_and_time() {
    let u = per_file(&[(
        "personal/slab-adb.sh",
        Some(file(1200, 1_796_289_160)),
        Some(file(1434, 1_796_294_402)),
    )]);
    let q = question(&plan(vec![]), &u, "personal/slab-adb.sh", PLAIN);
    assert_eq!(
        q,
        "File conflict: work/personal/slab-adb.sh (both changed since baseline)\n\
         \x20 thistledown  1.2 kB  2026-12-03T09:12:40Z\n\
         \x20 birchbook    1.4 kB  2026-12-03T10:40:02Z\n\
         \x20 1) use thistledown's copy  (pull: birchbook's is kept in a backup here)\n\
         \x20 2) use birchbook's copy  (push: thistledown's is kept in its push backup)\n\
         \x20 s) skip: leave it as it is, and sync the rest\n"
    );
}

#[test]
fn a_directory_a_link_and_a_deleted_copy_say_what_they_are() {
    let mut dir = file(0, 0);
    dir.kind = EntryKind::Dir;
    let mut link = file(0, 0);
    link.kind = EntryKind::Symlink;
    link.link = Some("../elsewhere".into());
    assert_eq!(side(Some(&dir)), "directory");
    assert_eq!(side(Some(&link)), "link → ../elsewhere");
    assert_eq!(side(None), "deleted");
    let u = per_file(&[("d", Some(dir), Some(link))]);
    let q = question(&plan(vec![]), &u, "d", PLAIN);
    assert!(q.contains("thistledown  directory\n"), "{q}");
    assert!(q.contains("birchbook    link → ../elsewhere\n"), "{q}");
}

/// In plan order, each file by itself, beside a unit's conflict; an answer
/// names its file, a skip its `<unit>/<path>`.
#[test]
fn each_file_conflict_is_asked_and_answered_by_itself() {
    let mut answered = per_file(&[("a", None, None), ("b", None, None), ("c", None, None)]);
    if let Decision::PerFile { conflicts, .. } = &mut answered.decision {
        conflicts[1].take = Some(Take::Leaf);
    }
    let p = plan(vec![conflict("other", UnitKind::Repo), answered]);
    let (a, out) = ask_with(&p, "1\n2\ns\n");
    let a = a.expect("answered");
    assert_eq!(
        out.matches("Which? [1/2/s] ").count(),
        3,
        "b has its answer"
    );
    let at = |s: &str| out.find(s).unwrap_or_else(|| panic!("{s}: {out}"));
    assert!(at("Repo conflict: other") < at("File conflict: work/a"));
    assert!(!out.contains("File conflict: work/b"));
    assert_eq!(
        a.resolve,
        vec![
            Resolution {
                rel: "other".into(),
                take: Take::Home,
                path: None,
            },
            Resolution {
                rel: "work".into(),
                take: Take::Leaf,
                path: Some("a".into()),
            },
        ]
    );
    assert_eq!(
        a.skip_files,
        vec![FileRef {
            rel: "work".into(),
            path: "c".into()
        }]
    );
    assert!(a.skip.is_empty() && a.skipped() && a.takes("work"));
}

#[test]
fn ending_the_input_mid_file_sends_nothing() {
    let p = plan(vec![per_file(&[("a", None, None), ("b", None, None)])]);
    assert_eq!(ask_with(&p, "1\n").0, None);
}

#[test]
fn skipped_files_end_the_run_in_red_by_unit_and_path() {
    let a = Answers {
        skip: vec!["work/r".into()],
        skip_files: vec![FileRef {
            rel: "work".into(),
            path: "both.txt".into(),
        }],
        ..Default::default()
    };
    assert_eq!(
        unresolved(&a, PLAIN),
        "2 conflicts left unresolved; the next sync asks again:\n  work/r\n  work/both.txt\n"
    );
    let red = unresolved(&a, crate::cli::render::Style { color: true });
    assert!(red.contains("\x1b[31m  work/both.txt") || red.contains("\x1b[31mwork/both.txt"));
}
