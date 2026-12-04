use super::*;
use crate::decide::per_file::tests::{d, f, ln, man};
use crate::native::select::{desired, half};

fn sides(home: Vec<Entry>, leaf: Vec<Entry>) -> Sides {
    Sides {
        home: man(home).entries,
        leaf: man(leaf).entries,
        unresolved: vec![],
    }
}

fn set(p: &[&str]) -> BTreeSet<String> {
    p.iter().map(|s| s.to_string()).collect()
}

#[test]
fn sides_alike_now_are_recorded_as_they_are() {
    let base = sides(vec![f("a", 1, 1)], vec![f("a", 1, 1)]);
    let now = man(vec![f("a", 2, 2), d("n")]);
    let r = record(&base, &now, &now, None, vec![], &[]);
    assert_eq!(r.sides, sides(now.entries.clone(), now.entries.clone()));
    assert!(r.exact && r.missed.is_empty());
}

/// A skipped conflict keeps its old entries, so it reads as changed again,
/// and the hashes cannot stand: not exact.
#[test]
fn a_skipped_conflict_keeps_the_old_entries_and_is_not_exact() {
    let base = sides(vec![f("x", 1, 1)], vec![f("x", 1, 1)]);
    let home = man(vec![f("x", 2, 2)]);
    let leaf = man(vec![f("x", 3, 3)]);
    let r = record(&base, &home, &leaf, None, vec!["x".into()], &[]);
    assert_eq!(r.sides.home, base.home);
    assert_eq!(r.sides.leaf, base.leaf);
    assert_eq!(r.sides.unresolved, vec!["x".to_string()]);
    assert!(!r.exact);
}

fn pushed(base: &Sides, home: &Manifest, leaf: &Manifest, take: &[&str]) -> (Manifest, Diffed) {
    let want = desired(home, leaf, &set(take));
    let h = half(home.clone(), &want, vec![]);
    let _ = base;
    (want, h)
}

use crate::native::transfer::Diffed;

#[test]
fn a_pushed_path_records_what_was_sent_on_both_sides() {
    let base = sides(vec![f("x", 1, 1)], vec![f("x", 1, 1)]);
    let leaf = man(vec![f("x", 2, 2)]);
    let home0 = man(vec![f("x", 1, 1)]);
    let (want, h) = pushed(&base, &home0, &leaf, &["x"]);
    let empty = half(leaf.clone(), &leaf, vec![]);
    let halves = (
        Half {
            changes: &h.changes,
            want: &want,
        },
        Half {
            changes: &empty.changes,
            want: &leaf,
        },
    );
    // Home now holds what was sent.
    let r = record(&base, &leaf, &leaf, Some(halves), vec![], &[]);
    assert!(r.exact && r.missed.is_empty());
    assert_eq!(r.sides.home, leaf.entries);
    // Edited on the leaf after it was sent (review R0-01): recorded as sent,
    // so it reads as changed next time, and the hashes cannot stand.
    let edited = man(vec![f("x", 3, 3)]);
    let r = record(&base, &leaf, &edited, Some(halves), vec![], &[]);
    assert_eq!(r.sides.leaf, leaf.entries, "as sent");
    assert!(!r.exact);
    assert!(r.missed.is_empty(), "home holds what was sent");
    // Home does not hold it: the half did not land.
    let r = record(&base, &home0, &leaf, Some(halves), vec![], &[]);
    assert_eq!(r.missed, vec!["x".to_string()]);
}

/// A directory the push half deleted that home's receiver kept, since it
/// holds what the unit does not sync (review R0-02): done, recorded as it
/// is on each side, so the next sync reads both as unchanged.
#[test]
fn a_directory_the_receiver_kept_is_done_and_recorded_as_it_is() {
    let both = vec![d("foo"), f("foo/a", 1, 1), f("keep", 1, 1)];
    let base = sides(both.clone(), both.clone());
    let leaf = man(vec![f("keep", 1, 1)]);
    let home0 = man(both);
    let (want, h) = pushed(&base, &home0, &leaf, &["foo", "foo/a"]);
    let empty = half(leaf.clone(), &leaf, vec![]);
    let home_after = man(vec![d("foo"), f("keep", 1, 1)]);
    let halves = (
        Half {
            changes: &h.changes,
            want: &want,
        },
        Half {
            changes: &empty.changes,
            want: &leaf,
        },
    );
    let r = record(&base, &home_after, &leaf, Some(halves), vec![], &[]);
    assert!(r.missed.is_empty(), "{:?}", r.missed);
    assert!(r.exact);
    assert_eq!(r.sides.home, home_after.entries);
    assert_eq!(r.sides.leaf, leaf.entries);
    // ... and the same on the leaf, for a pull half.
    let (want, p) = pushed(&base, &home0, &leaf, &["foo", "foo/a"]);
    let halves = (
        Half {
            changes: &empty.changes,
            want: &leaf,
        },
        Half {
            changes: &p.changes,
            want: &want,
        },
    );
    let r = record(&base, &leaf, &home_after, Some(halves), vec![], &[]);
    assert!(r.missed.is_empty() && r.exact, "{r:?}");
    assert_eq!(r.sides.leaf, home_after.entries);
}

/// R0-10 on the record side (review R1A-06): a link alike on both sides
/// (one target) whose modes differ, as a macOS and a Linux link's do, is
/// recorded as each side has it, so the record stays exact.
#[test]
fn alike_links_keep_each_sides_mode() {
    let base = sides(vec![], vec![]);
    let home = man(vec![ln("l", "t", 0o777)]);
    let leaf = man(vec![ln("l", "t", 0o755)]);
    let r = record(&base, &home, &leaf, None, vec![], &[]);
    assert_eq!(r.sides.home, home.entries);
    assert_eq!(r.sides.leaf, leaf.entries);
    assert!(r.exact && r.missed.is_empty());
}

/// Review EXB-03: a path a half deleted has landed only if it is gone, or
/// is a directory the receiver kept; a file, or a link, left there has not.
#[test]
fn a_deleted_file_still_there_has_not_landed() {
    assert!(landed(None, None));
    assert!(landed(None, Some(&d("dir"))));
    assert!(!landed(None, Some(&f("x", 1, 1))));
    assert!(!landed(None, Some(&ln("l", "t", 0o777))));
    // The push half deleted `x`, and `x` is back on home before the re-read:
    // missed, so the unit stops rather than record a file the leaf lacks.
    let base = sides(vec![f("x", 1, 1)], vec![f("x", 1, 1)]);
    let leaf = man(vec![]);
    let home0 = man(vec![f("x", 1, 1)]);
    let (want, h) = pushed(&base, &home0, &leaf, &["x"]);
    let empty = half(leaf.clone(), &leaf, vec![]);
    let halves = (
        Half {
            changes: &h.changes,
            want: &want,
        },
        Half {
            changes: &empty.changes,
            want: &leaf,
        },
    );
    let back = man(vec![f("x", 2, 2)]);
    let r = record(&base, &back, &leaf, Some(halves), vec![], &[]);
    assert_eq!(r.missed, vec!["x".to_string()]);
    let r = record(&base, &leaf, &leaf, Some(halves), vec![], &[]);
    assert!(r.missed.is_empty() && r.exact, "gone: landed: {r:?}");
}
