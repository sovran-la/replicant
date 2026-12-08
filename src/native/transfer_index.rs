//! A repo's index files are git's staging area and also its per-machine
//! cache of the working tree: each entry carries the file's ctime, mtime,
//! device, inode and owner as this machine sees them, and any `git status`
//! that is not replicant's own (an editor's file watcher, a shell prompt,
//! a person) rewrites them whenever that cache is stale, which a pull
//! makes it for every file (rev 26). Byte for byte, an index that moved
//! between two machines almost never matches again.
//!
//! What the index *means* is already in the state hash: every porcelain v2
//! entry names the index's blob id for a path that differs from HEAD, and
//! every path it does not list has an index entry equal to HEAD, which the
//! hashed refs cover. So a pull whose only difference is index files, onto
//! a leaf whose own state hash equals home's, differs only in cache. It
//! sends nothing: the leaf's index is the right one for its own stat data.
//! Anything else, a staged change among it, leaves the hashes unequal and
//! the index is a change like any other.
//!
//! Only a pull settles this way. Its target is the leaf, which has git and
//! a working tree to take the hash from; home may have neither, and a push
//! is held to every byte.

use super::Transfer;
use crate::exclude::Excludes;
use crate::native::ChangeList;
use crate::native::manifest::Manifest;
use crate::repos::{self, GitMarker};
use crate::state::UnitState;

/// What lets a repo's pull settle index files that differ only in cache.
#[derive(Debug, Clone)]
pub struct Settle {
    /// Home's state of the repo, as the plan read it.
    pub home: UnitState,
    /// The repo's excludes as discovery hashes it with, so the leaf's hash
    /// here is taken the way its plan's was.
    pub excludes: Excludes,
}

/// Whether `rel`, relative to the repo, is one of git's index files: the
/// main working tree's, or a linked worktree's.
pub fn is_index(rel: &str) -> bool {
    if rel == ".git/index" {
        return true;
    }
    rel.strip_prefix(".git/worktrees/")
        .and_then(|r| r.strip_suffix("/index"))
        .is_some_and(|name| !name.is_empty() && !name.contains('/'))
}

/// Whether `c` sends nothing but index files `target` already has, and
/// changes nothing else but directories left holding what it keeps.
fn only_index(c: &ChangeList, target: &Manifest) -> bool {
    !c.send.is_empty()
        && c.replace.is_empty()
        && c.mkdir.is_empty()
        && c.delete.iter().all(|(_, dir)| *dir)
        && c.send
            .iter()
            .all(|e| is_index(&e.rel) && target.get(&e.rel).is_some())
}

impl Transfer {
    /// `c`, without its index files when they are all it sends and the
    /// leaf's state hash equals home's: the leaf keeps its own. Otherwise
    /// `c` as it is, also when the hash cannot be taken.
    pub(super) fn settle_index(&self, mut c: ChangeList, target: &Manifest) -> ChangeList {
        let Some(s) = &self.settle else { return c };
        if self.direction != crate::marker::Direction::Pull
            || !only_index(&c, target)
            || !self.leaf_matches(s)
        {
            return c;
        }
        // `open` stays: replacing a file creates no name in its directory,
        // so nothing in it is there for the index.
        c.send.clear();
        c
    }

    /// The leaf's repo hashes as home's does. Not a repo here, an empty
    /// side, or a hash that fails: no.
    fn leaf_matches(&self, s: &Settle) -> bool {
        if s.home.is_empty() || repos::git_marker(&self.leaf_path) != GitMarker::Repo {
            return false;
        }
        crate::units::repo_facts(&self.leaf_path, &s.excludes)
            .is_ok_and(|(facts, _, _)| facts.state == s.home)
    }
}

#[cfg(test)]
#[path = "transfer_index_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "transfer_index_repo_tests.rs"]
mod repo_tests;
