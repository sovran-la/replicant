//! Comparing files both sides changed by their bytes (rev 25, owner
//! decision 2026-12-03), over the pull home already serves.

use super::*;
use crate::abort::Abort;
use crate::daemon::wire::{HomeReply, HomeRequest};
use crate::native::conn::Conn;
use crate::native::manifest::tests::set_mtime;
use crate::native::session;
use crate::native::tests_fixture::{Fault, Faulty, Fx, manifest};
use crate::plan::{DataLink, HomeLink};
use std::path::Path;
use std::time::Duration;

fn env<'a>(link: &'a dyn HomeLink, lease: u64, abort: &'a Abort) -> Env<'a> {
    Env {
        link,
        me: "leaf",
        lease,
        abort,
        streams: 1,
        ack_timeout: Duration::from_secs(20),
        progress: &|_| {},
    }
}

/// A dry run's queue entry, which writes nothing.
fn dry_lease(fx: &Fx) -> u64 {
    let reply = fx.link().call(HomeRequest::Acquire {
        no_wait: true,
        apply: false,
    });
    match reply.unwrap() {
        HomeReply::Lease { lease, .. } => lease,
        other => panic!("{other:?}"),
    }
}

fn bytes(n: usize, seed: u8) -> Vec<u8> {
    (0..n).map(|i| (i as u8).wrapping_mul(7) ^ seed).collect()
}

/// `rel` on both sides with `home`'s and `leaf`'s bytes, an hour apart.
fn both(fx: &Fx, rel: &str, home: &[u8], leaf: &[u8]) {
    for (root, b, secs) in [
        (fx.home_work(), home, 1_700_000_000),
        (fx.leaf(), leaf, 1_700_003_600),
    ] {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b).unwrap();
        set_mtime(&p, secs, 0);
    }
}

/// (home's entry, this leaf's) of each of `rels`, as both sides are now.
fn pairs(fx: &Fx, rels: &[&str]) -> Vec<(Entry, Entry)> {
    let (h, l) = (manifest(&fx.home_work()), manifest(&fx.leaf()));
    let get = |m: &crate::native::Manifest, r: &str| m.get(r).cloned().unwrap();
    rels.iter().map(|r| (get(&h, r), get(&l, r))).collect()
}

fn same(fx: &Fx, link: &dyn HomeLink, lease: u64, p: &[(Entry, Entry)]) -> Vec<String> {
    let abort = Abort::default();
    let t = fx.transfer(Direction::Push);
    t.same_bytes(&env(link, lease, &abort), p)
        .into_iter()
        .collect()
}

const BIG: usize = 2 * (1 << 20) + 4321;

#[test]
fn the_same_bytes_with_other_mtimes_are_found_the_same_small_or_large() {
    let fx = Fx::new();
    both(&fx, "a.txt", b"same\n", b"same\n");
    both(&fx, "differ.txt", b"home\n", b"leaf\n");
    both(&fx, "big/same.bin", &bytes(BIG, 1), &bytes(BIG, 1));
    let mut last = bytes(BIG, 1);
    *last.last_mut().unwrap() ^= 0xff;
    both(&fx, "big/last.bin", &bytes(BIG, 1), &last);
    let mut first = bytes(BIG, 1);
    first[0] ^= 0xff;
    both(&fx, "big/first.bin", &bytes(BIG, 1), &first);
    let rels = [
        "a.txt",
        "big/first.bin",
        "big/last.bin",
        "big/same.bin",
        "differ.txt",
    ];
    let p = pairs(&fx, &rels);
    assert_ne!(p[0].0.mtime_ns, p[0].1.mtime_ns);
    // A dry run's queue entry is enough: a pull only reads home.
    let lease = dry_lease(&fx);
    assert_eq!(same(&fx, &fx.link(), lease, &p), ["a.txt", "big/same.bin"]);
    assert!(same(&fx, &fx.link(), lease, &[]).is_empty());
}

#[test]
fn a_side_changed_since_its_manifest_is_not_the_same() {
    for home_side in [true, false] {
        let fx = Fx::new();
        both(&fx, "a.txt", b"same\n", b"same\n");
        both(&fx, "big.bin", &bytes(BIG, 2), &bytes(BIG, 2));
        let p = pairs(&fx, &["a.txt", "big.bin"]);
        // The same bytes again, but not the entry the decision saw.
        let root = if home_side { fx.home_work() } else { fx.leaf() };
        for rel in ["a.txt", "big.bin"] {
            set_mtime(&root.join(rel), 1_700_009_999, 0);
        }
        let lease = fx.lease();
        let got = same(&fx, &fx.link(), lease, &p);
        assert!(got.is_empty(), "home side {home_side}: {got:?}");
    }
}

