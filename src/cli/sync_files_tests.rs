//! A loose unit decided per file at the terminal (rev 25, brief D3 and D5):
//! its halves and every deletion shown before "Apply this plan?", each file
//! conflict asked by itself and planned again, a skip ending the run in red
//! with exit 2, and nobody to ask blocking.

use super::*;

fn read(p: &std::path::Path) -> String {
    std::fs::read_to_string(p).unwrap()
}

/// `work`'s loose unit synced once from home with `files`, then a second
/// later, so a later write is newer.
fn synced(files: &[(&str, &str)]) -> (Bed, Home) {
    let bed = Bed::enrolled();
    for (p, text) in files {
        testutil::write(&bed.home_hd.join("work").join(p), text);
    }
    let home = bed.home();
    let first = cli(&bed, &home, &tty(&bed), vec![answer("y")]);
    assert_eq!(first.code, 0, "{}{}", first.out, first.err);
    testutil::next_second();
    (bed, home)
}

/// `both.txt` changed differently on each side; `other.txt` only on home.
fn conflicted() -> (Bed, Home) {
    let (bed, home) = synced(&[("both.txt", "v1\n"), ("other.txt", "v1\n")]);
    testutil::write(&bed.home_hd.join("work/both.txt"), "home's v2\n");
    testutil::write(
        &bed.leaf_hd.join("work/both.txt"),
        "the leaf's v2, longer\n",
    );
    testutil::write(&bed.home_hd.join("work/other.txt"), "v2 from home\n");
    (bed, home)
}

#[test]
fn every_deletion_of_both_halves_is_shown_before_apply_this_plan() {
    let names: Vec<String> = (0..15).map(|i| format!("f{i:02}.txt")).collect();
    let mut files: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), "x\n")).collect();
    // One stays, or the leaf's side would be empty: a whole conflict.
    files.push(("stays.txt", "s\n"));
    let (bed, home) = synced(&files);
    for n in &names {
        std::fs::remove_file(bed.leaf_hd.join("work").join(n)).unwrap();
    }
    testutil::write(&bed.home_hd.join("work/new.txt"), "new on home\n");
    let r = cli(&bed, &home, &tty(&bed), vec![answer("y")]);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    let confirm = r.out.find("Apply this plan?").expect("asked");
    let push = r.out.find("15 deleted").expect("the push half's line");
    let pull = r
        .out
        .find("← here: 1 changed, 0 deleted")
        .expect("the pull half's line");
    assert!(push < confirm && pull < confirm, "{}", r.out);
    for n in &names {
        let at = r
            .out
            .find(&format!("      - {n}\n"))
            .unwrap_or_else(|| panic!("{n}: {}", r.out));
        assert!(at < confirm, "{n} shown after the question");
        assert!(!bed.home_hd.join("work").join(n).exists());
    }
    assert!(!r.out[..confirm].contains("more (--verbose)"), "{}", r.out);
    assert_eq!(read(&bed.leaf_hd.join("work/new.txt")), "new on home\n");
}

/// What the first plan found the same bytes (`same.txt`) is carried, not
/// read again, by the plan of the person's answers and by the sync, which
/// is held to it; so are the skips (reviews R3-01, R3-02).
#[test]
fn the_same_bytes_and_the_skips_are_carried_with_the_answers() {
    use crate::native::manifest::tests::set_mtime;
    let (bed, home) = conflicted();
    for (side, text) in [(&bed.home_hd, "home's\n"), (&bed.leaf_hd, "the leaf's\n")] {
        testutil::write(&side.join("work/skipped.txt"), text);
    }
    for (side, secs) in [(&bed.home_hd, 7200), (&bed.leaf_hd, 3600)] {
        let f = side.join("work/same.txt");
        testutil::write(&f, "the same\n");
        set_mtime(&f, crate::now_secs() - secs, 1);
    }
    let lines = vec![answer("1"), answer("s"), answer("y")];
    let r = cli(&bed, &home, &tty(&bed), lines);
    assert_eq!(r.code, 2, "{}{}", r.out, r.err);
    let carried = r#"skip-files:["work/skipped.txt"] same:["work/same.txt"]"#;
    assert_eq!(
        r.sent,
        [
            "dry-run".to_string(),
            format!("dry-run resolve:work:both.txt=home {carried}"),
            format!("sync expect:true confirm:[] resolve:work:both.txt=home skip:[] {carried}"),
        ]
    );
    assert_eq!(read(&bed.leaf_hd.join("work/both.txt")), "home's v2\n");
    assert_eq!(read(&bed.leaf_hd.join("work/skipped.txt")), "the leaf's\n");
}

