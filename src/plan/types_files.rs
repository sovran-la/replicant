//! A loose unit decided per file, as a plan shows it (rev 25).

use super::{DiffSummary, Plan};
use crate::native::manifest::Entry;
use crate::plan::apply::SameRef;
use serde::{Deserialize, Serialize};

/// The two halves of a unit decided per file, from its dry run.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilePlan {
    /// The push half: what changes on home.
    pub push: DiffSummary,
    /// The pull half: what changes here.
    pub pull: DiffSummary,
    /// Each file conflict's two sides, for its question.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sides: Vec<ConflictSides>,
    /// Paths the modified-against-deleted row brings back to the side that
    /// deleted them: shown, since someone deleted them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<String>,
    /// Whether applying the unit writes anything: a half moves something,
    /// its baseline would record paths that settled since, or a marker is
    /// to be cleared. One holding only skipped conflicts is settled.
    #[serde(default)]
    pub settles: bool,
    /// The would-be file conflicts found the same bytes on both sides
    /// (home's entry, this leaf's), as compared: what a sync this plan is
    /// confirmed for carries, rather than reading again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub same: Vec<(Entry, Entry)>,
}

impl FilePlan {
    /// Whether either half moves anything.
    pub fn moves(&self) -> bool {
        !self.push.changes.is_empty() || !self.pull.changes.is_empty()
    }
}

impl Plan {
    /// Every pair this plan found the same bytes, unit by unit: what the
    /// sync, or a dry run planning the person's answers, carries.
    pub fn same_bytes(&self) -> Vec<SameRef> {
        let files = self
            .units
            .iter()
            .filter_map(|u| Some((u, u.files.as_ref()?)));
        files
            .flat_map(|(u, f)| {
                f.same.iter().map(|(home, leaf)| SameRef {
                    rel: u.rel.clone(),
                    home: home.clone(),
                    leaf: leaf.clone(),
                })
            })
            .collect()
    }
}

/// A file conflict's two copies, as the question shows them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConflictSides {
    /// Relative to the unit.
    pub path: String,
    pub home: Option<Entry>,
    pub leaf: Option<Entry>,
}