#[test]
fn a_leaf_file_changed_while_it_was_read_is_not_the_same() {
    let fx = Fx::new();
    let p = fx.leaf().join("a.bin");
    std::fs::create_dir_all(fx.leaf()).unwrap();
    let b = bytes(BIG, 3);
    std::fs::write(&p, &b).unwrap();
    let e = manifest(&fx.leaf()).get("a.bin").cloned().unwrap();
    let src = Source::open(&fx.leaf(), false, None).unwrap();

    // Read whole and unchanged: the same.
    let mut r = Reading::open(&src, &e).unwrap();
    assert!(r.feed(&b[..1000]) && r.feed(&b[1000..]));
    assert!(r.finish());

    // Touched halfway through: not the same, though every byte agreed.
    let mut r = Reading::open(&src, &e).unwrap();
    assert!(r.feed(&b[..1000]));
    set_mtime(&p, 1_700_000_001, 5);
    assert!(r.feed(&b[1000..]));
    assert!(!r.finish());
    set_mtime(
        &p,
        (e.mtime_ns / 1_000_000_000) as u64,
        (e.mtime_ns % 1_000_000_000) as u32,
    );

    // Home's copy longer, shorter or other than this one.
    let mut r = Reading::open(&src, &e).unwrap();
    assert!(!r.feed(&[b.as_slice(), b"x"].concat()));
    let mut r = Reading::open(&src, &e).unwrap();
    assert!(r.feed(&b[..b.len() - 1]));
    assert!(!r.finish());
    let mut r = Reading::open(&src, &e).unwrap();
    assert!(!r.feed(&bytes(BIG, 4)));

    // Not what the manifest showed by the time it is opened.
    std::fs::write(&p, &b).unwrap();
    assert!(Reading::open(&src, &e).is_none());
}

/// Put `e`'s exact entry back at `p`: its bytes, mode and mtime.
fn restore(p: &Path, b: &[u8], e: &Entry) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(p, b).unwrap();
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(e.mode)).unwrap();
    let (s, ns) = (e.mtime_ns / 1_000_000_000, e.mtime_ns % 1_000_000_000);
    set_mtime(p, s as u64, ns as u32);
}

/// The file read and the file at its path are checked apart: either one
/// no longer the entry compared is not the same.
#[test]
fn the_open_file_and_the_path_must_both_still_be_the_entry() {
    use std::os::unix::fs::PermissionsExt;
    let fx = Fx::new();
    let p = fx.leaf().join("a.bin");
    std::fs::create_dir_all(fx.leaf()).unwrap();
    let b = bytes(BIG, 7);
    restore(&p, &b, &f_entry(&b));
    let e = manifest(&fx.leaf()).get("a.bin").cloned().unwrap();
    let src = Source::open(&fx.leaf(), false, None).unwrap();

    // Another file renamed over the path while the old one is read: the
    // descriptor's file is unchanged, the path's is not.
    let mut r = Reading::open(&src, &e).unwrap();
    let other = fx.leaf().join("other.bin");
    std::fs::write(&other, &b).unwrap();
    std::fs::rename(&other, &p).unwrap();
    assert!(r.feed(&b));
    assert!(!r.finish());
    restore(&p, &b, &e);

    // The file being read changes, and an exact copy of the entry takes
    // its path: the path looks unchanged, the descriptor's file is not.
    let mut r = Reading::open(&src, &e).unwrap();
    let old = fx.leaf().join("old.bin");
    std::fs::rename(&p, &old).unwrap();
    restore(&p, &b, &e);
    set_mtime(&old, 1_700_000_002, 9);
    assert!(r.feed(&b));
    assert!(!r.finish());

    // Only its mode changed since the manifest: not opened at all.
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert!(Reading::open(&src, &e).is_none());
    restore(&p, &b, &e);
    assert!(Reading::open(&src, &e).is_some_and(|mut r| r.feed(&b) && r.finish()));
}

/// `a.bin` holding `b`, 0644, at a fixed mtime: for [`restore`] to write.
fn f_entry(b: &[u8]) -> Entry {
    Entry {
        rel: "a.bin".into(),
        kind: EntryKind::File,
        size: b.len() as u64,
        mtime_ns: 1_700_000_000_000_000_000,
        mode: 0o644,
        link: None,
    }
}

#[test]
fn a_refused_or_broken_connection_compares_nothing_and_fails_nothing() {
    let fx = Fx::new();
    both(&fx, "a.txt", b"same\n", b"same\n");
    both(&fx, "big.bin", &bytes(BIG, 5), &bytes(BIG, 5));
    let p = pairs(&fx, &["a.txt", "big.bin"]);
    // No queue entry: home refuses the hello.
    assert!(same(&fx, &fx.link(), 999, &p).is_empty());
    let lease = fx.lease();
    // Cut partway through the large file, after the small one's batch.
    let cut = Faulty::new(fx.link(), Fault::CutAfter(0, 1 << 20));
    let got = same(&fx, &cut, lease, &p);
    assert!(!got.contains(&"big.bin".to_string()), "{got:?}");
    // An abort already raised: nothing is asked.
    let abort = Abort::default();
    abort.raise_because("gone");
    let t = fx.transfer(Direction::Push);
    assert!(t.same_bytes(&env(&fx.link(), lease, &abort), &p).is_empty());
    assert_eq!(same(&fx, &fx.link(), lease, &p), ["a.txt", "big.bin"]);
}

#[test]
fn nothing_is_written_on_either_side() {
    let fx = Fx::new();
    both(&fx, "a.txt", b"same\n", b"same\n");
    both(&fx, "b.txt", b"home\n", b"leaf\n");
    let before = |r: &Path| crate::testutil::fingerprint(r);
    let (h, l) = (before(&fx.home_work()), before(&fx.leaf()));
    let lease = fx.lease();
    let p = pairs(&fx, &["a.txt", "b.txt"]);
    assert_eq!(same(&fx, &fx.link(), lease, &p), ["a.txt"]);
    assert_eq!(before(&fx.home_work()), h);
    assert_eq!(before(&fx.leaf()), l);
}

#[path = "transfer_compare_home_tests.rs"]
mod home;
