//! The direction table's per-file rows (rev 25): both changed with usable
//! manifests is decided per file; a leaf's per-file marker resumes per file
//! (review R0-11), even when both hashes already equal the baseline (R0-03);
//! and what cannot be decided per file again is a conflict.

use super::*;
use crate::marker::{Direction, PER_FILE_VERSION};
use crate::record::RECORD_VERSION;
use crate::units::UnitKind;

fn p(s: &str) -> UnitState {
    UnitState::Present(s.into())
}

fn base(leaf: &str, home: &str) -> Baseline {
    Baseline {
        version: RECORD_VERSION,
        rel: "work".into(),
        kind: UnitKind::Loose,
        leaf: p(leaf),
        home: p(home),
        at: 5,
    }
}

fn marker(rel: &str, direction: Direction, per_file: bool) -> Marker {
    Marker {
        version: if per_file {
            PER_FILE_VERSION
        } else {
            RECORD_VERSION
        },
        rel: rel.into(),
        direction,
        host: "birchbook".into(),
        source_state: p("then"),
        started_at: 99,
        push: None,
        backup: None,
        per_file,
    }
}

struct Case<'a> {
    leaf: UnitState,
    home: UnitState,
    base: Option<&'a Baseline>,
    lm: Option<&'a Marker>,
    hm: Option<&'a Marker>,
    per_file: bool,
}

impl Case<'_> {
    fn decide(&self) -> Decision {
        decide(Inputs {
            rel: "work",
            me: "birchbook",
            home_name: "thistledown",
            leaf: &self.leaf,
            home: &self.home,
            baseline: self.base,
            leaf_marker: self.lm,
            home_marker: self.hm,
            per_file: self.per_file,
        })
    }
}

fn case(leaf: UnitState, home: UnitState, b: &Baseline, per_file: bool) -> Case<'_> {
    Case {
        leaf,
        home,
        base: Some(b),
        lm: None,
        hm: None,
        per_file,
    }
}

fn fresh() -> Decision {
    Decision::PerFile {
        resumed: false,
        conflicts: vec![],
    }
}

fn resumed() -> Decision {
    Decision::PerFile {
        resumed: true,
        conflicts: vec![],
    }
}

#[test]
fn both_changed_with_manifests_is_per_file_and_without_is_a_conflict() {
    let b = base("l0", "h0");
    assert_eq!(case(p("l1"), p("h1"), &b, true).decide(), fresh());
    assert_eq!(
        case(p("l1"), p("h1"), &b, false).decide(),
        Decision::Conflict {
            why: "both changed since baseline".into()
        }
    );
}

/// Per file is only for both sides changed and both holding something; the
/// other rows stay whole.
#[test]
fn the_other_rows_are_unchanged_by_manifests() {
    let b = base("l0", "h0");
    let rows = [
        (
            p("l0"),
            p("h0"),
            Decision::Nothing {
                why: "unchanged".into(),
            },
        ),
        (p("l0"), p("h1"), Decision::Pull),
        (p("l1"), p("h0"), Decision::Push),
        (
            p("same"),
            p("same"),
            Decision::Nothing {
                why: "both changed identically".into(),
            },
        ),
        (
            UnitState::Empty,
            p("h1"),
            Decision::Conflict {
                why: "both changed since baseline".into(),
            },
        ),
        (
            p("l1"),
            UnitState::Empty,
            Decision::Conflict {
                why: "both changed since baseline".into(),
            },
        ),
    ];
    for (leaf, home, want) in rows {
        let c = case(leaf.clone(), home.clone(), &b, true);
        assert_eq!(c.decide(), want, "leaf {leaf:?}, home {home:?}");
    }
}

/// Review R0-03: the leaf's baseline was written, then `Settle` failed. Both
/// hashes equal the baseline, and the per-file marker still resumes it.
#[test]
fn a_leaf_per_file_marker_resumes_per_file_whatever_the_hashes() {
    let b = base("l0", "h0");
    let pull = marker("work", Direction::Pull, true);
    let push = marker("work", Direction::Push, false);
    for (leaf, home) in [(p("l0"), p("h0")), (p("l1"), p("h1")), (p("l0"), p("h1"))] {
        let mut c = case(leaf, home, &b, true);
        c.lm = Some(&pull);
        assert_eq!(c.decide(), resumed());
        c.hm = Some(&push);
        assert_eq!(c.decide(), resumed(), "home's marker of the same sync");
    }
    let d = resumed();
    assert!(d.applies() && !d.is_blocking());
    assert_eq!((d.label(), d.direction()), ("resume per file".into(), None));
}

