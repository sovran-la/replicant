//! [`MtlsListener::bind_all`] with real binds and the real clock, waits kept
//! short. TEST-NET-1 (192.0.2.0/24, RFC 5737) is on no interface here, so
//! binding it is the `EADDRNOTAVAIL` a boot-time daemon sees. Upper bounds
//! are generous: they tell "waited once" from "waited per address" or "hung",
//! not milliseconds.

use super::tests::ids;
use super::*;
use crate::config::Addresses;
use std::time::Instant;

const ABSENT: &str = "192.0.2.1:0";

fn list(a: &[&str]) -> Addresses {
    Addresses::new(a.iter().map(|s| s.to_string()).collect()).unwrap()
}

/// The premise of every test below: this machine really refuses it so.
fn absent_is_not_here() {
    let Err(e) = TcpListener::bind(ABSENT) else {
        panic!("192.0.2.1 is on an interface here");
    };
    assert!(bind::not_here_yet(&e), "{e:?}");
    assert_eq!(e.raw_os_error(), Some(libc::EADDRNOTAVAIL), "{e:?}");
}

#[test]
fn an_address_on_no_interface_is_waited_for_then_fails_naming_it() {
    absent_is_not_here();
    let tmp = tempfile::tempdir().unwrap();
    let id = ids(tmp.path()).0;
    let wait = Duration::from_millis(600);
    let t = Instant::now();
    let err = MtlsListener::bind_all(&list(&[ABSENT]), &id, wait)
        .err()
        .unwrap()
        .to_string();
    let took = t.elapsed();
    assert!(
        err.contains(&format!(
            "could not bind {ABSENT}: not on this machine after waiting 0.6 s"
        )),
        "{err}"
    );
    assert!(took >= wait, "gave up early: {took:?}");
    assert!(took < Duration::from_secs(10), "{took:?}");
}

/// One wait for the list: a ready address and a missing one cost one
/// deadline, the error names only the missing one, and the ready one is
/// released with it.
#[test]
fn one_ready_and_one_absent_fail_once_naming_only_the_absent_one() {
    absent_is_not_here();
    let tmp = tempfile::tempdir().unwrap();
    let id = ids(tmp.path()).0;
    let ready = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .to_string();
    let wait = Duration::from_millis(500);
    let t = Instant::now();
    let err = MtlsListener::bind_all(&list(&[&ready, ABSENT, "192.0.2.2:0"]), &id, wait)
        .err()
        .unwrap()
        .to_string();
    let took = t.elapsed();
    assert!(
        err.contains(&format!(
            "could not bind {ABSENT}, 192.0.2.2:0: not on this machine"
        )),
        "{err}"
    );
    assert!(!err.contains(&ready), "{err}");
    assert!(took >= wait, "{took:?}");
    // A guard against a hang, not a check of one deadline: 5 s cannot tell
    // one 0.5 s wait from two. One deadline is checked by the message above
    // (both absent addresses named in one error), and exactly by the seam
    // test `every_address_that_never_appears_is_named_and_logged_once`.
    assert!(took < Duration::from_secs(5), "{took:?}");
    let again = TcpListener::bind(&ready);
    assert!(again.is_ok(), "the ready address was left bound: {again:?}");
}

#[test]
fn an_address_in_use_fails_at_once() {
    let tmp = tempfile::tempdir().unwrap();
    let id = ids(tmp.path()).0;
    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = taken.local_addr().unwrap().to_string();
    let t = Instant::now();
    let err = MtlsListener::bind_all(&list(&[&addr]), &id, Duration::from_secs(120))
        .err()
        .unwrap()
        .to_string();
    assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
    assert!(err.contains(&format!("could not bind {addr}: ")), "{err}");
    assert!(!err.contains("waiting"), "{err}");
}

