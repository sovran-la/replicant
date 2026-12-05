//! In-progress markers: the record that a transfer into this side started and
//! has not been seen to finish. PLAN.md, "Interrupted sync".
//!
//! The *target* side writes one before the transfer starts and clears it in the same
//! step that writes the baseline. A marker on a leaf is a dead pull, private
//! to that leaf, resumed by its next sync. A marker on home is a dead push and
//! **quarantines** the path: the pushing leaf resumes it; everyone else's pulls
//! of it are refused.
//!
//! `sync`'s apply writes them (`plan/apply_unit.rs` on the leaf,
//! `daemon/home_apply.rs` on home).

use crate::paths;
use crate::record::{Record, Store};
use crate::state::UnitState;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Pull,
    Push,
}

impl std::fmt::Display for Direction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Direction::Pull => "pull",
            Direction::Push => "push",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marker {
    pub version: u32,
    /// The path the interrupted transfer covered.
    pub rel: String,
    pub direction: Direction,
    /// The leaf that ran the sync.
    pub host: String,
    /// The source side's state when it started.
    pub source_state: UnitState,
    pub started_at: u64,
    /// A push's id on home (`<host>/<YYYYMMDDTHHMMSSZ>`): its backup and
    /// manifest. Absent on a pull, and on a marker from before backups.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub push: Option<String>,
    /// A resolved pull's backup run directory on this leaf (rev 22): a
    /// resume of a whole take knows by it that it keeps what it replaces,
    /// in a run of its own (rev 25), and the sweep spares it while the
    /// marker is open; nothing depends on it to find a copy (the journal
    /// names every run). Absent on any other transfer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup: Option<std::path::PathBuf>,
    /// A loose unit synced per file (rev 25), both ways: written on this
    /// leaf only, as [`PER_FILE_VERSION`], so a build that would resume it
    /// whole in one direction refuses it instead. Its resume decides the
    /// unit per file again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub per_file: bool,
}

/// The record version of a per-file marker: 0.4.14 reads only 1.
pub const PER_FILE_VERSION: u32 = 2;

impl Record for Marker {
    fn rel(&self) -> &str {
        &self.rel
    }
    fn version(&self) -> u32 {
        self.version
    }
    fn accepts(v: u32) -> bool {
        v == crate::record::RECORD_VERSION || v == PER_FILE_VERSION
    }
}

impl Marker {
    /// Whether this marker fences `unit`: one lies within the other.
    pub fn covers(&self, unit: &str) -> bool {
        paths::is_within(unit, &self.rel) || paths::is_within(&self.rel, unit)
    }
}

/// This side's markers: `state/markers/`.
pub fn store(state_dir: &Path) -> Store {
    Store::at(PathBuf::from(state_dir).join("markers"))
}

/// The marker fencing `unit`, if any. The first one found wins; two markers
/// over one unit would mean two syncs ran into it at once, which the queue
/// exists to make impossible.
pub fn covering<'m>(markers: &'m [Marker], unit: &str) -> Option<&'m Marker> {
    markers.iter().find(|m| m.covers(unit))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::RECORD_VERSION;

    fn m(rel: &str) -> Marker {
        Marker {
            version: RECORD_VERSION,
            rel: rel.into(),
            direction: Direction::Push,
            host: "birchbook".into(),
            source_state: UnitState::Present("ab".into()),
            started_at: 1,
            push: None,
            backup: None,
            per_file: false,
        }
    }

    #[test]
    fn covers_ancestors_and_descendants_not_siblings() {
        let mk = m("work/tundra");
        assert!(mk.covers("work/tundra"));
        assert!(mk.covers("work/tundra/beacon"));
        assert!(mk.covers("work"), "a loose unit containing the marked path");
        assert!(!mk.covers("work/tundra2"));
        assert!(!mk.covers("work/sequoia"));
    }

    #[test]
    fn store_round_trip_and_covering() {
        let tmp = tempfile::tempdir().unwrap();
        let s = store(tmp.path());
        s.put(&m("work/a")).unwrap();
        let all: Vec<Marker> = s.all().unwrap();
        assert_eq!(all, vec![m("work/a")]);
        assert_eq!(covering(&all, "work/a/x"), Some(&all[0]));
        assert_eq!(covering(&all, "work/b"), None);
    }

    #[test]
    fn a_per_file_marker_is_version_2_and_read_back() {
        let tmp = tempfile::tempdir().unwrap();
        let s = store(tmp.path());
        let pf = Marker {
            version: PER_FILE_VERSION,
            per_file: true,
            ..m("work")
        };
        s.put(&pf).unwrap();
        assert_eq!(s.all::<Marker>().unwrap(), vec![pf.clone()]);
        let text = std::fs::read_to_string(
            std::fs::read_dir(tmp.path().join("markers"))
                .unwrap()
                .next()
                .unwrap()
                .unwrap()
                .path(),
        )
        .unwrap();
        assert!(text.contains("\"per_file\": true"), "{text}");
        assert!(text.contains("\"version\": 2"), "{text}");
    }

    /// 0.4.14's reader (one version, 1) refuses a per-file marker rather
    /// than resume it whole; and a whole marker still carries no new field.
    #[test]
    fn a_reader_of_version_1_only_refuses_a_per_file_marker() {
        #[derive(Debug, serde::Serialize, serde::Deserialize)]
        struct Old(Marker);
        impl Record for Old {
            fn rel(&self) -> &str {
                &self.0.rel
            }
            fn version(&self) -> u32 {
                self.0.version
            }
        }
        let tmp = tempfile::tempdir().unwrap();
        let s = store(tmp.path());
        s.put(&Marker {
            version: PER_FILE_VERSION,
            per_file: true,
            ..m("work")
        })
        .unwrap();
        let err = s.all::<Old>().unwrap_err().to_string();
        assert!(err.contains("record version 2"), "{err}");
        let whole = serde_json::to_string(&m("work")).unwrap();
        assert!(!whole.contains("per_file"), "{whole}");
        let three = Marker {
            version: 3,
            ..m("work/x")
        };
        s.put(&three).unwrap();
        assert!(s.get::<Marker>("work/x").is_err(), "an unknown version");
    }

    #[test]
    fn direction_display() {
        assert_eq!(Direction::Pull.to_string(), "pull");
        assert_eq!(Direction::Push.to_string(), "push");
    }
}
