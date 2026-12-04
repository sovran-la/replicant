//! A loose unit decided per file, as the plan and the report show it
//! (rev 25).

use super::*;
use crate::cli::render::unit as render_unit;
use crate::decide::{FileConflict, Take};
use crate::plan::FilePlan;

fn half(changes: &[&str]) -> DiffSummary {
    let deleted = changes.iter().filter(|c| c.starts_with("- ")).count();
    DiffSummary {
        files_changed: changes.len() - deleted,
        deleted,
        changes: changes.iter().map(|c| c.to_string()).collect(),
        notes: vec![],
    }
}

fn per_file(push: &[&str], pull: &[&str]) -> PlannedUnit {
    let mut u = unit(
        "work",
        Decision::PerFile {
            resumed: false,
            conflicts: vec![
                FileConflict {
                    path: "open.txt".into(),
                    take: None,
                },
                FileConflict {
                    path: "answered.txt".into(),
                    take: Some(Take::Leaf),
                },
            ],
        },
    );
    u.kind = UnitKind::Loose;
    u.files = Some(FilePlan {
        push: half(push),
        pull: half(pull),
        kept: vec!["home-edits.txt".into()],
        settles: true,
        ..Default::default()
    });
    u
}

fn plan_of(u: PlannedUnit) -> Plan {
    Plan {
        me: "birchbook".into(),
        home: "thistledown".into(),
        dry_run: true,
        units: vec![u],
        refused: vec![],
        orphaned: vec![],
        timings: Timings::default(),
    }
}

#[test]
fn each_half_is_named_for_the_side_it_lands_on() {
    let p = plan_of(per_file(
        &["- a", "- b", "- c", "- d", "- e"],
        &["~ slab-adb.sh"],
    ));
    let s = render_unit(&p, &p.units[0], false, PLAIN);
    assert_eq!(
        s.lines().skip(1).collect::<Vec<_>>(),
        [
            "    → thistledown: 0 changed, 5 deleted",
            "      - a",
            "      - b",
            "      - c",
            "      - d",
            "      - e",
            "    ← here: 1 changed, 0 deleted",
            "      ~ slab-adb.sh",
            "    kept, modified on one side and deleted on the other: home-edits.txt",
            "    file conflict: open.txt",
            "    file conflict: answered.txt, taking birchbook's copy",
        ],
        "{s}"
    );
    assert!(s.starts_with("  per file (2 file conflicts) work"), "{s}");
}

/// Every deletion is listed before "Apply this plan?"; only the other
/// changes are cut short without `--verbose`.
#[test]
fn every_deletion_is_listed_and_only_the_rest_is_cut() {
    let adds: Vec<String> = (0..20).map(|i| format!("+ n{i:02}")).collect();
    let dels: Vec<String> = (0..20).map(|i| format!("- d{i:02}")).collect();
    let mut all: Vec<&str> = adds.iter().map(|s| s.as_str()).collect();
    all.extend(dels.iter().map(|s| s.as_str()));
    let p = plan_of(per_file(&all, &[]));
    let s = render_unit(&p, &p.units[0], false, PLAIN);
    for d in &dels {
        assert!(s.contains(&format!("      {d}\n")), "{d}: {s}");
    }
    assert!(s.contains("      + n11\n") && !s.contains("+ n12"), "{s}");
    assert!(s.contains("… 8 more (--verbose)"), "{s}");
    let v = render_unit(&p, &p.units[0], true, PLAIN);
    assert!(
        v.contains("+ n19") && !v.contains("more (--verbose)"),
        "{v}"
    );
}

#[test]
fn open_file_conflicts_and_unresolved_files_are_red() {
    let mut u = per_file(&[], &[]);
    u.unresolved = vec!["both.txt".into(), "other.txt".into()];
    let p = plan_of(u);
    let s = render_unit(&p, &p.units[0], false, COLOR);
    assert!(s.contains("\x1b[31mfile conflict: open.txt\x1b[0m"), "{s}");
    assert!(s.contains("    file conflict: answered.txt, taking"), "{s}");
    assert!(
        s.contains("\x1b[31m2 files unresolved: both.txt, other.txt\x1b[0m"),
        "{s}"
    );
    let mut one = per_file(&[], &[]);
    one.unresolved = vec!["both.txt".into()];
    let p = plan_of(one);
    let s = render_unit(&p, &p.units[0], false, PLAIN);
    assert!(s.contains("    1 file unresolved: both.txt\n"), "{s}");
}

/// A half with nothing to move is not shown.
#[test]
fn an_empty_half_is_left_out() {
    let p = plan_of(per_file(&[], &["+ new.txt"]));
    let s = render_unit(&p, &p.units[0], false, PLAIN);
    assert!(!s.contains("→ thistledown"), "{s}");
    assert!(s.contains("← here: 1 changed, 0 deleted"), "{s}");
}

#[test]
fn the_report_splits_a_per_file_units_halves() {
    use crate::plan::apply::{AppliedUnit, Outcome, SyncReport};
    let a = AppliedUnit {
        rel: "work".into(),
        kind: UnitKind::Loose,
        action: "per file".into(),
        resumed: true,
        changes: vec!["- a".into(), "- b".into()],
        files_changed: 1,
        deleted: 2,
        push: Some("birchbook/20261203T101500Z".into()),
        backup: None,
        pulled: vec!["~ c".into()],
        elapsed_ms: 900,
    };
    let r = SyncReport {
        plan: plan_of(per_file(&[], &[])),
        outcome: Outcome::Done,
        applied: vec![a],
        elapsed_ms: 900,
    };
    let s = synced(&r, true, PLAIN);
    assert!(
        s.contains(
            "per file        work  1 files changed, 2 deleted (2 → thistledown, 1 ← here), \
             resumed, backup birchbook/20261203T101500Z, 0.9s"
        ),
        "{s}"
    );
}

/// `status` names an interrupted per-file sync as one, not as a pull.
#[test]
fn an_open_per_file_marker_says_it_resumes_per_file() {
    use crate::marker::{Direction, Marker, PER_FILE_VERSION};
    use crate::plan::OpenMarker;
    let m = OpenMarker {
        marker: Marker {
            version: PER_FILE_VERSION,
            rel: "work".into(),
            direction: Direction::Pull,
            host: "birchbook".into(),
            source_state: UnitState::Empty,
            started_at: 1,
            push: None,
            backup: None,
            per_file: true,
        },
        on: "birchbook".into(),
        age_secs: 60,
        alert: true,
    };
    let s = open_markers(&[m], "birchbook", "thistledown", PLAIN);
    assert!(
        s.contains(
            "work  per-file sync by birchbook, marked on birchbook, started 1m ago; the next \
             `replicant sync` resumes it per file (interrupted)"
        ),
        "{s}"
    );
}
