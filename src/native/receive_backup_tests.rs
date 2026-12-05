//! The receiver with a backup (home, on a push): what it replaces or
//! deletes is renamed into the push run's directory first.

use super::tests::{file, link, none};
use super::*;
use crate::native::manifest::tests::set_mtime;
use crate::native::manifest::{EntryKind, Manifest};
use crate::testutil::write;

#[test]
fn with_a_backup_what_is_replaced_or_deleted_is_renamed_into_it() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().join("unit");
    write(&root.join("a"), "old a");
    write(&root.join("d/b"), "old b");
    set_mtime(&root.join("a"), 1_000, 5);
    std::os::unix::fs::symlink("a", root.join("l")).unwrap();
    let run = t.path().join("backup/leaf/T/run-1");
    let rx = Receiver::open(&root, false, None, Some(Backup::new(run.clone()))).unwrap();
    rx.file(&file("a", 5, 9, 0o644), b"new a").unwrap();
    rx.symlink(&link("l", "b")).unwrap();
    rx.delete(&[("d/b".into(), false), ("d".into(), true)])
        .unwrap();
    rx.file(&file("new", 1, 1, 0o644), b"n").unwrap();

    assert_eq!(fs::read_to_string(root.join("a")).unwrap(), "new a");
    assert_eq!(fs::read_to_string(run.join("a")).unwrap(), "old a");
    let kept = Manifest::walk(&run, &none(), false).unwrap();
    assert_eq!(
        kept.get("a").unwrap().mtime_ns,
        1_000_000_000_005,
        "renamed, not copied"
    );
    assert_eq!(fs::read_link(run.join("l")).unwrap(), Path::new("a"));
    assert_eq!(fs::read_to_string(run.join("d/b")).unwrap(), "old b");
    assert!(
        !run.join("new").exists(),
        "a created file has nothing to keep"
    );
    assert!(!root.join("d").exists());

    // Replaced again in the same run, which no transfer does: the
    // original stays the backup, and what is there now is left alone
    // (rev 25: a second keep of one path in one transfer fails).
    let err = rx.file(&file("a", 5, 10, 0o644), b"newer").unwrap_err();
    assert!(err.to_string().contains("kept it already"), "{err}");
    assert_eq!(fs::read_to_string(run.join("a")).unwrap(), "old a");
    assert_eq!(fs::read_to_string(root.join("a")).unwrap(), "new a");
}

#[test]
fn a_single_file_units_backup_is_kept_under_its_name() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().join("settings.json");
    write(&root, "old");
    let run = t.path().join("run-1");
    let rx = Receiver::open(&root, true, None, Some(Backup::new(run.clone()))).unwrap();
    rx.file(&file("", 3, 1, 0o644), b"new").unwrap();
    assert_eq!(
        fs::read_to_string(run.join("settings.json")).unwrap(),
        "old"
    );
}

#[test]
fn every_directory_a_run_changes_is_noted_before_it_does() {
    use crate::native::backup::{DirWas, dirs_noted};
    use crate::native::manifest::{Entry, EntryKind};
    use std::os::unix::fs::PermissionsExt;
    let t = tempfile::tempdir().unwrap();
    let (root, run) = (t.path().join("unit"), t.path().join("backup/run-1"));
    let dir = |rel: &str, mode| Entry {
        rel: rel.into(),
        kind: EntryKind::Dir,
        size: 0,
        mtime_ns: 0,
        mode,
        link: None,
    };
    let chmod = |p: &str, m| {
        std::fs::set_permissions(root.join(p), std::fs::Permissions::from_mode(m)).unwrap()
    };
    write(&root.join("gone/x"), "x");
    chmod("gone", 0o700);
    std::fs::create_dir(root.join("empties")).unwrap();
    chmod("empties", 0o750);
    std::fs::create_dir(root.join("opened")).unwrap();
    chmod("opened", 0o555);
    std::fs::create_dir(root.join("same")).unwrap();
    chmod("same", 0o755);
    write(&root.join("holds/.env"), "kept");
    chmod("holds", 0o711);
    let rx = Receiver::open(&root, false, None, Some(Backup::new(run.clone()))).unwrap();
    rx.delete(&[("gone/x".to_string(), false), ("gone".to_string(), true)])
        .unwrap();
    rx.replace("empties", EntryKind::Dir, &[]).unwrap();
    rx.mkdir(&dir("opened", 0o755)).unwrap();
    rx.mkdir(&dir("made", 0o500)).unwrap();
    rx.dir_modes(&[dir("same", 0o755), dir("made", 0o500), dir("opened", 0o555)])
        .unwrap();
    let kept = rx.delete(&[("holds".to_string(), true)]).unwrap();
    assert_eq!(
        kept,
        ["holds"],
        "still holding a path the unit does not sync"
    );
    chmod("made", 0o755);
    let m = |rel: &str, mode| DirWas {
        rel: rel.into(),
        mode,
    };
    assert_eq!(
        dirs_noted(&run).unwrap(),
        [
            m("gone", Some(0o700)),
            m("empties", Some(0o750)),
            m("opened", Some(0o555)),
            m("made", None),
            m("holds", Some(0o711)),
        ],
        "the first line of each; `same` did not change"
    );
}

