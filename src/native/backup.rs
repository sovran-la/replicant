//! Home is also the backup (PLAN.md): before a push replaces or deletes a
//! path on home, the receiver *renames* what is there into the push run's
//! backup directory, `backup/<host>/<push>/run-<n>/<rel>`. A rename on the
//! same filesystem copies nothing and cannot half-happen. When the backup
//! directory is on another filesystem (`EXDEV`), the path is copied there
//! with its mode, mtime and link target, under a temporary name and renamed
//! once whole, so what is in the backup is always all of it; and then removed.
//!
//! A path about to be replaced by a rename stays where it is until then: the
//! backup gets a hard link to it ([`Backup::keep_beside`]), so the target is
//! there throughout, after a crash or a failed rename too. A kind change is
//! the exception by its nature: the old kind goes before the new one arrives.
//!
//! A path this transfer already kept is not kept again: the run's copy is
//! the one from before the transfer touched it, which is what rollback
//! needs. A run reused across syncs (the leaf's resolved run) keeps every
//! earlier copy too, the newer one beside it as `<name>.~2`, `.~3`, …; and
//! a backup that cannot keep a path it was asked to keep fails, so the
//! write that would replace it never happens (`backup_place.rs`).
//!
//! Directories are not kept, since nothing in one is lost by removing it once
//! it is empty; but what they were is what a rollback must put back. Each one
//! a run removes, creates or changes the mode of is noted first, one line in
//! `run-<n>.dirs` beside the run's directory ([`Backup::note_dir`]): a record
//! that, like the directory, survives a leaf dying before it reports.

use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io::{self, BufRead as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

#[path = "backup_copy.rs"]
mod copy;
use copy::copy_whole;
pub use copy::{copy_tree, is_unfinished, remove_tree};
#[path = "backup_place.rs"]
mod place;
use place::Ledger;
pub use place::MOST;

/// How a path is moved into the backup: `std::fs::rename`, or a stand-in
/// that fails the way another filesystem would.
pub type Rename = fn(&Path, &Path) -> io::Result<()>;

fn rename(from: &Path, to: &Path) -> io::Result<()> {
    fs::rename(from, to)
}

fn hard_link(from: &Path, to: &Path) -> io::Result<()> {
    fs::hard_link(from, to)
}

/// What a directory was before a run first touched it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirWas {
    #[serde(rename = "p")]
    pub rel: String,
    /// Its permission bits; `None`: it did not exist, the run made it.
    #[serde(rename = "m")]
    pub mode: Option<u32>,
}

/// What the run at `run_dir` noted, each directory's first line only: that is
/// what it was before the run. A line a dying process tore is not one.
pub fn dirs_noted(run_dir: &Path) -> Result<Vec<DirWas>> {
    let file = match fs::File::open(run_dir.with_extension("dirs")) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e.into()),
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for line in io::BufReader::new(file).lines() {
        if let Ok(d) = serde_json::from_str::<DirWas>(&line?)
            && seen.insert(d.rel.clone())
        {
            out.push(d);
        }
    }
    Ok(out)
}

fn cannot(rel: &str, e: io::Error) -> Error {
    Error::Transfer(format!("could not back up {rel} before replacing it: {e}"))
}

#[derive(Debug, Clone)]
pub struct Backup {
    dir: PathBuf,
    rename: Rename,
    link: Rename,
    /// Only these unit paths, and what lies under them, are kept; empty:
    /// every one. See [`Backup::only`].
    only: Vec<String>,
    /// The run may hold earlier syncs' copies. See [`Backup::reused`].
    reused: bool,
    /// What this backup and its clones kept, held while one is kept.
    ledger: Arc<Mutex<Ledger>>,
    most: u32,
}

impl Backup {
    /// A backup into a run of its own: everything the run holds, this
    /// transfer kept (home's `run-<n>`).
    pub fn new(dir: PathBuf) -> Self {
        Self::with_rename(dir, rename).linking(hard_link)
    }

    /// With `rename` standing in for both the rename and the hard link.
    pub fn with_rename(dir: PathBuf, rename: Rename) -> Self {
        Self {
            dir,
            rename,
            link: rename,
            only: vec![],
            reused: false,
            ledger: Arc::default(),
            most: MOST,
        }
    }

