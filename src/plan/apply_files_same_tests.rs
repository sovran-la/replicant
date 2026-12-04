//! Would-be file conflicts settled by their bytes, end to end (rev 25,
//! owner decision 2026-12-03): the same bytes added or modified on both
//! sides with other mtimes are no question, move nothing, and leave a
//! baseline under which neither side reads as changed.

use super::resume::inner;
use super::*;
use crate::daemon::wire::HomeRequest;
use crate::native::manifest::Entry;
use crate::native::manifest::tests::set_mtime;
use crate::native::tests_fixture::{Fault, Faulty};
use std::sync::Mutex;

#[path = "apply_files_same_carried_tests.rs"]
mod carried;
#[path = "apply_files_same_fallback_tests.rs"]
mod fallback;

/// `rel` written on both sides, `home` and `leaf`, an hour apart.
pub(crate) fn on_both(bed: &Bed, rel: &str, home: &str, leaf: &str) {
    testutil::write(&home_file(bed, rel), home);
    testutil::write(&leaf_file(bed, rel), leaf);
    let now = crate::now_secs();
    set_mtime(&home_file(bed, rel), now - 7200, 1);
    set_mtime(&leaf_file(bed, rel), now - 3600, 2);
}

/// Both trees of `work`, bytes, modes and mtimes.
pub(crate) fn trees(bed: &Bed) -> impl PartialEq + std::fmt::Debug {
    (
        testutil::fingerprint(&bed.home_hd.join("work")),
        testutil::fingerprint(&bed.leaf_hd.join("work")),
    )
}

/// A dry run over `link`.
pub(crate) fn plan_over(bed: &Bed, link: &dyn crate::plan::HomeLink) -> Plan {
    let cfg = bed.leaf_cfg();
    let dirs = bed.leaf_dirs.state();
    crate::plan::plan(link, ctx(bed, &cfg, &dirs), true, false).unwrap()
}

/// `work`'s baseline sidecar: (home's entry, this leaf's) of `rel`.
fn recorded(bed: &Bed, rel: &str) -> (Option<Entry>, Option<Entry>) {
    let state = bed.leaf_dirs.state();
    let b: Baseline = crate::baseline::store(&state).get("work").unwrap().unwrap();
    match crate::baseline_files::load(&state, &b) {
        crate::baseline_files::Loaded::Usable(s) => {
            (s.home_at(rel).cloned(), s.leaf_at(rel).cloned())
        }
        crate::baseline_files::Loaded::Unusable(why) => panic!("{why}"),
    }
}

/// The whole cycle for `rel`, already the same bytes on both sides with
/// other mtimes: no question and nothing moved, with `--yes`; each side's
/// own entry recorded; the next plan unchanged; then a one-side change goes
/// over as any does.
fn settles_by_its_bytes(bed: &Bed, home: &Home, rel: &str) {
    let before = trees(bed);
    let p = plan_of(bed, home, true);
    assert_eq!(work(&p).decision, per_file(&[]), "{:#?}", work(&p));
    let f = work(&p).files.clone().unwrap();
    assert!(
        f.push.changes.is_empty() && f.pull.changes.is_empty(),
        "{f:#?}"
    );
    assert!(!p.blocked());
    let r = yes(bed, home);
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    assert_eq!(trees(bed), before, "nothing moved, not even an mtime");
    let (h, l) = recorded(bed, rel);
    let (h, l) = (h.unwrap(), l.unwrap());
    assert_ne!(h.mtime_ns, l.mtime_ns, "each side's own entry");
    assert_eq!(
        h,
        crate::native::tests_fixture::manifest(&bed.home_hd.join("work"))
            .get(rel)
            .cloned()
            .unwrap()
    );
    settled(bed, home);
    // Only home changes next: the hashes alone decide it, a whole pull.
    testutil::write(&home_file(bed, rel), "home's next edit\n");
    let p = plan_of(bed, home, true);
    assert_eq!(work(&p).decision, Decision::Pull);
    let changes = &work(&p).diff.as_ref().expect("a pull's dry run").changes;
    assert_eq!(*changes, lines(&[&format!("~ {rel}")]));
    assert_eq!(yes(bed, home).outcome, Outcome::Done);
    assert_eq!(read(&leaf_file(bed, rel)), "home's next edit\n");
    settled(bed, home);
}

#[test]
fn the_same_bytes_added_on_both_are_no_question() {
    let (bed, home) = synced(&[("keep.txt", "kept\n")]);
    on_both(&bed, "new.txt", "the same\n", "the same\n");
    settles_by_its_bytes(&bed, &home, "new.txt");
}