#[test]
fn a_resume_that_cannot_be_per_file_is_a_conflict() {
    let b = base("l0", "h0");
    let pull = marker("work", Direction::Pull, true);
    let mut c = case(p("l1"), UnitState::Empty, &b, true);
    c.lm = Some(&pull);
    assert!(matches!(c.decide(), Decision::Conflict { why } if why.contains("one side is empty")),);
    let mut c = case(p("l1"), p("h1"), &b, false);
    c.lm = Some(&pull);
    assert!(matches!(
        c.decide(),
        Decision::Conflict { why } if why.ends_with("its baseline has no usable file manifests")
    ));
}

/// Review R0-11: a home push marker on its own (a whole push, or one an
/// older build left) resumes whole, as before; and a leaf marker over
/// another unit says nothing about this one.
#[test]
fn only_the_leafs_own_per_file_marker_resumes_per_file() {
    let b = base("l0", "h0");
    let push = marker("work", Direction::Push, false);
    let mut c = case(p("l1"), p("h1"), &b, true);
    c.hm = Some(&push);
    assert_eq!(
        c.decide(),
        Decision::Resume {
            direction: Direction::Push
        }
    );
    let inner = marker("work/r", Direction::Pull, true);
    let mut c = case(p("l1"), p("h1"), &b, true);
    c.lm = Some(&inner);
    assert_eq!(c.decide(), fresh());
}

/// Another host's marker on home quarantines the unit before any per-file
/// row is read.
#[test]
fn another_hosts_push_quarantines_a_per_file_unit() {
    let b = base("l0", "h0");
    let mine = marker("work", Direction::Pull, true);
    let mut theirs = marker("work", Direction::Push, false);
    theirs.host = "thinkpad".into();
    let mut c = case(p("l1"), p("h1"), &b, true);
    c.lm = Some(&mine);
    c.hm = Some(&theirs);
    assert_eq!(
        c.decide(),
        Decision::Quarantined {
            by: "thinkpad".into(),
            since: 99
        }
    );
}

#[test]
fn open_file_conflicts_block_and_answered_ones_do_not() {
    use crate::decide::{FileConflict, Take};
    let open = FileConflict {
        path: "a.txt".into(),
        take: None,
    };
    let answered = FileConflict {
        path: "b.txt".into(),
        take: Some(Take::Home),
    };
    let d = Decision::PerFile {
        resumed: false,
        conflicts: vec![open, answered.clone()],
    };
    assert!(d.is_blocking());
    assert_eq!(d.open_files(), 1);
    assert_eq!(d.label(), "per file (2 file conflicts)");
    let d = Decision::PerFile {
        resumed: false,
        conflicts: vec![answered],
    };
    assert!(!d.is_blocking());
    assert_eq!(d.label(), "per file (1 file conflict)");
}

/// The whole-unit answer is for the per-file marker whose manifests are
/// gone; while the unit can be decided per file, its answers are per file.
#[test]
fn a_per_file_marker_is_resolvable_only_as_a_whole_conflict() {
    let pull = marker("work", Direction::Pull, true);
    let push = marker("work", Direction::Push, false);
    let conflict = Decision::Conflict {
        why: "an interrupted per-file sync is marked here, and its baseline has no usable \
              file manifests"
            .into(),
    };
    let r = |table: &Decision, lm: Option<&Marker>, hm: Option<&Marker>| {
        resolvable(Resolvable {
            rel: "work",
            table,
            held: table,
            leaf: &p("l1"),
            home: &p("h1"),
            leaf_marker: lm,
            home_marker: hm,
        })
    };
    assert!(r(&conflict, Some(&pull), Some(&push)));
    assert!(!r(&resumed(), Some(&pull), Some(&push)));
    let whole = marker("work", Direction::Pull, false);
    assert!(
        !r(&conflict, Some(&whole), None),
        "a whole resume stays as it was"
    );
    assert!(!r(&conflict, None, Some(&push)));
}