/// Every entry is resolved before any wait: a bad entry behind an absent
/// one fails now, not after the absent one's wait.
#[test]
fn a_bad_entry_fails_at_once_even_behind_an_absent_one() {
    let tmp = tempfile::tempdir().unwrap();
    let id = ids(tmp.path()).0;
    let mut bad = vec!["0.0.0.0:7750", "no-such-host.invalid:7750", "[::]:7750"];
    let multi = "localhost:7750";
    if std::net::ToSocketAddrs::to_socket_addrs(multi).is_ok_and(|it| it.count() > 1) {
        bad.push(multi);
    } else {
        eprintln!("skipped the multiple-resolution case: localhost has one address here");
    }
    for b in bad {
        let t = Instant::now();
        let err = MtlsListener::bind_all(&list(&[ABSENT, b]), &id, Duration::from_secs(120))
            .err()
            .unwrap()
            .to_string();
        assert!(
            t.elapsed() < Duration::from_secs(10),
            "{b}: {:?}",
            t.elapsed()
        );
        assert!(
            err.contains(&format!("[daemon] listen = {b:?}")),
            "{b}: {err}"
        );
    }
}

/// `bind`, one address, keeps today's contract: no wait at all.
#[test]
fn bind_alone_does_not_wait() {
    absent_is_not_here();
    let tmp = tempfile::tempdir().unwrap();
    let id = ids(tmp.path()).0;
    let t = Instant::now();
    let err = MtlsListener::bind(ABSENT, &id).err().unwrap().to_string();
    assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
    assert!(
        err.starts_with(&format!("config: could not bind {ABSENT}: ")),
        "{err}"
    );
    assert!(!err.contains("waiting"), "{err}");
}

#[test]
fn every_listed_address_that_is_here_binds_in_order() {
    let tmp = tempfile::tempdir().unwrap();
    let id = ids(tmp.path()).0;
    let a = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let b = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let got = MtlsListener::bind_all(
        &list(&[&a.to_string(), &b.to_string()]),
        &id,
        Duration::from_secs(120),
    )
    .unwrap();
    let addrs: Vec<_> = got.iter().map(|l| l.local_addr()).collect();
    assert_eq!(addrs, vec![a, b]);
}

/// What std decodes each errno to, on this platform: the reason both the
/// raw value and the kind are checked, and why `EADDRINUSE` is not waited for.
#[test]
fn std_maps_eaddrnotavail_to_addr_not_available_and_in_use_apart() {
    #[cfg(target_os = "linux")]
    assert_eq!(libc::EADDRNOTAVAIL, 99);
    #[cfg(target_os = "macos")]
    assert_eq!(libc::EADDRNOTAVAIL, 49);
    assert_eq!(
        io::Error::from_raw_os_error(libc::EADDRNOTAVAIL).kind(),
        io::ErrorKind::AddrNotAvailable
    );
    assert!(bind::not_here_yet(&io::Error::from_raw_os_error(
        libc::EADDRNOTAVAIL
    )));
    let in_use = io::Error::from_raw_os_error(libc::EADDRINUSE);
    assert_eq!(in_use.kind(), io::ErrorKind::AddrInUse);
    assert!(!bind::not_here_yet(&in_use));
    assert!(!bind::not_here_yet(&io::Error::from_raw_os_error(
        libc::EACCES
    )));
    assert!(!bind::not_here_yet(&io::Error::other("x")));
}

#[test]
fn resolve_refuses_what_it_always_refused() {
    let err = |a: &str| bind::resolve(a).err().unwrap().to_string();
    assert!(err("0.0.0.0:7750").contains("every interface"));
    assert!(err("[::]:7750").contains("every interface"));
    let e = err("no-such-host.invalid:7750");
    assert!(
        e.starts_with("config: [daemon] listen = \"no-such-host.invalid:7750\": "),
        "{e}"
    );
    let e = err("127.0.0.1");
    assert!(
        e.starts_with("config: [daemon] listen = \"127.0.0.1\": "),
        "{e}"
    );
    assert_eq!(
        bind::resolve("127.0.0.1:7750").unwrap().to_string(),
        "127.0.0.1:7750"
    );
    // A name with more than one address, where this machine has one.
    match std::net::ToSocketAddrs::to_socket_addrs("localhost:7750") {
        Ok(it) if it.len() > 1 => {
            assert!(err("localhost:7750").contains("must resolve to exactly one address"));
        }
        _ => eprintln!("skipped: localhost resolves to one address here"),
    }
}
