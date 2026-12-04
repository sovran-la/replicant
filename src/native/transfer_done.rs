//! What a transfer did and what its walks left out.

use super::Diffed;
use crate::changes::{ChangeKind, Itemized};
use crate::native::manifest::Manifest;
use std::collections::HashSet;

/// The unit's notes: what the walks left out as sockets, FIFOs and devices.
pub(crate) fn skipped_notes(source: &Manifest, target: &Manifest) -> Vec<String> {
    let mut all: Vec<&str> = source
        .skipped
        .iter()
        .chain(&target.skipped)
        .map(String::as_str)
        .collect();
    all.sort_unstable();
    all.dedup();
    if all.is_empty() {
        return vec![];
    }
    let some: Vec<&str> = all.iter().take(5).copied().collect();
    let more = match all.len() > some.len() {
        true => ", …",
        false => "",
    };
    vec![format!(
        "{} sockets, FIFOs or devices skipped, not synced: {}{more}",
        all.len(),
        some.join(", ")
    )]
}

/// Which parts of a transfer were carried out.
#[derive(Debug, Default)]
pub(in crate::native) struct Done {
    /// Kind changes and directories.
    pub first: bool,
    /// Files and links renamed into place.
    pub sent: HashSet<String>,
    /// Deletions.
    pub deleted: bool,
}

impl Done {
    /// The dry run's lines for what was done.
    pub(super) fn itemized(&self, d: &Diffed) -> Itemized {
        let replaced: HashSet<&str> = d.changes.replace.iter().map(|(p, _)| p.as_str()).collect();
        let changes = d
            .itemized
            .changes
            .iter()
            .filter(|c| match c.kind {
                ChangeKind::Delete if replaced.contains(c.path.as_str()) => self.first,
                ChangeKind::Delete => self.deleted,
                _ if c.is_dir => self.first,
                _ => self.sent.contains(&c.path),
            })
            .cloned()
            .collect();
        Itemized {
            changes,
            notes: d.itemized.notes.clone(),
        }
    }
}
