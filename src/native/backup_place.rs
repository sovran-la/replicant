//! Where in its run a [`Backup`] keeps a path, and what it kept already.
//!
//! What "already kept" means depends on whose run it is:
//!
//! - A run of its own ([`Backup::new`], home's `run-<n>`, opened empty for
//!   one transfer and written by each of its data connections): whatever
//!   the run holds, this transfer kept. A path it holds is not kept again:
//!   that copy is the one from before the transfer touched the path, which
//!   is what rollback needs; what is there now is what the transfer wrote.
//! - A run reused across syncs ([`Backup::reused`], the leaf's
//!   `backup/resolved/<when>/<unit>/` that an open marker names and each
//!   resume writes into): only what *this* backup kept (its [`Ledger`],
//!   shared by its clones; a pull's one receiver serves all its workers) is
//!   this transfer's. Anything else the run holds is an earlier sync's copy,
//!   which stays; the path now is kept beside it, as `<name>.~2`, else the
//!   next free `<name>.~<n>`, never over anything already there. A
//!   directory, or a link, in the way of a path below it is the same: the
//!   path's tree goes under the next free name of that directory instead.
//!
//! Either way, a path that is the very file the run already holds (a hard
//! link a rename never replaced, the process gone before it) is kept.
//! Every other case keeps the path or fails, saying why: a backup that was
//! promised never quietly keeps nothing.

use super::{Backup, cannot};
use crate::{Error, Result};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};

/// The most copies of one name a run keeps: `<name>.~2` to `<name>.~<MOST>`.
pub const MOST: u32 = 9_999;

/// What one backup kept, by unit path.
#[derive(Debug, Default)]
pub(super) struct Ledger {
    kept: HashSet<String>,
    /// A unit path whose name in the run was taken by an earlier sync's
    /// copy, and the run path it went under instead.
    moved: HashMap<String, String>,
}

impl Ledger {
    /// Whether this backup kept `rel` itself. What lies under a directory
    /// it kept is a path of its own: where that name is held, it is placed
    /// as any other path is (and a run of its own refuses to write through
    /// a link it kept, review p08).
    fn has(&self, rel: &str) -> bool {
        self.kept.contains(rel)
    }

    pub(super) fn kept(&mut self, rel: &str) {
        self.kept.insert(rel.to_string());
    }
}

fn join(at: &str, c: &str) -> String {
    match at.is_empty() {
        true => c.to_string(),
        false => format!("{at}/{c}"),
    }
}

/// Whether `abs` is the file `held` is: a hard link to it.
fn same_file(abs: &Path, held: &fs::Metadata) -> bool {
    held.is_file()
        && fs::symlink_metadata(abs).is_ok_and(|m| m.dev() == held.dev() && m.ino() == held.ino())
}

impl Backup {
    /// Where `abs` (unit path `rel`) is kept in the run, or `None` when it
    /// is kept already (see the module doc).
    pub(super) fn place(&self, led: &mut Ledger, abs: &Path, rel: &str) -> Result<Option<PathBuf>> {
        if led.has(rel) {
            return Ok(None);
        }
        let comps: Vec<&str> = rel.split('/').collect();
        let (mut orig, mut at) = (String::new(), String::new());
        for (i, c) in comps.iter().enumerate() {
            orig = join(&orig, c);
            let last = i + 1 == comps.len();
            // A directory moved aside earlier in this transfer: what lies
            // in it goes there too. The path itself never goes over it.
            if let Some(to) = led.moved.get(&orig).filter(|_| !last) {
                at = to.clone();
                continue;
            }
            let here = join(&at, c);
            let held = match fs::symlink_metadata(self.dir.join(&here)) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => None,
                Err(e) => return Err(cannot(rel, e)),
                Ok(m) => Some(m).filter(|m| last || !m.is_dir()),
            };
            let Some(held) = held else {
                at = here;
                continue;
            };
            if last && same_file(abs, &held) {
                return Ok(None);
            }
            match (self.reused, last) {
                (true, _) => {
                    at = self.free(&at, c, rel)?;
                    led.moved.insert(orig.clone(), at.clone());
                }
                (false, true) => return Ok(None),
                (false, false) => {
                    return Err(Error::Transfer(format!(
                        "could not back up {rel}: {c} is already kept in this run as something \
                         that is not a directory"
                    )));
                }
            }
        }
        Ok(Some(self.dir.join(at)))
    }

    /// The first of `<at>/<c>.~2` … `.~<MOST>` the run does not hold.
    fn free(&self, at: &str, c: &str, rel: &str) -> Result<String> {
        for n in 2..=self.most {
            let name = join(at, &format!("{c}.~{n}"));
            match fs::symlink_metadata(self.dir.join(&name)) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(name),
                Err(e) => return Err(cannot(rel, e)),
                Ok(_) => {}
            }
        }
        Err(Error::Transfer(format!(
            "could not back up {rel}: {} already holds {c} and {c}.~2 to {c}.~{}",
            self.dir.join(at).display(),
            self.most
        )))
    }
}
