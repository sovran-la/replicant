//! Index files that differ only as git's per-machine cache (rev 26).

use super::*;
use crate::marker::Direction;
use crate::native::manifest::{Entry, EntryKind};
use crate::native::tests_fixture::Fx;
use crate::units::UnitKind;
use std::path::PathBuf;

#[test]
fn the_index_files_are_the_main_one_and_each_linked_worktrees() {
    for yes in [
        ".git/index",
        ".git/worktrees/wt/index",
        ".git/worktrees/a-b.c/index",
    ] {
        assert!(is_index(yes), "{yes}");
    }
    for no in [
        "index",
        ".git/index.lock",
        ".git/sharedindex.0123abcd",
        ".git/worktrees/index",
        ".git/worktrees//index",
        ".git/worktrees/a/b/index",
        ".git/worktrees/wt/index.lock",
        "sub/.git/index",
        ".git/indexes",
    ] {
        assert!(!is_index(no), "{no}");
    }
}

fn file(rel: &str) -> Entry {
    Entry {
        rel: rel.into(),
        kind: EntryKind::File,
        size: 10,
        mtime_ns: 1,
        mode: 0o644,
        link: None,
    }
}

fn dir(rel: &str) -> Entry {
    Entry {
        kind: EntryKind::Dir,
        size: 0,
        mtime_ns: 0,
        mode: 0o755,
        ..file(rel)
    }
}

fn manifest(rels: &[&str]) -> Manifest {
    let mut entries: Vec<Entry> = rels.iter().map(|r| file(r)).collect();
    entries.sort();
    Manifest {
        entries,
        ..Manifest::default()
    }
}

/// A repo pull settled against `home`, at a leaf path that is no repo: the
/// shape checks come before any hash, so these never reach git.
fn shaped(direction: Direction) -> Transfer {
    let fx = Fx::new();
    Transfer {
        kind: UnitKind::Repo,
        leaf_path: PathBuf::from("/nonexistent/replicant-index-test"),
        settle: Some(Settle {
            home: UnitState::Present("h".into()),
            excludes: crate::exclude::Excludes::for_root(&[]).unwrap(),
        }),
        ..fx.transfer(direction)
    }
}

#[test]
fn only_a_list_of_nothing_but_index_updates_is_a_candidate() {
    let target = manifest(&[".git/index", ".git/worktrees/wt/index", "README"]);
    let only = |c: &ChangeList| only_index(c, &target);
    let sends = |rels: &[&str]| ChangeList {
        send: rels.iter().map(|r| file(r)).collect(),
        ..ChangeList::default()
    };
    assert!(only(&sends(&[".git/index"])));
    assert!(only(&sends(&[".git/index", ".git/worktrees/wt/index"])));
    assert!(
        !only(&ChangeList::default()),
        "nothing to send is not churn"
    );
    assert!(
        !only(&sends(&[".git/index", "README"])),
        "a real change rides along"
    );
    assert!(
        !only(&sends(&[".git/worktrees/new/index"])),
        "an index the target lacks is created, not churn"
    );
    let with = |f: &dyn Fn(&mut ChangeList)| {
        let mut c = sends(&[".git/index"]);
        f(&mut c);
        only(&c)
    };
    assert!(
        !with(&|c| c.delete.push(("README".into(), false))),
        "a deleted file"
    );
    assert!(
        with(&|c| c.delete.push(("empty".into(), true))),
        "a kept directory"
    );
    assert!(!with(&|c| c.mkdir.push(dir("new"))), "a new directory");
    assert!(
        !with(&|c| c.replace.push(("README".into(), EntryKind::Symlink))),
        "a kind change"
    );
}

#[test]
fn a_push_or_a_transfer_without_home_state_keeps_every_byte() {
    let target = manifest(&[".git/index"]);
    let c = ChangeList {
        send: vec![file(".git/index")],
        ..ChangeList::default()
    };
    let push = shaped(Direction::Push);
    assert_eq!(push.settle_index(c.clone(), &target), c, "a push");
    let unsettled = Transfer {
        settle: None,
        ..shaped(Direction::Pull)
    };
    assert_eq!(
        unsettled.settle_index(c.clone(), &target),
        c,
        "no home state"
    );
    assert_eq!(
        shaped(Direction::Pull).settle_index(c.clone(), &target),
        c,
        "no repo on the leaf to hash"
    );
}
