use super::*;
use crate::changes::ChangeKind;
use crate::decide::per_file::tests::{d, f, ln, man};

fn take(paths: &[&str]) -> BTreeSet<String> {
    paths.iter().map(|p| p.to_string()).collect()
}

fn rels(m: &Manifest) -> Vec<&str> {
    m.entries.iter().map(|e| e.rel.as_str()).collect()
}

#[test]
fn nothing_taken_is_the_target_itself() {
    let t = man(vec![d("a"), f("a/x", 1, 1)]);
    let s = man(vec![f("b", 1, 1)]);
    assert_eq!(desired(&t, &s, &BTreeSet::new()), t);
    assert!(half(t.clone(), &t, vec![]).changes.is_empty());
}

#[test]
fn taken_paths_come_from_the_source_or_go() {
    let t = man(vec![f("keep", 1, 1), f("gone", 1, 1), f("old", 1, 1)]);
    let s = man(vec![f("keep", 9, 9), f("new", 2, 2), f("old", 3, 3)]);
    let want = desired(&t, &s, &take(&["gone", "new", "old"]));
    assert_eq!(rels(&want), vec!["keep", "new", "old"]);
    assert_eq!(want.get("keep"), t.get("keep"), "not taken: untouched");
    assert_eq!(want.get("old"), s.get("old"));
    let h = half(t, &want, vec!["n".into()]);
    let lines: Vec<(ChangeKind, &str)> = h
        .itemized
        .changes
        .iter()
        .map(|c| (c.kind, c.path.as_str()))
        .collect();
    assert_eq!(
        lines,
        vec![
            (ChangeKind::Delete, "gone"),
            (ChangeKind::Create, "new"),
            (ChangeKind::Update, "old")
        ]
    );
    assert_eq!(h.itemized.notes, vec!["n".to_string()]);
    assert_eq!(written(&h.changes), take(&["gone", "new", "old"]));
}

/// The leaf deleted `d/` while home added `d/new`: home keeps `d/` for its
/// child, and the leaf, given `d/new`, gets `d/` made for it.
#[test]
fn a_directory_is_kept_for_a_child_and_made_for_one() {
    let home = man(vec![d("d"), d("d/e"), f("d/e/new", 1, 1), f("d/old", 1, 1)]);
    let leaf = man(vec![]);
    let to_home = desired(&home, &leaf, &take(&["d", "d/e", "d/old"]));
    assert_eq!(rels(&to_home), vec!["d", "d/e", "d/e/new"]);
    let to_leaf = desired(&leaf, &home, &take(&["d/e/new"]));
    assert_eq!(rels(&to_leaf), vec!["d", "d/e", "d/e/new"]);
    let pull = half(leaf, &to_leaf, vec![]);
    assert_eq!(pull.changes.mkdir.len(), 2, "parents first");
    assert_eq!(pull.changes.send.len(), 1);
}

#[test]
fn a_kind_change_takes_what_lay_under_the_directory() {
    let t = man(vec![d("k"), f("k/a", 1, 1), f("k-sibling", 1, 1)]);
    let s = man(vec![ln("k", "x", 0o755), f("k-sibling", 1, 1)]);
    let want = desired(&t, &s, &take(&["k", "k/a"]));
    assert_eq!(rels(&want), vec!["k", "k-sibling"]);
    let h = half(t, &want, vec![]);
    assert_eq!(h.changes.replace.len(), 1);
}

/// A directory the source has as a directory is made from the source,
/// with its mode.
#[test]
fn a_missing_parent_comes_from_the_source_with_its_mode() {
    let mut src_dir = d("p");
    src_dir.mode = 0o700;
    let s = man(vec![src_dir.clone(), f("p/x", 1, 1)]);
    let want = desired(&man(vec![]), &s, &take(&["p/x"]));
    assert_eq!(want.get("p"), Some(&src_dir));
}

/// Byte order puts `a b`, `a-c` and `a.txt` between `a` and `a/x`: a file
/// `a` drops `a/x` all the same, and only it (review R1A-01).
#[test]
fn what_sorts_between_a_file_and_its_old_children_does_not_save_them() {
    let t = man(vec![
        d("a"),
        f("a b", 1, 1),
        f("a-c", 1, 1),
        f("a.txt", 1, 1),
        d("a/d"),
        f("a/d/y", 1, 1),
        f("a/x", 1, 1),
        f("a0", 1, 1),
    ]);
    let s = man(vec![f("a", 2, 2)]);
    let want = desired(&t, &s, &take(&["a"]));
    assert_eq!(rels(&want), vec!["a", "a b", "a-c", "a.txt", "a0"]);
    assert_eq!(want.get("a"), s.get("a"));
    // The other way round: a directory `a` kept for a child stays one.
    let s = man(vec![d("a"), f("a/x", 3, 3)]);
    let t = man(vec![f("a", 1, 1), f("a b", 1, 1)]);
    let want = desired(&t, &s, &take(&["a", "a/x"]));
    assert_eq!(rels(&want), vec!["a", "a b", "a/x"]);
}

/// A unit the size of a real `work` (100k files) is decided and both halves
/// made well inside a dry run's time: nothing in it is quadratic (review
/// R1A-01; a quadratic prune took seconds per call at 75k in release).
#[test]
fn a_hundred_thousand_files_decide_per_file_in_bounded_time() {
    use crate::baseline_files::Sides;
    use crate::decide::per_file::decide_files;
    use std::time::Duration;
    crate::native::tests_fixture::bounded(Duration::from_secs(60), || {
        let (dirs, per) = (400, 250);
        let mut base = vec![];
        for i in 0..dirs {
            base.push(d(&format!("w/{i:03}")));
            for j in 0..per {
                base.push(f(&format!("w/{i:03}/{j:04}-file.txt"), 1, 1));
            }
        }
        base.push(d("w"));
        let edited = |by: u64| {
            let mut v = base.clone();
            for (n, e) in v.iter_mut().enumerate() {
                if !e.is_dir() && (n as u64).is_multiple_of(by) {
                    e.size = by;
                    e.mtime_ns = by as i64;
                }
            }
            man(v)
        };
        let (leaf, home) = (edited(2), edited(3));
        let sides = Sides {
            home: man(base.clone()).entries,
            leaf: man(base).entries,
            unresolved: vec![],
        };
        let out = decide_files(&sides, &home, &leaf, &[]);
        let want_home = desired(&home, &leaf, &out.push);
        let want_leaf = desired(&leaf, &home, &out.pull);
        let push = half(home, &want_home, vec![]);
        let pull = half(leaf, &want_leaf, vec![]);
        assert!(!out.push.is_empty() && !out.pull.is_empty());
        assert!(!push.changes.send.is_empty() && !pull.changes.send.is_empty());
    });
}