#[test]
fn a_file_conflict_is_asked_planned_again_and_applied() {
    let (bed, home) = conflicted();
    let r = cli(&bed, &home, &tty(&bed), vec![answer("1"), answer("y")]);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    assert_eq!(
        r.sent,
        [
            "dry-run",
            "dry-run resolve:work:both.txt=home",
            "sync expect:true confirm:[] resolve:work:both.txt=home skip:[]",
        ]
    );
    let asked = r.out.find("File conflict: work/both.txt").expect("asked");
    let size = r.out.find("22 B").expect("the leaf's size");
    let shown = r
        .out
        .find("file conflict: both.txt, taking")
        .expect("planned again");
    let confirmed = r.out.find("Apply this plan?").expect("confirmed");
    assert!(
        asked < size && size < shown && shown < confirmed,
        "{}",
        r.out
    );
    assert_eq!(read(&bed.leaf_hd.join("work/both.txt")), "home's v2\n");
    assert_eq!(read(&bed.leaf_hd.join("work/other.txt")), "v2 from home\n");
    assert!(
        r.out.contains("what this pull replaced here is kept in"),
        "{}",
        r.out
    );
}

/// Skip is not neutral: the rest goes, the run ends with `<unit>/<path>` in
/// red, exit 2, and `status` shows the file unresolved.
#[test]
fn a_skipped_file_lets_the_rest_go_and_ends_the_run_with_exit_2() {
    let (bed, home) = conflicted();
    let r = cli(&bed, &home, &tty(&bed), vec![answer("s"), answer("y")]);
    assert_eq!(r.code, 2, "{}{}", r.out, r.err);
    assert_eq!(
        r.sent,
        [
            "dry-run",
            "sync expect:true confirm:[] skip-files:[\"work/both.txt\"]"
        ]
    );
    assert!(
        r.out
            .trim_end()
            .ends_with("1 conflict left unresolved; the next sync asks again:\n  work/both.txt"),
        "{}",
        r.out
    );
    assert_eq!(read(&bed.leaf_hd.join("work/other.txt")), "v2 from home\n");
    assert_eq!(
        read(&bed.leaf_hd.join("work/both.txt")),
        "the leaf's v2, longer\n"
    );
    let status = cli(
        &bed,
        &home,
        &Args {
            dry_run: true,
            ..tty(&bed)
        },
        vec![],
    );
    assert!(
        status.out.contains("    1 file unresolved: both.txt\n"),
        "{}",
        status.out
    );
    assert_eq!(status.code, 2, "the file conflict is open again");
}

/// Without a terminal, or with `--yes`, an open file conflict blocks the
/// whole sync, as a conflict does: nothing is written.
#[test]
fn nobody_to_ask_blocks_on_a_file_conflict() {
    let (bed, home) = conflicted();
    let before = everything(&bed);
    let unasked = Args {
        interactive: false,
        ..tty(&bed)
    };
    let r = cli(&bed, &home, &unasked, vec![]);
    assert_eq!(r.code, 2, "{}{}", r.out, r.err);
    assert_eq!(r.sent, ["dry-run"]);
    assert!(r.err.contains("blocked; nothing written"), "{}", r.err);
    assert!(!r.err.contains("Which?"), "{}", r.err);
    let yes = Args {
        yes: true,
        ..unasked
    };
    let r = cli(&bed, &home, &yes, vec![]);
    assert_eq!(r.code, 2, "{}{}", r.out, r.err);
    assert!(
        r.err.contains("work: 1 file conflict: both.txt"),
        "{}",
        r.err
    );
    assert_eq!(everything(&bed), before);
}

