//! Markers ahead of the table: a leaf's own resumes its pull, its own push
//! on home resumes the push, another host's quarantines.

use super::*;

#[test]
fn markers_still_win_over_a_deletion() {
    let b = base(p("l"), p("h"));
    let m = marker("birchbook", Direction::Pull);
    let d = decide(Inputs {
        rel: "work/x",
        me: "birchbook",
        home_name: "thistledown",
        leaf: &E,
        home: &p("h"),
        baseline: Some(&b),
        leaf_marker: Some(&m),
        home_marker: None,
        per_file: false,
    });
    assert_eq!(
        d,
        Decision::Resume {
            direction: Direction::Pull
        }
    );
}

#[test]
fn leaf_marker_resumes_pull_even_when_table_would_conflict() {
    let m = marker("birchbook", Direction::Pull);
    let b = base(p("l"), p("h"));
    let d = decide(Inputs {
        rel: "work/x",
        me: "birchbook",
        home_name: "thistledown",
        leaf: &p("half"),
        home: &p("h2"),
        baseline: Some(&b),
        leaf_marker: Some(&m),
        home_marker: None,
        per_file: false,
    });
    assert_eq!(
        d,
        Decision::Resume {
            direction: Direction::Pull
        }
    );
    assert!(!d.is_blocking(), "an interrupted sync is never a conflict");
}

#[test]
fn own_home_marker_resumes_push() {
    let m = marker("birchbook", Direction::Push);
    let d = decide(Inputs {
        rel: "work/x",
        me: "birchbook",
        home_name: "thistledown",
        leaf: &p("l"),
        home: &p("half"),
        baseline: None,
        leaf_marker: None,
        home_marker: Some(&m),
        per_file: false,
    });
    assert_eq!(
        d,
        Decision::Resume {
            direction: Direction::Push
        }
    );
    assert_eq!(d.direction(), Some(Direction::Push));
}

#[test]
fn other_leafs_home_marker_quarantines_even_over_own_leaf_marker() {
    let theirs = marker("twinoaks", Direction::Push);
    let mine = marker("birchbook", Direction::Pull);
    let d = decide(Inputs {
        rel: "work/x",
        me: "birchbook",
        home_name: "thistledown",
        leaf: &p("l"),
        home: &p("half"),
        baseline: None,
        leaf_marker: Some(&mine),
        home_marker: Some(&theirs),
        per_file: false,
    });
    assert_eq!(
        d,
        Decision::Quarantined {
            by: "twinoaks".into(),
            since: 99
        }
    );
    assert!(d.is_blocking());
    assert_eq!(d.direction(), None);
}
