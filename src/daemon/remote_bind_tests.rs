//! [`bind_all`] through its seam: a scripted bind and a clock of the test's
//! own, so every wait is exact and costs no real time. The real binds are in
//! `remote_bind_real_tests.rs`.

use super::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

fn not_here() -> io::Error {
    io::Error::from_raw_os_error(libc::EADDRNOTAVAIL)
}

fn target(a: &str) -> (String, SocketAddr) {
    (a.to_string(), a.parse().unwrap())
}

const A: &str = "192.0.2.10:7750";
const B: &str = "192.0.2.11:7750";

/// A fake clock: `sleep` moves it, nothing else does.
struct Run {
    t0: Instant,
    clock: Cell<Instant>,
    sleeps: RefCell<Vec<Duration>>,
    logs: RefCell<Vec<String>>,
}

impl Run {
    fn new() -> Self {
        let t0 = Instant::now();
        Self {
            t0,
            clock: Cell::new(t0),
            sleeps: RefCell::new(Vec::new()),
            logs: RefCell::new(Vec::new()),
        }
    }

    fn elapsed(&self) -> Duration {
        self.clock.get() - self.t0
    }

    /// `bind_all` over `targets` with `attempt`, waiting `wait` at most.
    fn bind<T>(
        &self,
        targets: &[&str],
        wait: Duration,
        mut attempt: impl FnMut(&Self, SocketAddr) -> io::Result<T>,
    ) -> Result<Vec<T>> {
        let now = || self.clock.get();
        let sleep = |d: Duration| {
            self.sleeps.borrow_mut().push(d);
            self.clock.set(self.clock.get() + d);
        };
        let pace = Pace {
            wait,
            every: RETRY_EVERY,
            now: &now,
            sleep: &sleep,
        };
        let targets: Vec<_> = targets.iter().map(|a| target(a)).collect();
        let mut log = |m: &str| self.logs.borrow_mut().push(m.to_string());
        bind_all(&targets, &pace, |addr| attempt(self, addr), &mut log)
    }

    fn logs(&self) -> Vec<String> {
        self.logs.borrow().clone()
    }
}

#[test]
fn eaddrnotavail_n_times_then_bound() {
    let run = Run::new();
    let mut tries = 0;
    let got = run
        .bind(&[A], Duration::from_secs(120), |_, addr| {
            tries += 1;
            if tries <= 5 {
                Err(not_here())
            } else {
                Ok(addr)
            }
        })
        .unwrap();
    assert_eq!(got, vec![A.parse::<SocketAddr>().unwrap()]);
    assert_eq!(tries, 6);
    assert_eq!(run.elapsed(), RETRY_EVERY * 5);
    assert_eq!(
        run.logs(),
        vec![
            format!("{A} is not on this machine yet; waiting up to 120 s for it"),
            format!("{A} is here now; bound it after 1.25 s"),
        ]
    );
}

/// The kind alone is enough, for an error that carries no errno.
#[test]
fn addr_not_available_kind_without_an_errno_is_waited_for() {
    let run = Run::new();
    let mut tries = 0;
    run.bind(&[A], Duration::from_secs(1), |_, _| {
        tries += 1;
        if tries == 1 {
            Err(io::Error::from(io::ErrorKind::AddrNotAvailable))
        } else {
            Ok(())
        }
    })
    .unwrap();
    assert_eq!(tries, 2);
}

#[test]
fn one_ready_and_one_that_appears_mid_wait_are_both_bound() {
    let run = Run::new();
    let mut a_tries = 0;
    let got = run
        .bind(&[A, B], Duration::from_secs(120), |run, addr| {
            if addr.to_string() == A {
                a_tries += 1;
                return Ok(addr);
            }
            if run.elapsed() < Duration::from_secs(3) {
                Err(not_here())
            } else {
                Ok(addr)
            }
        })
        .unwrap();
    assert_eq!(got.len(), 2);
    assert_eq!(got[0].to_string(), A, "listen order is kept");
    assert_eq!(got[1].to_string(), B);
    assert_eq!(a_tries, 1, "a bound address is not bound again");
    assert_eq!(run.elapsed(), Duration::from_secs(3));
    assert_eq!(
        run.logs(),
        vec![
            format!("{B} is not on this machine yet; waiting up to 120 s for it"),
            format!("{B} is here now; bound it after 3 s"),
        ]
    );
}

