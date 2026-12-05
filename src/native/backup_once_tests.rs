//! A run belongs to one transfer (rev 25): its first copy of a path stands,
//! a second keep of the path fails and leaves it alone, the very file it
//! holds is not kept again, a link in it is never followed, and a run
//! named in a journal is named once, before its first copy goes in.

use super::*;
use crate::daemon::journal::{Filter, Journal};
use crate::testutil::write;
use std::os::unix::fs::PermissionsExt as _;

fn read(p: &Path) -> String {
    fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = match fs::read_dir(dir) {
        Ok(d) => d
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect(),
        Err(_) => vec![],
    };
    v.sort();
    v
}

fn denied(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::Error::from_raw_os_error(libc::EACCES))
}

/// Something put back at `x` after the transfer kept it, as an editor or a
/// process on home writes it.
fn put_back(unit: &Path, text: &str) {
    let _ = fs::remove_file(unit.join("x"));
    write(&unit.join("x"), text);
}

/// Each keep of a path the run holds already: fails, saying so, and the
/// path is left alone; the run's first copy stands.
fn second_keep_fails(b: &Backup, unit: &Path, run: &Path) {
    for keep in [Backup::keep_beside, Backup::keep] {
        let err = keep(b, &unit.join("x"), "x").unwrap_err().to_string();
        assert!(err.contains("could not back up x"), "{err}");
        assert!(err.contains("kept it already"), "{err}");
        assert!(err.contains("left alone"), "{err}");
        assert_eq!(read(&unit.join("x")), "put back", "left alone");
    }
    assert_eq!(names(run), ["x"], "no second name");
    assert_eq!(read(&run.join("x")), "before");
}

#[test]
fn a_second_keep_of_a_path_in_one_transfer_fails_and_leaves_it() {
    let t = tempfile::tempdir().unwrap();
    let (unit, run) = (t.path().join("unit"), t.path().join("run"));
    write(&unit.join("x"), "before");
    let b = Backup::new(run.clone());
    b.keep(&unit.join("x"), "x").unwrap();
    put_back(&unit, "put back");
    second_keep_fails(&b, &unit, &run);
}

/// Home's run is written by each of the push's data connections, each its
/// own backup over the same run (review R5-02): a path one moved aside and
/// a process put back is never replaced unkept by another.
#[test]
fn a_path_another_connection_kept_and_was_put_back_fails_too() {
    let t = tempfile::tempdir().unwrap();
    let (unit, run) = (t.path().join("unit"), t.path().join("run"));
    write(&unit.join("x"), "before");
    Backup::new(run.clone()).keep(&unit.join("x"), "x").unwrap();
    put_back(&unit, "put back");
    second_keep_fails(&Backup::new(run.clone()), &unit, &run);
}

/// The run already holds the very file (a hard link a rename never
/// replaced): nothing to keep again, and nothing lost by removing it.
#[test]
fn the_very_file_the_run_holds_is_not_kept_again() {
    let t = tempfile::tempdir().unwrap();
    let (unit, run) = (t.path().join("unit"), t.path().join("run"));
    write(&unit.join("x"), "L1");
    let b = Backup::new(run.clone());
    b.keep_beside(&unit.join("x"), "x").unwrap();
    b.keep_beside(&unit.join("x"), "x").unwrap();
    b.keep(&unit.join("x"), "x").unwrap();
    assert!(!unit.join("x").exists());
    assert_eq!(names(&run), ["x"]);
    assert_eq!(read(&run.join("x")), "L1");
}

/// A file, or a link, the run holds where a path needs a directory: the
/// keep fails, and the link is never followed out of the run.
#[test]
fn a_file_or_link_in_the_way_of_a_parent_fails_and_is_not_followed() {
    let t = tempfile::tempdir().unwrap();
    let (unit, run, out) = (
        t.path().join("unit"),
        t.path().join("run"),
        t.path().join("out"),
    );
    fs::create_dir_all(&out).unwrap();
    write(&run.join("p"), "a file kept as p");
    fs::create_dir_all(&run).unwrap();
    std::os::unix::fs::symlink(&out, run.join("q")).unwrap();
    for p in ["p", "q"] {
        let rel = format!("{p}/x");
        write(&unit.join(&rel), "below");
        let b = Backup::new(run.clone());
        for keep in [Backup::keep_beside, Backup::keep] {
            let err = keep(&b, &unit.join(&rel), &rel).unwrap_err().to_string();
            assert!(err.contains("not a directory"), "{err}");
            assert_eq!(read(&unit.join(&rel)), "below");
        }
    }
    assert!(names(&out).is_empty(), "nothing through the link");
}

