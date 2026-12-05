//! Who and where a leaf is, for one plan or sync.

use super::Plane;
use crate::config::LeafConfig;
use std::path::{Path, PathBuf};

/// Who and where this leaf is.
#[derive(Debug, Clone, Copy)]
pub struct LeafCtx<'a> {
    pub me: &'a str,
    pub home_dir: &'a Path,
    pub cfg: &'a LeafConfig,
    pub state_dir: &'a Path,
    /// Which data plane moves the bytes.
    pub plane: Plane,
    /// `--accept-rollback`: units (by unit path or this leaf's path) whose
    /// rolled-back push this host takes home's copy for (review A2).
    pub accept_rollback: &'a [String],
    /// The person's answers to conflicts: each unit takes one side's copy
    /// ([`crate::decide::Resolution`]).
    pub resolve: &'a [crate::decide::Resolution],
    /// The file conflicts the person skipped (rev 25): left as they are,
    /// and never compared by content, so the plan a sync makes again is
    /// the one the person answered.
    pub skip_files: &'a [crate::plan::apply::FileRef],
    /// What the plan the person confirmed found the same bytes (rev 25):
    /// `Some`, and this plan holds those pairs while both entries are as
    /// compared, and compares nothing; `None`, and it compares.
    pub same: Option<&'a [crate::plan::apply::SameRef]>,
}

impl LeafCtx<'_> {
    /// Where this leaf keeps what a resolved pull replaces: beside its
    /// state directory, as [`crate::config::Dirs::backup`] is beside
    /// [`crate::config::Dirs::state`].
    pub fn backup_dir(&self) -> PathBuf {
        self.state_dir.with_file_name("backup")
    }

    /// This leaf's journal, beside its state directory as
    /// [`crate::config::Dirs::journal`] is: where a resolved pull's backup
    /// run is named before its first copy is kept (rev 25).
    pub fn journal(&self) -> PathBuf {
        self.state_dir.with_file_name("journal.log")
    }
}
