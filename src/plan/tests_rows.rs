//! The baseline rows of the table, end to end on one repo: pull, push,
//! nothing and conflict, and both sides populated with no baseline.

use super::*;

#[test]
fn both_populated_without_baseline_conflicts_and_is_not_diffed() {
    let bed = Bed::enrolled();
    testutil::repo(&bed.home_hd.join("work/r"));
    let leaf_r = testutil::repo(&bed.leaf_hd.join("work/r"));
    testutil::git(
        &leaf_r,
        &["commit", "-q", "--allow-empty", "-m", "leaf only"],
    );
    let p = dry(&bed);
    let r = unit(&p, "work/r");
    assert!(
        matches!(r.decision, Decision::Conflict { .. }),
        "{:?}",
        r.decision
    );
    assert!(r.diff.is_none());
    assert!(p.blocked());
}

#[test]
fn baseline_rows_pull_push_nothing_and_conflict() {
    let bed = Bed::enrolled();
    diverged(&bed);
    let status = go(&bed, &bed.home(), &bed.leaf_cfg(), false).unwrap();
    let (leaf_now, home_now) = (
        unit(&status, "work/r").leaf.clone(),
        unit(&status, "work/r").home.clone(),
    );
    assert!(
        unit(&status, "work/r").diff.is_none(),
        "status never runs a dry run"
    );

    // home changed, leaf same → pull. The leaf's dirty README is what the
    // baseline agreed on, so it is not the leaf's work (tests_guard1.rs).
    put_baseline(
        &bed,
        "work/r",
        leaf_now.clone(),
        UnitState::Present("old".into()),
    );
    let p = dry(&bed);
    let r = unit(&p, "work/r");
    assert_eq!(r.decision, Decision::Pull);
    assert!(r.refusals.is_empty(), "{:?}", r.refusals);

    // home same, leaf changed → push, and home is clean so guardrail 1 passes.
    put_baseline(
        &bed,
        "work/r",
        UnitState::Present("old".into()),
        home_now.clone(),
    );
    let r = dry(&bed);
    assert_eq!(unit(&r, "work/r").decision, Decision::Push);
    assert!(
        unit(&r, "work/r").refusals.is_empty(),
        "{:?}",
        unit(&r, "work/r").refusals
    );

    // both same → nothing.
    put_baseline(&bed, "work/r", leaf_now, home_now);
    assert_eq!(
        unit(&dry(&bed), "work/r").decision,
        Decision::Nothing {
            why: "unchanged".into()
        }
    );

    // both changed → conflict.
    put_baseline(
        &bed,
        "work/r",
        UnitState::Present("a".into()),
        UnitState::Present("b".into()),
    );
    assert!(matches!(
        unit(&dry(&bed), "work/r").decision,
        Decision::Conflict { .. }
    ));
}
