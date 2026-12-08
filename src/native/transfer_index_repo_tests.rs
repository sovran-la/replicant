//! Index files that differ only as cache, on a real repo pulled from home
//! (rev 26).

use super::super::Env;
use super::*;
use crate::abort::Abort;
use crate::marker::Direction;
use crate::native::tests_fixture::{Fx, run};
use crate::testutil;
use crate::units::{SubSpec, UnitKind};
use std::path::Path;
use std::time::Duration;

/// A repo at home's `work/repo`, pulled to the leaf whole, and the leaf's
/// index then refreshed by a git that is not replicant's, the way an
/// editor's file watcher does it: same staging, other bytes.
struct Pulled {
    fx: Fx,
    t: Transfer,
}

fn repo_excludes() -> crate::exclude::Excludes {
    let spec = SubSpec {
        rel: "work".into(),
        exclude: vec!["target".into()],
        except: vec![],
        root: "work".into(),
    };
    crate::units::excludes(&spec, "work/repo", UnitKind::Repo, &[], &[]).unwrap()
}

fn state_of(repo: &Path) -> UnitState {
    crate::units::repo_facts(repo, &repo_excludes())
        .unwrap()
        .0
        .state
}

fn pulled() -> Pulled {
    let fx = Fx::new();
    let home = testutil::repo(&fx.home_work().join("repo"));
    testutil::write(&home.join("src/lib.rs"), "pub fn f() {}\n");
    testutil::git(&home, &["add", "src/lib.rs"]);
    testutil::git(&home, &["commit", "-qm", "two"]);
    let leaf = fx.leaf().join("repo");
    let t = Transfer {
        rel: "work/repo".into(),
        kind: UnitKind::Repo,
        leaf_path: leaf.clone(),
        excludes: repo_excludes(),
        settle: Some(Settle {
            home: state_of(&home),
            excludes: repo_excludes(),
        }),
        ..fx.transfer(Direction::Pull)
    };
    let lease = fx.lease();
    let (_, ran, _) = run(
        &fx.link(),
        &t,
        lease,
        1,
        &Abort::default(),
        Duration::from_secs(10),
    );
    fx.release(lease);
    assert!(ran.ok(), "the first pull: {ran:?}");
    assert_eq!(index(&leaf), index(&home), "the pull carried home's index");
    let before = index(&leaf);
    testutil::git(&leaf, &["update-index", "--really-refresh"]);
    assert_ne!(
        index(&leaf),
        before,
        "git rewrote the index with this side's stat data"
    );
    assert_eq!(
        state_of(&leaf),
        state_of(&home),
        "and it still means the same"
    );
    Pulled { fx, t }
}

fn index(repo: &Path) -> Vec<u8> {
    std::fs::read(repo.join(".git/index")).unwrap()
}

/// Run `f` with an [`Env`] on `p`'s home, under a queue entry of its own.
fn with_env<T>(p: &Pulled, f: impl FnOnce(&Env<'_>) -> T) -> T {
    let link = p.fx.link();
    let abort = Abort::default();
    let progress = |_| {};
    let lease = p.fx.lease();
    let env = Env {
        link: &link,
        me: "leaf",
        lease,
        abort: &abort,
        streams: 1,
        ack_timeout: Duration::from_secs(10),
        progress: &progress,
    };
    let out = f(&env);
    p.fx.release(lease);
    out
}

fn sends(p: &Pulled, t: &Transfer) -> Vec<String> {
    let d = with_env(p, |env| t.dry_run(env).unwrap());
    d.itemized.changes.iter().map(|c| c.path.clone()).collect()
}

#[test]
fn a_pull_onto_an_index_refreshed_here_sends_nothing_and_keeps_this_index() {
    let p = pulled();
    let leaf = p.t.leaf_path.clone();
    let mine = index(&leaf);
    assert_eq!(sends(&p, &p.t), Vec::<String>::new());
    let lease = p.fx.lease();
    let (d, ran, _) = run(
        &p.fx.link(),
        &p.t,
        lease,
        1,
        &Abort::default(),
        Duration::from_secs(10),
    );
    p.fx.release(lease);
    assert!(d.changes.is_empty(), "{d:?}");
    assert!(ran.ok(), "and it verifies: {ran:?}");
    assert_eq!(index(&leaf), mine, "the leaf's own index stays");
}

#[test]
fn without_home_state_the_refreshed_index_is_a_change_as_before() {
    let p = pulled();
    let t = Transfer {
        settle: None,
        ..p.t.clone()
    };
    assert_eq!(sends(&p, &t), [".git/index"]);
}

#[test]
fn a_staged_change_here_is_not_cache_and_the_index_goes() {
    let p = pulled();
    let leaf = &p.t.leaf_path;
    testutil::write(&leaf.join("README"), "staged here\n");
    testutil::git(leaf, &["add", "README"]);
    let got = sends(&p, &p.t);
    assert!(got.contains(&".git/index".to_string()), "{got:?}");
    assert!(got.contains(&"README".to_string()), "{got:?}");
}

#[test]
fn staging_only_is_not_cache_even_when_the_index_is_all_that_differs() {
    // The working tree matches home's again and home holds the staged
    // blob too, so the index is the one file that differs, and only the
    // hash can tell: it names the staged blob, so the index still goes.
    let p = pulled();
    let leaf = &p.t.leaf_path;
    let readme = leaf.join("README");
    let (bytes, mtime) = (std::fs::read(&readme).unwrap(), mtime_of(&readme));
    testutil::write(&readme, "staged, then undone on disk\n");
    testutil::git(leaf, &["add", "README"]);
    std::fs::write(&readme, bytes).unwrap();
    crate::native::manifest::tests::set_mtime(&readme, mtime.0, mtime.1);
    let oid = testutil::git(leaf, &["rev-parse", ":README"]);
    let object = format!(".git/objects/{}/{}", &oid[..2], oid[2..].trim());
    let home = p.fx.home_work().join("repo");
    std::fs::create_dir_all(home.join(&object).parent().unwrap()).unwrap();
    let copied = std::process::Command::new("cp")
        .arg("-p")
        .arg(leaf.join(&object))
        .arg(home.join(&object))
        .status()
        .unwrap();
    assert!(copied.success());
    assert_eq!(sends(&p, &p.t), [".git/index"]);
}

fn mtime_of(p: &Path) -> (u64, u32) {
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::metadata(p).unwrap();
    (m.mtime() as u64, m.mtime_nsec() as u32)
}

#[test]
fn verify_takes_a_refresh_after_the_transfer_for_what_it_is() {
    // What the 2026-12-07 failure was: the index written, then rewritten
    // by an editor before verification read it.
    let p = pulled();
    assert!(with_env(&p, |env| p.t.verify(env)).is_ok());
    let unsettled = Transfer {
        settle: None,
        ..p.t.clone()
    };
    let err = with_env(&p, |env| unsettled.verify(env)).unwrap_err();
    assert!(err.to_string().contains(".git/index"), "{err}");
}

#[test]
fn verify_still_catches_a_staged_change_made_after_the_transfer() {
    let p = pulled();
    let leaf = &p.t.leaf_path;
    testutil::write(&leaf.join("README"), "staged mid-sync\n");
    testutil::git(leaf, &["add", "README"]);
    let err = with_env(&p, |env| p.t.verify(env)).unwrap_err();
    assert!(err.to_string().contains(".git/index"), "{err}");
}