#[test]
fn a_copy_that_cannot_be_kept_fails_and_leaves_the_path() {
    let t = tempfile::tempdir().unwrap();
    let (unit, run) = (t.path().join("unit"), t.path().join("run"));
    write(&unit.join("x"), "L2");
    let err = Backup::with_rename(run.clone(), denied)
        .keep(&unit.join("x"), "x")
        .unwrap_err()
        .to_string();
    assert!(err.contains("could not back up x"), "{err}");
    assert_eq!(read(&unit.join("x")), "L2");
    // A run that cannot be written: neither a link nor a copy lands.
    fs::create_dir_all(&run).unwrap();
    fs::set_permissions(&run, fs::Permissions::from_mode(0o555)).unwrap();
    let b = Backup::new(run.clone());
    let r = b.keep_beside(&unit.join("x"), "x");
    fs::set_permissions(&run, fs::Permissions::from_mode(0o755)).unwrap();
    let err = r.unwrap_err().to_string();
    assert!(err.contains("could not back up x"), "{err}");
    assert_eq!(read(&unit.join("x")), "L2");
    assert!(names(&run).is_empty());
    // What failed was not kept: the next try keeps it.
    b.keep_beside(&unit.join("x"), "x").unwrap();
    assert_eq!(read(&run.join("x")), "L2");
}

fn lines(journal: &Path) -> Vec<crate::daemon::journal::Line> {
    Journal::at(journal.to_path_buf())
        .read(&Filter::default())
        .unwrap()
}

/// A run named in a journal is named once, by a `backup` line about the
/// unit, written before the first copy goes in; a path it does not keep
/// names nothing.
#[test]
fn a_named_run_is_named_once_before_its_first_copy() {
    let t = tempfile::tempdir().unwrap();
    let (unit, run, j) = (
        t.path().join("unit"),
        t.path().join("run"),
        t.path().join("journal.log"),
    );
    for p in ["a", "b", "c", "other"] {
        write(&unit.join(p), p);
    }
    let b = Backup::new(run.clone())
        .only(vec!["a".into(), "b".into(), "c".into()])
        .named_in(j.clone(), "leaf", "work");
    b.keep(&unit.join("other"), "other").unwrap();
    assert!(lines(&j).is_empty(), "nothing kept, nothing named");
    b.keep_beside(&unit.join("a"), "a").unwrap();
    b.clone().keep(&unit.join("b"), "b").unwrap();
    b.keep(&unit.join("c"), "c").unwrap();
    let l = lines(&j);
    assert_eq!(l.len(), 1, "{l:#?}");
    assert_eq!(
        (&*l[0].event, &*l[0].host, &*l[0].path),
        ("backup", "leaf", "work")
    );
    assert_eq!(l[0].detail, named_line(&run));
    assert!(l[0].detail.contains(&run.display().to_string()));
    assert_eq!(names(&run), ["a", "b", "c"]);
}

/// Every worker of a pull shares one backup: the run is named once, and no
/// copy goes in before the line is written.
#[test]
fn workers_name_the_run_once() {
    let t = tempfile::tempdir().unwrap();
    let (unit, run, j) = (
        t.path().join("unit"),
        t.path().join("run"),
        t.path().join("journal.log"),
    );
    for n in 0..32 {
        write(&unit.join(format!("d/{n}")), "x");
    }
    let b = Backup::new(run.clone()).named_in(j.clone(), "leaf", "work");
    std::thread::scope(|s| {
        for w in 0..8 {
            let (b, unit) = (b.clone(), &unit);
            s.spawn(move || {
                for n in (w..32).step_by(8) {
                    let rel = format!("d/{n}");
                    b.keep(&unit.join(&rel), &rel).unwrap();
                }
            });
        }
    });
    assert_eq!(lines(&j).len(), 1);
    assert_eq!(names(&run.join("d")).len(), 32);
}

/// A journal that cannot be written stops the keep before the copy: the
/// path is left, the run holds nothing unnamed; once it can, the keep goes.
#[test]
fn a_run_that_cannot_be_named_keeps_nothing() {
    let t = tempfile::tempdir().unwrap();
    let (unit, run, jd) = (
        t.path().join("unit"),
        t.path().join("run"),
        t.path().join("j"),
    );
    write(&unit.join("x"), "L1");
    fs::create_dir_all(&jd).unwrap();
    fs::set_permissions(&jd, fs::Permissions::from_mode(0o555)).unwrap();
    let b = Backup::new(run.clone()).named_in(jd.join("journal.log"), "leaf", "work");
    let r = b.keep(&unit.join("x"), "x");
    fs::set_permissions(&jd, fs::Permissions::from_mode(0o755)).unwrap();
    let err = r.unwrap_err().to_string();
    assert!(err.contains("could not back up x"), "{err}");
    assert!(err.contains("named in the journal"), "{err}");
    assert_eq!(read(&unit.join("x")), "L1");
    assert!(names(&run).is_empty());
    b.keep(&unit.join("x"), "x").unwrap();
    assert_eq!(lines(&jd.join("journal.log")).len(), 1);
    assert_eq!(read(&run.join("x")), "L1");
}

/// Review R5-03, moot under rev 25: no name is ever lengthened, so a name
/// at the filesystem's limit is kept by every attempt, each in its own run.
#[test]
fn a_name_at_the_length_limit_is_kept_by_each_attempt() {
    let t = tempfile::tempdir().unwrap();
    let unit = t.path().join("unit");
    let long = "n".repeat(255);
    for (n, text) in ["L1", "L2"].iter().enumerate() {
        let _ = fs::remove_file(unit.join(&long));
        write(&unit.join(&long), text);
        let run = t.path().join(format!("run-{n}"));
        Backup::new(run.clone())
            .keep(&unit.join(&long), &long)
            .unwrap();
        assert_eq!(read(&run.join(&long)), *text);
    }
}