#[test]
fn a_leaf_keeps_no_notes() {
    let t = tempfile::tempdir().unwrap();
    write(&t.path().join("unit/d/x"), "x");
    let rx = Receiver::open(&t.path().join("unit"), false, None, None).unwrap();
    rx.delete(&[("d/x".to_string(), false), ("d".to_string(), true)])
        .unwrap();
    assert_eq!(
        std::fs::read_dir(t.path()).unwrap().count(),
        1,
        "just the unit"
    );
}

#[test]
fn a_directory_that_cannot_be_noted_is_not_changed() {
    let t = tempfile::tempdir().unwrap();
    let (root, run) = (t.path().join("unit"), t.path().join("backup/run-1"));
    std::fs::create_dir_all(root.join("d")).unwrap();
    std::fs::create_dir_all(run.with_extension("dirs")).unwrap();
    let rx = Receiver::open(&root, false, None, Some(Backup::new(run))).unwrap();
    let e = rx
        .delete(&[("d".to_string(), true)])
        .unwrap_err()
        .to_string();
    assert!(e.contains("could not note"), "{e}");
    assert!(root.join("d").is_dir());
}

/// The review's m6: at no point of a write is its target absent.
#[test]
fn a_rename_that_fails_leaves_the_old_file_in_place_on_home() {
    let t = tempfile::tempdir().unwrap();
    let (root, run) = (t.path().join("unit"), t.path().join("backup/run-1"));
    write(&root.join("a"), "home's");
    let rx = Receiver::open(&root, false, None, Some(Backup::new(run.clone()))).unwrap();
    let e = crate::native::manifest::Entry {
        rel: "a".into(),
        kind: crate::native::manifest::EntryKind::File,
        size: 3,
        mtime_ns: 1,
        mode: 0o644,
        link: None,
    };
    let mut inc = rx.begin(&e).unwrap();
    inc.write(b"new").unwrap();
    // The temporary goes (a dead run's clean, say): the rename must fail.
    std::fs::remove_file(root.join(".replicant-tmp-a")).unwrap();
    assert!(inc.finish().is_err());
    assert_eq!(std::fs::read(root.join("a")).unwrap(), b"home's");
    assert_eq!(std::fs::read(run.join("a")).unwrap(), b"home's", "and kept");
}

#[test]
fn a_write_keeps_the_old_file_whole_whether_or_not_it_can_link() {
    fn exdev(_: &Path, _: &Path) -> std::io::Result<()> {
        Err(std::io::Error::from_raw_os_error(libc::EXDEV))
    }
    for backup in [Backup::new, |d| Backup::with_rename(d, exdev)] {
        let t = tempfile::tempdir().unwrap();
        let (root, run) = (t.path().join("unit"), t.path().join("backup/run-1"));
        write(&root.join("a"), "home's");
        let rx = Receiver::open(&root, false, None, Some(backup(run.clone()))).unwrap();
        let e = crate::native::manifest::Entry {
            rel: "a".into(),
            kind: crate::native::manifest::EntryKind::File,
            size: 3,
            mtime_ns: 1,
            mode: 0o644,
            link: None,
        };
        rx.file(&e, b"new").unwrap();
        assert_eq!(std::fs::read(root.join("a")).unwrap(), b"new");
        assert_eq!(std::fs::read(run.join("a")).unwrap(), b"home's");
    }
}

/// Review R5-02: a push moves `x` into its run for a kind change, and a
/// process on home writes `x` again before the push's link arrives. What
/// it wrote is left alone, and the push fails on that path; the run keeps
/// what was there before the push.
#[test]
fn a_path_put_back_after_a_kind_change_moved_it_is_left_alone() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().join("unit");
    write(&root.join("x"), "H0: home's file");
    let run = t.path().join("backup/leaf/T/run-1");
    let rx = Receiver::open(&root, false, None, Some(Backup::new(run.clone()))).unwrap();
    rx.replace("x", EntryKind::Symlink, &[]).unwrap();
    assert!(!root.join("x").exists(), "moved aside for the link");
    write(&root.join("x"), "H1: written on home meanwhile");
    let err = rx.symlink(&link("x", "elsewhere")).unwrap_err().to_string();
    assert!(err.contains("could not back up x"), "{err}");
    assert!(err.contains("left alone"), "{err}");
    assert_eq!(
        fs::read_to_string(root.join("x")).unwrap(),
        "H1: written on home meanwhile"
    );
    assert_eq!(
        fs::read_to_string(run.join("x")).unwrap(),
        "H0: home's file"
    );
    let left: Vec<_> = fs::read_dir(&root)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, ["x"], "no temporary left behind");
    // A file put back is left alone the same way.
    write(&root.join("y"), "Y0");
    rx.replace("y", EntryKind::File, &[]).unwrap();
    write(&root.join("y"), "Y1 meanwhile");
    assert!(rx.file(&file("y", 3, 1, 0o644), b"new").is_err());
    assert_eq!(fs::read_to_string(root.join("y")).unwrap(), "Y1 meanwhile");
    // Without anything put back, the kind change goes through.
    write(&root.join("z"), "Z0");
    rx.replace("z", EntryKind::Symlink, &[]).unwrap();
    rx.symlink(&link("z", "elsewhere")).unwrap();
    assert_eq!(
        fs::read_link(root.join("z")).unwrap(),
        Path::new("elsewhere")
    );
    assert_eq!(fs::read_to_string(run.join("z")).unwrap(), "Z0");
}
