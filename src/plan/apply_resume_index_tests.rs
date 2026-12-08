//! A resumed repo pull and an index another git rewrote here (rev 26): the
//! 2026-12-07 incident on blackbook. A pull wrote everything, an editor's
//! git status refreshed the leaf's `.git/index` before verification read
//! it, and the resume then refused on guardrail 6 over that index, though
//! nothing but its stat cache had changed.

use super::marker_tests::interrupted;
use super::*;
use crate::guard::Guard;
use crate::marker::Marker;
use std::path::PathBuf;

/// The interrupted pull of `work/alpha`, then the leaf brought level with
/// home by hand (what the real pull had written before it failed), and its
/// index refreshed by a git that is not replicant's.
fn level_then_refreshed() -> (Bed, Home, PathBuf) {
    let (bed, home) = interrupted("work/alpha", "/work/alpha/", "work/alpha/README");
    let (src, alpha) = (
        bed.home_hd.join("work/alpha"),
        bed.leaf_hd.join("work/alpha"),
    );
    let copied = std::process::Command::new("cp")
        .arg("-Rpf")
        .arg(src.join("."))
        .arg(&alpha)
        .status()
        .unwrap();
    assert!(copied.success());
    let before = index(&alpha);
    testutil::git(&alpha, &["update-index", "--really-refresh"]);
    assert_ne!(
        index(&alpha),
        before,
        "this side's stat data, written after the marker"
    );
    (bed, home, alpha)
}

fn index(repo: &Path) -> Vec<u8> {
    std::fs::read(repo.join(".git/index")).unwrap()
}

fn markers_left(bed: &Bed) -> Vec<String> {
    crate::marker::store(&bed.leaf_dirs.state())
        .all()
        .unwrap()
        .into_iter()
        .map(|m: Marker| m.rel)
        .collect()
}

#[test]
fn a_resume_whose_only_difference_is_a_refreshed_index_settles_and_keeps_it() {
    let (bed, home, alpha) = level_then_refreshed();
    let mine = index(&alpha);
    let p = plan_of(&bed, &home, true);
    let u = unit(&p, "work/alpha", UnitKind::Repo);
    assert!(u.refusals.is_empty(), "no guardrail 6 over cache: {u:#?}");
    let d = u.diff.as_ref().expect("a resume is diffed");
    assert_eq!(d.files_changed, 0, "{d:#?}");
    let r = yes(&bed, &home);
    assert_eq!(r.outcome, Outcome::Done, "{r:#?}");
    assert!(
        r.applied.iter().any(|a| a.rel == "work/alpha" && a.resumed),
        "{r:#?}"
    );
    assert!(markers_left(&bed).is_empty(), "the marker is cleared");
    assert_eq!(index(&alpha), mine, "the leaf's own index stays");
    assert_eq!(
        plan_of(&bed, &home, true)
            .units
            .iter()
            .filter(|u| u.diff.is_some())
            .count(),
        0,
        "and the next sync has nothing to do"
    );
}

#[test]
fn a_resume_onto_a_change_staged_here_still_refuses_on_guardrail_6() {
    let (bed, home, alpha) = level_then_refreshed();
    testutil::write(
        &alpha.join("README"),
        "staged here after the interruption\n",
    );
    testutil::git(&alpha, &["add", "README"]);
    let p = plan_of(&bed, &home, true);
    let u = unit(&p, "work/alpha", UnitKind::Repo);
    let g = u
        .refusals
        .iter()
        .find(|r| r.guard == Guard::ChangedSinceInterrupted)
        .unwrap_or_else(|| panic!("no guardrail 6: {u:#?}"));
    assert!(
        g.detail.iter().any(|d| d.starts_with(".git/index: ")),
        "the staged index is named: {g:#?}"
    );
    let r = yes(&bed, &home);
    assert!(matches!(r.outcome, Outcome::Blocked { .. }), "{r:#?}");
    assert_eq!(markers_left(&bed), ["work/alpha"], "the marker stays");
}
