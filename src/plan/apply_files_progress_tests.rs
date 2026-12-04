//! A unit synced per file shows live counters, as a whole transfer does
//! (review EXB-04): both halves' counts run on as one, against both halves'
//! totals, and end at them.

use super::super::progress_tests::sync_watched;
use super::resume::two_ways;
use super::*;

#[test]
fn a_per_file_units_counters_run_over_both_halves_and_end_at_its_totals() {
    let (bed, home) = two_ways();
    let all = std::sync::Mutex::new(Vec::new());
    let (r, _) = sync_watched(&bed, &home, &|e, _| {
        if let ProgressEvent::UnitProgress {
            rel,
            action,
            files_done,
            files_total,
            bytes_done,
            bytes_total,
            ..
        } = e
        {
            assert_eq!((rel.as_str(), action.as_str()), ("work", "per file"));
            let c = (*files_done, *files_total, *bytes_done, *bytes_total);
            all.lock().unwrap().push(c);
        }
    });
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    let all = all.into_inner().unwrap();
    // `pushed.txt` goes up, `pulled.txt` down: both halves' files and bytes.
    let bytes = ("v2 from the leaf\n".len() + "v2 from home\n".len()) as u64;
    assert!(!all.is_empty(), "no counters for a per-file unit");
    for w in all.windows(2) {
        assert!(w[1].0 >= w[0].0 && w[1].2 >= w[0].2, "monotonic: {all:?}");
    }
    assert!(all.iter().all(|c| (c.1, c.3) == (2, bytes)), "{all:?}");
    assert!(
        all.iter().any(|c| c.0 == 1),
        "the push half's own end: {all:?}"
    );
    assert_eq!(all.last(), Some(&(2, 2, bytes, bytes)), "{all:?}");
    assert_eq!(r.applied[0].files_changed, 2);
    settled(&bed, &home);
}
