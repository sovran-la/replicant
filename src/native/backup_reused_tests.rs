//! A run reused across syncs keeps every copy (review E2B-01): what an
//! earlier sync kept stays, the newer copy goes beside it under the next
//! free `<name>.~<n>`; what this transfer kept already is not kept twice;
//! and a copy that cannot be kept fails, the path left where it is.

use super::*;
use crate::testutil::write;
use std::os::unix::fs::PermissionsExt as _;

fn read(p: &Path) -> String {
    fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

fn denied(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::Error::from_raw_os_error(libc::EACCES))
}

/// Each sync's backup is a new instance over the same run.
#[test]
fn each_sync_keeps_its_copy_beside_the_earlier_ones() {
    let t = tempfile::tempdir().unwrap();
    let (unit, run) = (t.path().join("unit"), t.path().join("run"));
    for (n, text) in ["L1", "L2", "L3"].iter().enumerate() {
        // Replaced, as a receiver does: never written in place through the
        // run's hard link.
        let _ = fs::remove_file(unit.join("d/x"));
        write(&unit.join("d/x"), text);
        let b = Backup::new(run.clone()).reused();
        match n % 2 {
            0 => b.keep_beside(&unit.join("d/x"), "d/x").unwrap(),
            _ => b.keep(&unit.join("d/x"), "d/x").unwrap(),
        }
    }
    assert_eq!(read(&run.join("d/x")), "L1");
    assert_eq!(read(&run.join("d/x.~2")), "L2");
    assert_eq!(read(&run.join("d/x.~3")), "L3");
    assert_eq!(names(&run.join("d")), ["x", "x.~2", "x.~3"]);
    assert_eq!(read(&unit.join("d/x")), "L3", "kept beside: still there");
}

/// One transfer visiting a path twice (replaced, then deleted) keeps only
/// the copy from before it touched the path, whatever the run held.
#[test]
fn a_path_this_transfer_kept_is_not_kept_twice() {
    let t = tempfile::tempdir().unwrap();
    let (unit, run) = (t.path().join("unit"), t.path().join("run"));
    write(&run.join("x"), "earlier sync's");
    write(&unit.join("x"), "before");
    let b = Backup::new(run.clone()).reused();
    b.keep_beside(&unit.join("x"), "x").unwrap();
    fs::remove_file(unit.join("x")).unwrap();
    write(&unit.join("x"), "what this transfer wrote");
    b.clone().keep(&unit.join("x"), "x").unwrap();
    assert!(!unit.join("x").exists(), "deleted");
    assert_eq!(names(&run), ["x", "x.~2"], "no spurious x.~3");
    assert_eq!(read(&run.join("x.~2")), "before");
    // A directory, moved aside, then made again and deleted.
    write(&unit.join("d/a"), "old a");
    b.keep(&unit.join("d"), "d").unwrap();
    fs::create_dir(unit.join("d")).unwrap();
    b.keep(&unit.join("d"), "d").unwrap();
    assert!(!unit.join("d").exists());
    assert_eq!(names(&run), ["d", "x", "x.~2"]);
    assert_eq!(read(&run.join("d/a")), "old a");
}

/// A real name that looks like a kept copy's is never written over.
#[test]
fn a_name_the_run_holds_is_skipped_never_replaced() {
    let t = tempfile::tempdir().unwrap();
    let (unit, run) = (t.path().join("unit"), t.path().join("run"));
    write(&run.join("x"), "L1");
    write(&run.join("x.~2"), "a real file called x.~2");
    write(&unit.join("x"), "L2");
    Backup::new(run.clone())
        .reused()
        .keep(&unit.join("x"), "x")
        .unwrap();
    assert_eq!(read(&run.join("x.~2")), "a real file called x.~2");
    assert_eq!(read(&run.join("x.~3")), "L2");
    // And that real file, taken again, goes beside itself.
    write(&unit.join("x.~2"), "its next copy");
    let b = Backup::new(run.clone()).reused();
    b.keep(&unit.join("x.~2"), "x.~2").unwrap();
    assert_eq!(read(&run.join("x.~2.~2")), "its next copy");
}

#[test]
fn directories_and_links_are_kept_beside_too() {
    let t = tempfile::tempdir().unwrap();
    let (unit, run) = (t.path().join("unit"), t.path().join("run"));
    write(&run.join("d/a"), "earlier a");
    std::os::unix::fs::symlink("old", run.join("l")).unwrap();
    write(&unit.join("d/a"), "newer a");
    write(&unit.join("d/b"), "newer b");
    std::os::unix::fs::symlink("new", unit.join("l")).unwrap();
    let b = Backup::new(run.clone()).reused();
    b.keep(&unit.join("d"), "d").unwrap();
    b.keep_beside(&unit.join("l"), "l").unwrap();
    assert_eq!(read(&run.join("d/a")), "earlier a");
    assert_eq!(names(&run.join("d.~2")), ["a", "b"]);
    assert_eq!(read(&run.join("d.~2/a")), "newer a");
    assert_eq!(fs::read_link(run.join("l")).unwrap(), Path::new("old"));
    assert_eq!(fs::read_link(run.join("l.~2")).unwrap(), Path::new("new"));
}

