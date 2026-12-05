//! Where in its run a [`Backup`] keeps a path, and how the run is named
//! before its first copy goes in.
//!
//! A run belongs to one transfer: home's `run-<n>`, opened empty for one
//! push and written by each of its data connections, and the leaf's
//! `backup/resolved/<when>/<unit>/`, made empty for one attempt of a take of
//! home's copy (rev 25: a resume makes a new one, never writes into an
//! earlier one). So whatever the run holds, this transfer kept, and its
//! first copy stands: it is the one from before the transfer touched the
//! path, which is what rollback needs.
//!
//! A path the run already holds by name is kept, then, only when it is the
//! very file the run holds (a hard link a rename never replaced). Any other
//! is a second keep of one path in one transfer, which a transfer never
//! asks for unless something put the path back meanwhile (on home, a file
//! a process wrote where the push moved one aside for a kind change, review
//! R5-02): that is left alone and fails, as does a path whose parent the
//! run holds as a file or a link, which is never followed. A backup that
//! was promised never quietly keeps nothing.

use super::{Backup, cannot};
use crate::daemon::journal::{Journal, Line};
use crate::{Error, Result};
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Where a leaf's run is named before its first copy is kept (rev 25): its
/// journal, one `backup` line about the unit, written once.
#[derive(Debug)]
pub(super) struct Named {
    journal: PathBuf,
    host: String,
    unit: String,
    /// Whether the line is written; held while it is.
    done: Mutex<bool>,
}

impl Named {
    pub(super) fn new(journal: PathBuf, host: &str, unit: &str) -> Self {
        Self {
            journal,
            host: host.into(),
            unit: unit.into(),
            done: Mutex::new(false),
        }
    }
}

/// The journal line that names run `dir`, as written.
pub fn named_line(dir: &Path) -> String {
    format!("what this sync replaces is kept in {}", dir.display())
}

/// Whether `abs` is the file `held` is: a hard link to it.
fn same_file(abs: &Path, held: &fs::Metadata) -> bool {
    held.is_file()
        && fs::symlink_metadata(abs).is_ok_and(|m| m.dev() == held.dev() && m.ino() == held.ino())
}

impl Backup {
    /// Where `abs` (unit path `rel`) is kept in the run, or `None` when the
    /// run holds that very file already (see the module doc).
    pub(super) fn place(&self, abs: &Path, rel: &str) -> Result<Option<PathBuf>> {
        let comps: Vec<&str> = rel.split('/').collect();
        let mut at = self.dir.clone();
        for (i, c) in comps.iter().enumerate() {
            at.push(c);
            let held = match fs::symlink_metadata(&at) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    return Ok(Some(self.dir.join(rel)));
                }
                Err(e) => return Err(cannot(rel, e)),
                Ok(m) => m,
            };
            if i + 1 < comps.len() {
                if held.is_dir() {
                    continue;
                }
                return Err(Error::Transfer(format!(
                    "could not back up {rel}: {c} is already kept in this run as something \
                     that is not a directory"
                )));
            }
            if same_file(abs, &held) {
                return Ok(None);
            }
        }
        Err(Error::Transfer(format!(
            "could not back up {rel}: this transfer kept it already, and something is there \
             again (put back while the transfer ran); it was left alone"
        )))
    }

    /// Name the run in its journal, once, before its first copy is kept: a
    /// keep never goes ahead of it, and one that cannot be written stops
    /// the keep.
    pub(super) fn name_run(&self, rel: &str) -> Result<()> {
        let Some(n) = &self.named else {
            return Ok(());
        };
        let mut done = n.done.lock().unwrap_or_else(|e| e.into_inner());
        if !*done {
            Journal::at(n.journal.clone())
                .append(&Line::new(
                    "backup",
                    &n.host,
                    &n.unit,
                    named_line(&self.dir),
                ))
                .map_err(|e| {
                    Error::Transfer(format!(
                        "could not back up {rel}: its run could not be named in the journal: {e}"
                    ))
                })?;
            *done = true;
        }
        Ok(())
    }
}
