//! The sync the person confirmed holds what its plan found the same bytes,
//! and reads nothing (review R3-02): a read failing then cannot turn a file
//! the person was never asked about into a conflict that blocks the sync.

use super::*;
use crate::plan::apply::SameRef;
use crate::plan::{DataLink, HomeLink};
use crate::testutil::InProcess;
use std::sync::atomic::{AtomicUsize, Ordering};

/// [`InProcess`], with no data connection to be had: each is counted, and
/// fails.
struct NoData<'a> {
    inner: InProcess<'a>,
    opened: AtomicUsize,
}

impl HomeLink for NoData<'_> {
    fn call(&self, r: HomeRequest) -> crate::Result<crate::daemon::wire::HomeReply> {
        self.inner.call(r)
    }

    fn open_data(&self, rel: &str) -> crate::Result<DataLink<'_>> {
        self.opened.fetch_add(1, Ordering::SeqCst);
        Err(crate::Error::Remote(format!("injected: no data for {rel}")))
    }
}

fn no_data<'a>(bed: &Bed, home: &'a Home) -> NoData<'a> {
    NoData {
        inner: inner(bed, home),
        opened: AtomicUsize::new(0),
    }
}

/// `same.txt` the same bytes on both sides, which the terminal's dry run
/// found: (bed, home, that plan).
fn compared() -> (Bed, Home, Plan) {
    let (bed, home) = synced(&[("keep.txt", "kept\n")]);
    on_both(&bed, "same.txt", "the same\n", "the same\n");
    let p = plan_of(&bed, &home, true);
    assert_eq!(work(&p).decision, per_file(&[]), "{:#?}", work(&p));
    let same = p.same_bytes();
    assert_eq!(same.len(), 1, "{same:#?}");
    assert_eq!(
        (same[0].rel.as_str(), same[0].home.rel.as_str()),
        ("work", "same.txt")
    );
    (bed, home, p)
}

fn confirmed(p: &Plan, same: Vec<SameRef>) -> SyncOpts {
    SyncOpts {
        expect: Some(p.digest()),
        same: Some(same),
        ..SyncOpts::default()
    }
}

fn blocked_on_same_txt(r: &SyncReport) {
    match &r.outcome {
        Outcome::Blocked { why } => {
            assert!(why.iter().any(|w| w.contains("same.txt")), "{why:?}")
        }
        o => panic!("{o:#?}"),
    }
}

#[test]
fn the_confirmed_sync_holds_the_same_bytes_without_reading() {
    let (bed, home, p) = compared();
    let before = trees(&bed);
    // Carried for another unit, it holds nothing here: the sync compares
    // nothing either, so the file is a conflict, and nothing is written.
    let link = no_data(&bed, &home);
    let mut elsewhere = p.same_bytes();
    elsewhere[0].rel = "other".into();
    blocked_on_same_txt(&sync_over(&bed, &link, &confirmed(&p, elsewhere)));
    assert_eq!(link.opened.load(Ordering::SeqCst), 0);
    // Nothing carried (`--yes`): the sync compares, cannot, and so asks.
    let yes = SyncOpts {
        same: None,
        ..confirmed(&p, vec![])
    };
    blocked_on_same_txt(&sync_over(&bed, &link, &yes));
    assert!(link.opened.load(Ordering::SeqCst) > 0);
    assert_eq!(trees(&bed), before);
    // Carried: held, nothing read, the sync done and the file settled.
    let link = no_data(&bed, &home);
    let r = sync_over(&bed, &link, &confirmed(&p, p.same_bytes()));
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    assert_eq!(link.opened.load(Ordering::SeqCst), 0);
    assert_eq!(trees(&bed), before);
    settled(&bed, &home);
}

/// A side touched after the plan compared it (the same bytes, a new mtime)
/// is no longer the pair compared: not held, not read, nothing written.
#[test]
fn a_carried_pair_either_side_changed_since_is_not_held() {
    for home_side in [true, false] {
        let (bed, home, p) = compared();
        let f = match home_side {
            true => home_file(&bed, "same.txt"),
            false => leaf_file(&bed, "same.txt"),
        };
        set_mtime(&f, crate::now_secs() - 60, 3);
        let before = trees(&bed);
        let link = no_data(&bed, &home);
        let r = sync_over(&bed, &link, &confirmed(&p, p.same_bytes()));
        blocked_on_same_txt(&r);
        assert_eq!(
            link.opened.load(Ordering::SeqCst),
            0,
            "home side {home_side}"
        );
        assert_eq!(trees(&bed), before, "home side {home_side}");
    }
}
