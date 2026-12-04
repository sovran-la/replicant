//! A loose unit decided per file, as a plan shows it (rev 25).

use super::DiffSummary;
use crate::native::manifest::Entry;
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
}

impl FilePlan {
    /// Whether either half moves anything.
    pub fn moves(&self) -> bool {
        !self.push.changes.is_empty() || !self.pull.changes.is_empty()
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
