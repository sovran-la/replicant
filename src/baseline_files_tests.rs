use super::*;
use crate::baseline::{self, Baseline};
use crate::native::manifest::EntryKind;
use crate::record::RECORD_VERSION;
use crate::units::UnitKind;

fn b(at: u64) -> Baseline {
    Baseline {
        version: RECORD_VERSION,
        rel: "work".into(),
        kind: UnitKind::Loose,
        leaf: UnitState::Present("aa".into()),
        home: UnitState::Present("bb".into()),
        at,
    }
}

fn file(rel: &str, size: u64) -> Entry {
    Entry {
        rel: rel.into(),
        kind: EntryKind::File,
        size,
        mtime_ns: 1_000,
        mode: 0o644,
        link: None,
    }
}

fn link(rel: &str, mode: u32) -> Entry {
    Entry {
        rel: rel.into(),
        kind: EntryKind::Symlink,
        size: 0,
        mtime_ns: 0,
        mode,
        link: Some("../x".into()),
    }
}

fn sides() -> Sides {
    Sides {
        leaf: vec![file("a", 1), link("l", 0o755), file("only-leaf", 3)],
        home: vec![file("a", 1), link("l", 0o777), file("only-home", 4)],
        unresolved: vec![],
    }
}

fn usable(state: &Path, b: &Baseline) -> Sides {
    match load(state, b) {
        Loaded::Usable(s) => s,
        Loaded::Unusable(why) => panic!("unusable: {why}"),
    }
}

fn unusable(state: &Path, b: &Baseline) -> String {
    match load(state, b) {
        Loaded::Usable(s) => panic!("usable: {s:?}"),
        Loaded::Unusable(why) => why,
    }
}

/// Every entry back on its own side; a link whose mode differs between the
/// sides (macOS keeps one, Linux has 0777) is each side's own, not merged
/// (review R0-10).
#[test]
fn round_trip_keeps_each_sides_entries_exactly() {
    let tmp = tempfile::tempdir().unwrap();
    write(tmp.path(), &b(5), &sides()).unwrap();
    assert_eq!(usable(tmp.path(), &b(5)), sides());
    let text = std::fs::read_to_string(super::file(tmp.path(), &b(5))).unwrap();
    let s: Stored = serde_json::from_str(&text).unwrap();
    assert_eq!(s.common, vec![file("a", 1)], "only exactly equal entries");
    assert_eq!(s.leaf_own.len(), 2);
    assert_eq!(s.home_own.len(), 2);
}

#[test]
fn skipped_paths_round_trip() {
    let tmp = tempfile::tempdir().unwrap();
    let s = Sides {
        unresolved: vec!["a".into()],
        ..sides()
    };
    write(tmp.path(), &b(5), &s).unwrap();
    assert_eq!(usable(tmp.path(), &b(5)).unresolved, vec!["a".to_string()]);
}

#[test]
fn lookups_by_path() {
    let s = sides();
    assert_eq!(s.leaf_at("only-leaf"), Some(&file("only-leaf", 3)));
    assert_eq!(s.home_at("only-leaf"), None);
    assert_eq!(s.home_at("l").map(|e| e.mode), Some(0o777));
}

#[test]
fn missing_corrupt_other_version_and_other_baseline_are_unusable_not_errors() {
    let tmp = tempfile::tempdir().unwrap();
    let st = tmp.path();
    assert!(unusable(st, &b(5)).contains("no file manifests"));

    write(st, &b(5), &sides()).unwrap();
    std::fs::write(super::file(st, &b(5)), "{not json").unwrap();
    assert!(unusable(st, &b(5)).contains("unreadable"));

    write(st, &b(5), &sides()).unwrap();
    let path = super::file(st, &b(5));
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace("\"version\":1", "\"version\":9")).unwrap();
    assert!(unusable(st, &b(5)).contains("version 9"));

    // A sidecar copied under another baseline's name (or one whose record
    // was rewritten) names its own baseline, not this one.
    write(st, &b(6), &sides()).unwrap();
    std::fs::copy(super::file(st, &b(6)), super::file(st, &b(5))).unwrap();
    assert!(unusable(st, &b(5)).contains("another baseline"));
}