    fn linking(mut self, link: Rename) -> Self {
        self.link = link;
        self
    }

    /// Keep only `paths` and what lies under them (empty: everything): a
    /// pull of a unit decided per file keeps the files the person took
    /// home's copy of (rev 25), and replaces or deletes the rest as a plain
    /// pull does, held to its target.
    pub fn only(mut self, paths: Vec<String>) -> Self {
        self.only = paths;
        self
    }

    /// The run is one earlier syncs may have kept copies in (the leaf's
    /// resolved run an open marker names, which each resume writes into):
    /// those copies stay, and a path whose name one holds is kept beside it
    /// as `<name>.~2`, `.~3`, … (review E2B-01; `backup_place.rs`).
    pub fn reused(mut self) -> Self {
        self.reused = true;
        self
    }

    /// At most `most` copies of one name (tests).
    #[cfg(test)]
    pub fn most(mut self, most: u32) -> Self {
        self.most = most;
        self
    }

    fn keeps(&self, rel: &str) -> bool {
        self.only.is_empty() || self.only.iter().any(|p| crate::paths::is_within(rel, p))
    }

    fn ledger(&self) -> MutexGuard<'_, Ledger> {
        self.ledger.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Keep `abs` (the unit-relative `rel`, a file or link) in the backup and
    /// leave it where it is, for a rename to replace.
    pub fn keep_beside(&self, abs: &Path, rel: &str) -> Result<()> {
        if !self.keeps(rel) {
            return Ok(());
        }
        let mut led = self.ledger();
        let Some(dest) = self.place(&mut led, abs, rel)? else {
            return Ok(());
        };
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| cannot(rel, e))?;
        }
        // A link's own name, not a second name for what it points at: rebuilt.
        let meta = fs::symlink_metadata(abs).map_err(|e| cannot(rel, e))?;
        if !(meta.is_file() && (self.link)(abs, &dest).is_ok()) {
            copy_whole(abs, &dest).map_err(|e| cannot(rel, e))?;
        }
        led.kept(rel);
        Ok(())
    }

    /// Note what directory `rel` was, before it is removed, made or changed.
    /// A failure here stops the change: rollback could not undo it.
    pub fn note_dir(&self, rel: &str, mode: Option<u32>) -> Result<()> {
        if !self.keeps(rel) {
            return Ok(());
        }
        let mut line = serde_json::to_vec(&DirWas {
            rel: rel.to_string(),
            mode,
        })
        .map_err(|e| Error::Transfer(format!("encode: {e}")))?;
        line.push(b'\n');
        let note = || -> io::Result<()> {
            if let Some(parent) = self.dir.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::OpenOptions::new()
                .append(true)
                .create(true)
                .open(self.dir.with_extension("dirs"))?
                .write_all(&line)
        };
        note().map_err(|e| Error::Transfer(format!("could not note what {rel} was: {e}")))
    }

    /// Move `abs` (the unit-relative `rel`, a file, link or directory) out of
    /// the way into the backup; one this backup does not keep is removed.
    pub fn keep(&self, abs: &Path, rel: &str) -> Result<()> {
        if !self.keeps(rel) {
            return remove_tree(abs);
        }
        let mut led = self.ledger();
        let Some(dest) = self.place(&mut led, abs, rel)? else {
            return remove_tree(abs);
        };
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| cannot(rel, e))?;
        }
        match (self.rename)(abs, &dest) {
            Ok(()) => {}
            Err(e) if e.raw_os_error() == Some(libc::EXDEV) => {
                copy_whole(abs, &dest).map_err(|e| {
                    Error::Transfer(format!(
                        "could not back up {rel} across filesystems before replacing it: {e}"
                    ))
                })?;
                remove_tree(abs)?;
            }
            Err(e) => return Err(cannot(rel, e)),
        }
        led.kept(rel);
        Ok(())
    }
}

#[cfg(test)]
#[path = "backup_reused_tests.rs"]
mod reused_tests;
#[cfg(test)]
#[path = "backup_tests.rs"]
mod tests;