/// The 2026-12-03 case at the terminal: no question but "Apply this plan?".
#[test]
fn changes_on_both_sides_to_different_files_ask_only_to_apply() {
    let (bed, home) = synced(&[("a.txt", "a\n"), ("b.txt", "b\n")]);
    std::fs::remove_file(bed.leaf_hd.join("work/a.txt")).unwrap();
    testutil::write(&bed.home_hd.join("work/b.txt"), "b2 from home\n");
    let r = cli(&bed, &home, &tty(&bed), vec![answer("y")]);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    assert!(!r.out.contains("Which?"), "{}", r.out);
    assert_eq!(r.out.matches("[y/N]").count(), 1, "{}", r.out);
    assert!(r.out.contains("per file"), "{}", r.out);
}

/// The same bytes made on both sides at different times (owner decision
/// 2026-12-03): the terminal's dry run, under a dry run's queue entry,
/// compares them, so the only question is "Apply this plan?".
#[test]
fn the_same_bytes_on_both_sides_are_never_asked_about() {
    let (bed, home) = synced(&[("both.txt", "v1\n"), ("other.txt", "v1\n")]);
    testutil::write(&bed.home_hd.join("work/both.txt"), "v2, made twice\n");
    testutil::next_second();
    testutil::write(&bed.leaf_hd.join("work/both.txt"), "v2, made twice\n");
    testutil::write(&bed.home_hd.join("work/other.txt"), "v2 from home\n");
    let r = cli(&bed, &home, &tty(&bed), vec![answer("y")]);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    assert!(!r.out.contains("File conflict"), "{}", r.out);
    assert_eq!(r.out.matches("[y/N]").count(), 1, "{}", r.out);
    assert_eq!(read(&bed.leaf_hd.join("work/other.txt")), "v2 from home\n");
    assert_eq!(read(&bed.leaf_hd.join("work/both.txt")), "v2, made twice\n");
}

/// Review EXA-04 (D5): after the answers, every unit the plan of the answers
/// changes is shown again before "Apply this plan?", not only the answered
/// ones. Home deletes `extra.txt` from repo `r` while the person answers:
/// `r`'s pull and its deletion are shown before the question. Repo `q`,
/// pulled the same in both plans, is not shown twice.
#[test]
fn a_unit_the_plan_of_the_answers_changes_is_shown_before_apply_this_plan() {
    let (bed, home) = conflicted();
    for r in ["q", "r"] {
        let dir = bed.home_hd.join("work").join(r);
        testutil::repo(&dir);
        testutil::write(&dir.join("extra.txt"), "extra\n");
        testutil::git(&dir, &["add", "extra.txt"]);
        testutil::git(&dir, &["commit", "-qm", "extra"]);
    }
    let yes = cli(&bed, &home, &tty(&bed), vec![answer("2"), answer("y")]);
    assert_eq!(yes.code, 0, "{}{}", yes.out, yes.err);
    testutil::next_second();
    testutil::write(&bed.home_hd.join("work/q/README"), "q, edited on home\n");
    testutil::git(&bed.home_hd.join("work/q"), &["commit", "-qam", "q"]);
    testutil::write(&bed.home_hd.join("work/both.txt"), "home's v3\n");
    testutil::write(
        &bed.leaf_hd.join("work/both.txt"),
        "the leaf's v3, longer\n",
    );
    let r_dir = bed.home_hd.join("work/r");
    let between = |n: usize| {
        if n == 1 {
            testutil::git(&r_dir, &["rm", "-q", "extra.txt"]);
            testutil::git(&r_dir, &["commit", "-qm", "gone"]);
        }
    };
    let lines = vec![answer("1"), answer("y")];
    let r = cli_with(&bed, &home, &tty(&bed), lines, &between);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    let resolved = r.out.find("resolved:").expect("planned again");
    let confirm = r.out.find("Apply this plan?").expect("asked");
    let again = &r.out[resolved..confirm];
    assert!(again.contains("work/r"), "r shown again: {}", r.out);
    assert!(again.contains("- extra.txt"), "its deletion: {}", r.out);
    assert!(!again.contains("work/q"), "q unchanged, once: {}", r.out);
    assert!(r.out[..resolved].contains("work/q"), "{}", r.out);
    assert!(!bed.leaf_hd.join("work/r/extra.txt").exists());
}

#[path = "sync_again_tests.rs"]
mod again;