/// An earlier copy that is a file, or a link, where this path needs a
/// directory: the path's tree goes under that name's next free one, and
/// is never followed through the link.
#[test]
fn a_file_or_link_in_the_way_of_a_parent_moves_the_tree_aside() {
    let t = tempfile::tempdir().unwrap();
    let (unit, run) = (t.path().join("unit"), t.path().join("run"));
    let outside = t.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    write(&run.join("p"), "earlier p, a file");
    std::os::unix::fs::symlink(&outside, run.join("q")).unwrap();
    write(&unit.join("p/a"), "a");
    write(&unit.join("p/b"), "b");
    write(&unit.join("q/c"), "c");
    let b = Backup::new(run.clone()).reused();
    for rel in ["p/a", "p/b", "q/c"] {
        b.keep_beside(&unit.join(rel), rel).unwrap();
    }
    assert_eq!(read(&run.join("p")), "earlier p, a file");
    assert_eq!(names(&run.join("p.~2")), ["a", "b"], "one tree for both");
    assert_eq!(read(&run.join("q.~2/c")), "c");
    assert!(names(&outside).is_empty(), "the link is not followed");
}

/// A run of its own (home's) fails rather than write through a file in
/// the way, as before.
#[test]
fn a_run_of_its_own_refuses_a_file_in_the_way_of_a_parent() {
    let t = tempfile::tempdir().unwrap();
    write(&t.path().join("run/p"), "kept as a file");
    write(&t.path().join("unit/p/a"), "a");
    let b = Backup::new(t.path().join("run"));
    let err = b
        .keep_beside(&t.path().join("unit/p/a"), "p/a")
        .unwrap_err();
    assert!(err.to_string().contains("not a directory"), "{err}");
}

/// The run already holds the very file (a hard link a rename never
/// replaced, its process gone): nothing to keep again.
#[test]
fn the_very_file_the_run_holds_is_not_copied_again() {
    let t = tempfile::tempdir().unwrap();
    let (unit, run) = (t.path().join("unit"), t.path().join("run"));
    write(&unit.join("x"), "L1");
    fs::create_dir_all(&run).unwrap();
    fs::hard_link(unit.join("x"), run.join("x")).unwrap();
    let b = Backup::new(run.clone()).reused();
    b.keep_beside(&unit.join("x"), "x").unwrap();
    b.keep(&unit.join("x"), "x").unwrap();
    assert_eq!(names(&run), ["x"]);
    assert_eq!(read(&run.join("x")), "L1");
}

#[test]
fn no_free_name_left_fails_and_leaves_the_path() {
    let t = tempfile::tempdir().unwrap();
    let (unit, run) = (t.path().join("unit"), t.path().join("run"));
    for n in ["x", "x.~2", "x.~3"] {
        write(&run.join(n), n);
    }
    write(&unit.join("x"), "L4");
    let b = Backup::new(run.clone()).reused().most(3);
    for keep in [Backup::keep_beside, Backup::keep] {
        let err = keep(&b, &unit.join("x"), "x").unwrap_err().to_string();
        assert!(err.contains("could not back up x"), "{err}");
        assert!(err.contains("x.~2 to x.~3"), "{err}");
        assert_eq!(read(&unit.join("x")), "L4", "left where it is");
    }
    assert_eq!(names(&run), ["x", "x.~2", "x.~3"]);
}

#[test]
fn a_copy_that_cannot_be_kept_fails_and_leaves_the_path() {
    let t = tempfile::tempdir().unwrap();
    let (unit, run) = (t.path().join("unit"), t.path().join("run"));
    write(&run.join("x"), "L1");
    write(&unit.join("x"), "L2");
    let b = Backup::with_rename(run.clone(), denied).reused();
    let err = b.keep(&unit.join("x"), "x").unwrap_err().to_string();
    assert!(err.contains("could not back up x"), "{err}");
    assert_eq!(read(&unit.join("x")), "L2");
    // A run that cannot be written: neither a link nor a copy lands.
    fs::set_permissions(&run, fs::Permissions::from_mode(0o555)).unwrap();
    let b = Backup::new(run.clone()).reused();
    let r = b.keep_beside(&unit.join("x"), "x");
    fs::set_permissions(&run, fs::Permissions::from_mode(0o755)).unwrap();
    let err = r.unwrap_err().to_string();
    assert!(err.contains("could not back up x"), "{err}");
    assert_eq!(read(&unit.join("x")), "L2");
    assert_eq!(names(&run), ["x"]);
    // What failed was not kept: the next try keeps it.
    b.keep_beside(&unit.join("x"), "x").unwrap();
    assert_eq!(read(&run.join("x.~2")), "L2");
}

/// Home's run is its own transfer's, written by each data connection
/// (each its own backup): what one kept is not kept again by another, and
/// no `.~<n>` name appears for rollback to mistake for a path.
#[test]
fn a_run_of_its_own_keeps_the_first_copy_across_connections() {
    let t = tempfile::tempdir().unwrap();
    let (unit, run) = (t.path().join("unit"), t.path().join("run"));
    write(&unit.join("x"), "before the push");
    Backup::new(run.clone())
        .keep_beside(&unit.join("x"), "x")
        .unwrap();
    fs::remove_file(unit.join("x")).unwrap();
    write(&unit.join("x"), "pushed");
    Backup::new(run.clone()).keep(&unit.join("x"), "x").unwrap();
    assert_eq!(names(&run), ["x"]);
    assert_eq!(read(&run.join("x")), "before the push");
}
