//! The fleet, subscribe, log and revoked views, as text.

use super::*;
use crate::daemon::journal::Line;
use crate::daemon::wire::SubscribeOutcome;

#[test]
fn fleet_one_row_per_host_with_staleness() {
    let s = fleet(&fleet_state(), PLAIN);
    assert!(
        s.starts_with("home thistledown — 2 hosts, 1 pending, 0 in queue"),
        "{s}"
    );
    let bb = s.lines().find(|l| l.contains("birchbook")).unwrap();
    assert!(
        bb.contains("1h ago") && bb.contains("2 pull") && bb.contains("(as of status 1h ago)"),
        "{bb}"
    );
    let sp = s.lines().find(|l| l.contains("spruce")).unwrap();
    assert!(
        sp.contains("STALE 9d ago") && sp.contains("no report yet"),
        "{sp}"
    );
    assert!(s.contains("newbox") && s.contains("replicant approve"));
    assert!(fleet(&fleet_state(), COLOR).contains("\x1b[31mSTALE 9d ago"));
}

#[test]
fn subscribe_outcomes_explain_what_happens_next() {
    let pending = SubscribeOutcome {
        enrolled: false,
        home: "thistledown".into(),
        requested: vec!["work/tundra".into()],
        paths: vec!["work/tundra".into()],
        absorbed: vec![],
        addresses: vec![],
        replaced: vec![],
    };
    let s = subscribed(&pending);
    assert!(s.contains("On thistledown run `replicant approve`"), "{s}");
    let ok = SubscribeOutcome {
        enrolled: true,
        absorbed: vec!["work/x".into()],
        ..pending
    };
    let s = subscribed(&ok);
    assert!(
        s.contains("subscribed on thistledown") && s.contains("absorbed"),
        "{s}"
    );
}

#[test]
fn log_lines_are_aligned_and_utc() {
    let s = log(&[Line {
        ts: 0,
        event: "approve".into(),
        host: "spruce".into(),
        path: "-".into(),
        detail: "allow:(none)".into(),
    }]);
    assert!(s.starts_with("1970-01-01T00:00:00Z  approve "), "{s}");
    assert!(s.trim_end().ends_with("allow:(none)"));
}

#[test]
fn revoked_says_what_went_and_how_to_come_back() {
    use crate::daemon::wire::Revoked;
    let out = revoked(&Revoked {
        host: "birchbook".into(),
        cert: Some("sha256:ab".into()),
        uncollected: true,
    });
    assert!(
        out.starts_with("Revoked birchbook's certificate (sha256:ab).\n"),
        "{out}"
    );
    assert!(out.contains("uncollected"), "{out}");
    assert!(out.contains("`replicant approve birchbook`"), "{out}");
    let out = revoked(&Revoked {
        host: "birchbook".into(),
        cert: None,
        uncollected: false,
    });
    assert!(
        out.starts_with("birchbook had no certificate pinned.\n"),
        "{out}"
    );
    assert!(!out.contains("uncollected"), "{out}");
}
