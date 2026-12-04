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