/// The sidecar is written ahead of its baseline: a crash between the two
/// leaves the old baseline and its own sidecar, still usable; once the
/// baseline is written the old sidecar goes.
#[test]
fn a_crash_between_sidecar_and_baseline_leaves_the_old_pair() {
    let tmp = tempfile::tempdir().unwrap();
    let st = tmp.path();
    baseline::put_with_files(st, &b(5), Some(&sides())).unwrap();
    let newer = Sides {
        leaf: vec![file("a", 2)],
        home: vec![file("a", 2)],
        unresolved: vec![],
    };
    write(st, &b(6), &newer).unwrap(); // ... and the baseline never written
    let on_disk: Baseline = baseline::store(st).get("work").unwrap().unwrap();
    assert_eq!(on_disk, b(5));
    assert_eq!(usable(st, &on_disk), sides());

    baseline::put_with_files(st, &b(6), Some(&newer)).unwrap();
    assert_eq!(usable(st, &b(6)), newer);
    assert!(unusable(st, &b(5)).contains("no file manifests"), "pruned");
    let n = std::fs::read_dir(super::dir(st, "work")).unwrap().count();
    assert_eq!(n, 1);
}

#[test]
fn a_baseline_without_files_drops_the_units_sidecars_and_removal_takes_them() {
    let tmp = tempfile::tempdir().unwrap();
    let st = tmp.path();
    baseline::put_with_files(st, &b(5), Some(&sides())).unwrap();
    baseline::put_with_files(st, &b(6), None).unwrap();
    assert!(!super::dir(st, "work").exists());
    assert_eq!(
        baseline::store(st).get::<Baseline>("work").unwrap(),
        Some(b(6))
    );

    baseline::put_with_files(st, &b(7), Some(&sides())).unwrap();
    baseline::remove(st, "work").unwrap();
    assert_eq!(baseline::store(st).get::<Baseline>("work").unwrap(), None);
    assert!(!super::dir(st, "work").exists());
    // Nothing to remove is no error.
    baseline::remove(st, "work").unwrap();
    drop_all(st, "work").unwrap();
    prune(st, &b(7)).unwrap();
}

#[test]
fn units_keep_their_sidecars_apart() {
    let tmp = tempfile::tempdir().unwrap();
    let st = tmp.path();
    let other = Baseline {
        rel: "dotfiles".into(),
        ..b(5)
    };
    baseline::put_with_files(st, &b(5), Some(&sides())).unwrap();
    baseline::put_with_files(st, &other, Some(&Sides::default())).unwrap();
    assert_eq!(usable(st, &b(5)), sides());
    assert_eq!(usable(st, &other), Sides::default());
}

/// A skipped file conflict's baseline holds `unresolved` for both sides
/// (rev 25) as a `Present` state, so `Agree` still parses on a 0.4.14 home
/// and a downgraded leaf still reads its baselines (review R0-08). The
/// golden text is what 0.4.14's types read.
#[test]
fn an_unresolved_baseline_is_the_old_wire_shape() {
    let unresolved = Baseline {
        leaf: UnitState::Present(UNRESOLVED.into()),
        home: UnitState::Present(UNRESOLVED.into()),
        ..b(5)
    };
    let req = crate::daemon::wire::HomeRequest::Agree {
        lease: 3,
        rel: "work".into(),
        baseline: Some(unresolved.clone()),
        rollback_accepted: false,
    };
    let golden = r#"{"op":"agree","lease":3,"rel":"work","baseline":{"version":1,"rel":"work","kind":"loose","leaf":{"present":"unresolved"},"home":{"present":"unresolved"},"at":5},"rollback_accepted":false}"#;
    assert_eq!(serde_json::to_string(&req).unwrap(), golden);
    let back: crate::daemon::wire::HomeRequest = serde_json::from_str(golden).unwrap();
    assert_eq!(serde_json::to_string(&back).unwrap(), golden);
    let tmp = tempfile::tempdir().unwrap();
    baseline::store(tmp.path()).put(&unresolved).unwrap();
    assert_eq!(
        baseline::store(tmp.path()).all::<Baseline>().unwrap(),
        vec![unresolved]
    );
}