/// Drop-counted, to see a bound address released when the start fails.
struct Held(Rc<Cell<u32>>);

impl Drop for Held {
    fn drop(&mut self) {
        self.0.set(self.0.get() + 1);
    }
}

#[test]
fn one_that_never_appears_fails_at_the_deadline_naming_only_it() {
    let run = Run::new();
    let dropped = Rc::new(Cell::new(0));
    let wait = Duration::from_secs(120);
    let err = run
        .bind(&[A, B], wait, |_, addr| {
            if addr.to_string() == A {
                Ok(Held(dropped.clone()))
            } else {
                Err(not_here())
            }
        })
        .err()
        .unwrap()
        .to_string();
    assert_eq!(
        err,
        format!(
            "config: could not bind {B}: not on this machine after waiting 120 s ([daemon] \
             listen_wait_secs); is the interface up, or did its address change?"
        )
    );
    assert!(!err.contains(A), "{err}");
    // One deadline, not one per address: exactly the wait, never past it.
    assert_eq!(run.elapsed(), wait);
    assert_eq!(dropped.get(), 1, "what did bind is released with the error");
    assert_eq!(
        run.logs(),
        vec![format!(
            "{B} is not on this machine yet; waiting up to 120 s for it"
        )]
    );
}

#[test]
fn every_address_that_never_appears_is_named_and_logged_once() {
    let run = Run::new();
    let wait = Duration::from_secs(10);
    let mut tries = 0;
    let err = run
        .bind(&[A, B], wait, |_, _| -> io::Result<()> {
            tries += 1;
            Err(not_here())
        })
        .err()
        .unwrap()
        .to_string();
    assert!(
        err.contains(&format!(
            "could not bind {A}, {B}: not on this machine after waiting 10 s"
        )),
        "{err}"
    );
    assert_eq!(run.elapsed(), wait);
    // 40 sleeps of 250 ms, 41 rounds of two attempts, two log lines.
    assert_eq!(run.sleeps.borrow().len(), 40);
    assert_eq!(tries, 82);
    let logs = run.logs();
    assert_eq!(logs.len(), 2, "{logs:?}");
    assert!(logs[0].starts_with(A) && logs[1].starts_with(B), "{logs:?}");
}

/// The last sleep is cut to what is left, so the wait ends on time.
#[test]
fn the_last_sleep_stops_at_the_deadline() {
    let run = Run::new();
    let err = run.bind(&[A], Duration::from_millis(600), |_, _| -> io::Result<()> {
        Err(not_here())
    });
    assert!(err.is_err());
    assert_eq!(
        *run.sleeps.borrow(),
        vec![RETRY_EVERY, RETRY_EVERY, Duration::from_millis(100)]
    );
    assert!(
        run.logs()[0].contains("waiting up to 0.6 s"),
        "{:?}",
        run.logs()
    );
}

/// A wait no `Instant` can be offset by is still a wait, not a panic.
#[test]
fn a_huge_wait_does_not_overflow() {
    let run = Run::new();
    let mut tries = 0;
    run.bind(&[A], Duration::from_secs(u64::MAX), |_, _| {
        tries += 1;
        if tries < 3 { Err(not_here()) } else { Ok(()) }
    })
    .unwrap();
    assert_eq!(tries, 3);
}

#[test]
fn durations_read_as_seconds() {
    assert_eq!(secs(Duration::from_secs(120)), "120 s");
    assert_eq!(secs(Duration::from_secs(100)), "100 s");
    assert_eq!(secs(Duration::from_millis(250)), "0.25 s");
    assert_eq!(secs(Duration::from_millis(1500)), "1.5 s");
    assert_eq!(secs(Duration::ZERO), "0 s");
}

#[path = "remote_bind_now_tests.rs"]
mod now;
