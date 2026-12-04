//! A pull and a push write exactly what their dry runs itemized.

use super::*;

#[test]
fn a_pull_writes_exactly_what_its_dry_run_itemized_and_records_both_baselines() {
    let bed = Bed::enrolled();
    tree(&bed.home_hd.join("work"));
    let home = bed.home();
    let home_before = testutil::fingerprint(&bed.home_hd);
    let leaf_before = testutil::fingerprint(&bed.leaf_hd);
    let r = yes(&bed, &home);
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    assert_eq!(
        testutil::fingerprint(&bed.home_hd),
        home_before,
        "the source is untouched"
    );
    let leaf_after = testutil::fingerprint(&bed.leaf_hd);
    wrote_exactly(&leaf_before, &leaf_after, &r);
    let actions: Vec<(&str, &str)> = r
        .applied
        .iter()
        .map(|a| (a.rel.as_str(), a.action.as_str()))
        .collect();
    assert_eq!(
        actions,
        [
            ("work", "pull"),
            ("work/alpha", "pull"),
            ("work/beta", "pull"),
            ("work/nested/gamma", "pull")
        ]
    );
    assert!(!bed.leaf_hd.join("work/target").exists(), "excluded");
    assert!(markers(&bed.leaf_dirs.state()).is_empty());
    assert!(markers(&bed.home_dirs.state()).is_empty());

    // Both sides recorded the same baselines, and the next look agrees.
    let leaf_b: Vec<Baseline> = crate::baseline::store(&bed.leaf_dirs.state())
        .all()
        .unwrap();
    let home_b: Vec<Baseline> = leaf_baselines(&bed.home_dirs.state(), "leaf")
        .all()
        .unwrap();
    assert_eq!(leaf_b.len(), 4);
    assert_eq!(
        leaf_b
            .iter()
            .map(|b| (&b.rel, &b.leaf, &b.home))
            .collect::<Vec<_>>(),
        home_b
            .iter()
            .map(|b| (&b.rel, &b.leaf, &b.home))
            .collect::<Vec<_>>()
    );
    let after = plan_of(&bed, &home, false);
    for u in &after.units {
        assert_eq!(
            u.decision,
            Decision::Nothing {
                why: "unchanged".into()
            },
            "{}",
            u.rel
        );
    }
    let log = home.log(&Default::default()).unwrap();
    let synced: Vec<&str> = log
        .iter()
        .filter(|l| {
            l.event == "sync" && l.detail.ends_with(" ok") && !l.detail.contains(" units, ")
        })
        .map(|l| l.path.as_str())
        .collect();
    assert_eq!(
        synced,
        ["work", "work/alpha", "work/beta", "work/nested/gamma"]
    );
    assert!(
        log.iter().any(|l| l.event == "sync"
            && l.detail.starts_with("4 units, ")
            && l.detail.ends_with("; ok")),
        "{log:#?}"
    );
    assert!(home.queue.view().is_empty(), "released");
}

#[test]
fn a_push_writes_exactly_what_its_dry_run_itemized_on_home() {
    let bed = Bed::enrolled();
    tree(&bed.leaf_hd.join("work"));
    let home = bed.home();
    let leaf_before = testutil::fingerprint(&bed.leaf_hd);
    let home_before = testutil::fingerprint(&bed.home_hd);
    let r = yes(&bed, &home);
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    assert_eq!(testutil::fingerprint(&bed.leaf_hd), leaf_before);
    let home_after = testutil::fingerprint(&bed.home_hd);
    wrote_exactly(&home_before, &home_after, &r);
    assert!(r.applied.iter().all(|a| a.action == "push"));
    assert!(markers(&bed.home_dirs.state()).is_empty(), "cleared");
    for u in &plan_of(&bed, &home, false).units {
        assert_eq!(
            u.decision,
            Decision::Nothing {
                why: "unchanged".into()
            },
            "{}",
            u.rel
        );
    }

    // A change on the leaf is now a push of that change alone.
    testutil::write(&bed.leaf_hd.join("work/notes.txt"), "edited on the leaf\n");
    let before = testutil::fingerprint(&bed.home_hd);
    let r = yes(&bed, &home);
    assert_eq!(r.outcome, Outcome::Done);
    assert_eq!(r.applied.len(), 1, "{:#?}", r.applied);
    assert_eq!(r.applied[0].rel, "work");
    let got = changed(&before, &testutil::fingerprint(&bed.home_hd));
    assert_eq!(got, BTreeSet::from(["work/notes.txt".to_string()]));
    assert_eq!(got, itemized(&r));
}