#[test]
fn the_same_bytes_modified_on_both_are_no_question() {
    let (bed, home) = synced(&[("keep.txt", "kept\n"), ("both.txt", "v1\n")]);
    on_both(&bed, "both.txt", "v2, made twice\n", "v2, made twice\n");
    settles_by_its_bytes(&bed, &home, "both.txt");
}

/// Large enough to stream in chunks rather than a batch.
#[test]
fn a_large_file_the_same_on_both_is_no_question() {
    let (bed, home) = synced(&[("keep.txt", "kept\n")]);
    let big = "0123456789abcdef".repeat(200_000);
    on_both(&bed, "big.bin", &big, &big);
    settles_by_its_bytes(&bed, &home, "big.bin");
}

#[test]
fn the_same_size_and_other_bytes_is_still_a_file_conflict() {
    let (bed, home) = synced(&[("both.txt", "v1\n")]);
    on_both(&bed, "both.txt", "v2 home\n", "v2 leaf\n");
    on_both(&bed, "new.txt", "aaaa\n", "bbbb\n");
    let p = plan_of(&bed, &home, true);
    assert_eq!(work(&p).decision, per_file(&["both.txt", "new.txt"]));
    let before = trees(&bed);
    assert!(matches!(yes(&bed, &home).outcome, Outcome::Blocked { .. }));
    assert_eq!(trees(&bed), before);
}

/// Faulty, counting `work`'s data connections and every request's name.
fn counting<'a>(bed: &Bed, home: &'a Home, names: &'a Mutex<Vec<String>>) -> Faulty<'a> {
    Faulty::new(inner(bed, home), Fault::None)
        .at("work")
        .on_call(Box::new(move |r, _| {
            let name = format!("{r:?}");
            let name = name.split([' ', '{', '(']).next().unwrap_or_default();
            names.lock().unwrap().push(name.to_string());
            Ok(())
        }))
}

/// Other modes are a conflict without a byte read: no data connection
/// opens for the dry run. The same bytes, one mode, opens exactly one.
#[test]
fn files_of_other_modes_are_a_conflict_and_never_read() {
    use std::os::unix::fs::PermissionsExt;
    let (bed, home) = synced(&[("keep.txt", "kept\n")]);
    on_both(&bed, "x.sh", "the same\n", "the same\n");
    std::fs::set_permissions(
        leaf_file(&bed, "x.sh"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    let names = Mutex::default();
    let link = counting(&bed, &home, &names);
    assert_eq!(work(&plan_over(&bed, &link)).decision, per_file(&["x.sh"]));
    assert_eq!(link.opened.load(std::sync::atomic::Ordering::SeqCst), 0);
    std::fs::set_permissions(
        leaf_file(&bed, "x.sh"),
        std::fs::Permissions::from_mode(0o644),
    )
    .unwrap();
    set_mtime(&leaf_file(&bed, "x.sh"), crate::now_secs() - 60, 3);
    let link = counting(&bed, &home, &names);
    assert_eq!(work(&plan_over(&bed, &link)).decision, per_file(&[]));
    assert_eq!(link.opened.load(std::sync::atomic::Ordering::SeqCst), 1);
}

/// What a 0.4.14 home answers is all it takes: only requests that existed
/// then, and one data connection, which (no push having begun) home only
/// admits as a pull. The sync reads the bytes once, in its plan: apply
/// holds that result rather than reading again.
#[test]
fn only_requests_a_0_4_14_home_knows_are_made() {
    let (bed, home) = synced(&[("keep.txt", "kept\n")]);
    on_both(&bed, "new.txt", "the same\n", "the same\n");
    let names = Mutex::default();
    let link = counting(&bed, &home, &names);
    let r = sync_over(&bed, &link, &SyncOpts::default());
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    assert_eq!(link.opened.load(std::sync::atomic::Ordering::SeqCst), 1);
    const KNOWN: &[&str] = &[
        "Subscriptions",
        "Acquire",
        "Heartbeat",
        "Release",
        "State",
        "Report",
        "Manifest",
        "BeginPush",
        "Rehash",
        "Agree",
        "Settle",
        "Interrupted",
        "Note",
    ];
    let names = names.lock().unwrap().clone();
    assert!(
        names.iter().all(|n| KNOWN.contains(&n.as_str())),
        "{names:?}"
    );
    assert!(
        !names.iter().any(|n| n == "BeginPush"),
        "nothing pushed: {names:?}"
    );
    settled(&bed, &home);
}
