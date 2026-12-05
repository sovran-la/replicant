//! Review R4-01: what the plan of the answers shows again before "Apply
//! this plan?" is every unit whose plan changed, not only whose decision
//! did: a pull whose deletions changed, and a unit new in the re-plan.

use super::*;

/// The run of `conflicted` with home's `between` while the person answers
/// (taking home's `both.txt`): what it printed between "resolved:" and
/// "Apply this plan?", and before "resolved:".
fn answered_with(bed: &Bed, home: &Home, between: &dyn Fn(usize)) -> (String, String) {
    let lines = vec![answer("1"), answer("y")];
    let r = cli_with(bed, home, &tty(bed), lines, between);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    let resolved = r.out.find("resolved:").expect("planned again");
    let confirm = r.out.find("Apply this plan?").expect("asked");
    (r.out[resolved..confirm].into(), r.out[..resolved].into())
}

/// Repo `r` pulls in both plans; home deletes `extra.txt` from it while
/// the person answers. Its decision is the same, its deletions are not.
#[test]
fn a_pull_whose_deletions_changed_is_shown_again() {
    let (bed, home) = conflicted();
    let r_dir = bed.home_hd.join("work/r");
    testutil::repo(&r_dir);
    testutil::write(&r_dir.join("extra.txt"), "extra\n");
    testutil::git(&r_dir, &["add", "extra.txt"]);
    testutil::git(&r_dir, &["commit", "-qm", "extra"]);
    let yes = cli(&bed, &home, &tty(&bed), vec![answer("2"), answer("y")]);
    assert_eq!(yes.code, 0, "{}{}", yes.out, yes.err);
    testutil::next_second();
    testutil::write(&r_dir.join("README"), "r, edited on home\n");
    testutil::git(&r_dir, &["commit", "-qam", "readme"]);
    testutil::write(&bed.home_hd.join("work/both.txt"), "home's v3\n");
    testutil::write(
        &bed.leaf_hd.join("work/both.txt"),
        "the leaf's v3, longer\n",
    );
    let between = |n: usize| {
        if n == 1 {
            testutil::git(&r_dir, &["rm", "-q", "extra.txt"]);
            testutil::git(&r_dir, &["commit", "-qm", "gone"]);
        }
    };
    let (again, first) = answered_with(&bed, &home, &between);
    assert!(
        first.contains("work/r"),
        "pulled in the first plan: {first}"
    );
    assert!(again.contains("work/r"), "shown again: {again}");
    // The preview may cut the line naming it; the count is always there.
    assert!(again.contains("1 deleted"), "its deletion: {again}");
    assert!(!bed.leaf_hd.join("work/r/extra.txt").exists());
}

/// Repo `s`, made on home while the person answers, is in the re-plan only.
#[test]
fn a_unit_new_in_the_re_plan_is_shown_before_the_question() {
    let (bed, home) = conflicted();
    let s_dir = bed.home_hd.join("work/s");
    let between = |n: usize| {
        if n == 1 {
            testutil::repo(&s_dir);
            testutil::write(&s_dir.join("new.txt"), "new\n");
            testutil::git(&s_dir, &["add", "new.txt"]);
            testutil::git(&s_dir, &["commit", "-qm", "new"]);
        }
    };
    let (again, first) = answered_with(&bed, &home, &between);
    assert!(again.contains("work/s"), "shown: {again}");
    assert!(!first.contains("work/s"), "not in the first plan: {first}");
    assert_eq!(read(&bed.leaf_hd.join("work/s/new.txt")), "new\n");
}

/// Review E3A-01: loose unit `work` plans per file with no file conflict of
/// its own (`a.txt` changed here, `b.txt` on home), while repo `work/r` is
/// a conflict the person answers. `change` runs while they answer; the
/// halves of `work` it changes are shown again before "Apply this plan?".
fn per_file_halves_changed_while_answering(change: &dyn Fn(&Bed)) -> (Bed, String, String) {
    let (bed, home) = synced(&[("a.txt", "a1\n"), ("b.txt", "b1\n"), ("c.txt", "c1\n")]);
    let r_dir = bed.home_hd.join("work/r");
    testutil::repo(&r_dir);
    let yes = cli(&bed, &home, &tty(&bed), vec![answer("y")]);
    assert_eq!(yes.code, 0, "{}{}", yes.out, yes.err);
    testutil::next_second();
    testutil::write(&r_dir.join("README"), "r, edited on home\n");
    testutil::git(&r_dir, &["commit", "-qam", "readme"]);
    testutil::write(&bed.leaf_hd.join("work/r/README"), "r, edited here\n");
    testutil::write(&bed.leaf_hd.join("work/a.txt"), "a2 from the leaf\n");
    testutil::write(&bed.home_hd.join("work/b.txt"), "b2 from home\n");
    let between = |n: usize| {
        if n == 1 {
            change(&bed);
        }
    };
    let (again, first) = answered_with(&bed, &home, &between);
    assert!(first.contains("Repo conflict: work/r"), "{first}");
    (bed, again, first)
}

/// Home deletes `c.txt` while the person answers: the pull half's deletion.
#[test]
fn a_per_file_pull_half_whose_deletions_changed_is_shown_again() {
    let (bed, again, first) = per_file_halves_changed_while_answering(&|bed| {
        std::fs::remove_file(bed.home_hd.join("work/c.txt")).unwrap();
    });
    assert!(!first.contains("c.txt"), "not in the first plan: {first}");
    assert!(again.contains("← here: 1 changed, 1 deleted"), "{again}");
    assert!(again.contains("- c.txt"), "shown again: {again}");
    assert!(!bed.leaf_hd.join("work/c.txt").exists());
}

/// This leaf deletes `c.txt` while the person answers: the push half's.
#[test]
fn a_per_file_push_half_whose_deletions_changed_is_shown_again() {
    let (bed, again, first) = per_file_halves_changed_while_answering(&|bed| {
        std::fs::remove_file(bed.leaf_hd.join("work/c.txt")).unwrap();
    });
    assert!(!first.contains("c.txt"), "not in the first plan: {first}");
    assert!(again.contains("→ home: 1 changed, 1 deleted"), "{again}");
    assert!(again.contains("- c.txt"), "shown again: {again}");
    assert!(!bed.home_hd.join("work/c.txt").exists());
}
