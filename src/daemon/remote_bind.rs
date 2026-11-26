//! Binding home's `[daemon] listen` list, waiting for addresses not yet here.
//!
//! At boot the daemon can start before the network has handed this machine
//! its addresses (a DHCP lease, Tailscale's interface), and a bind to an
//! address no interface holds fails with `EADDRNOTAVAIL`. That one error is
//! retried, every [`RETRY_EVERY`], until `[daemon] listen_wait_secs` has
//! passed; one wait covers the whole list, and every address must still bind.
//! Anything else (in use, permission, an address that does not resolve, the
//! unspecified address) fails at once, as it always did, and so does every
//! entry's resolution: the list is resolved and checked before any waiting,
//! so a bad later entry is reported now rather than after the wait on an
//! earlier one. Never another address in its place, never `0.0.0.0`.

use crate::{Error, Result};
use std::io;
use std::net::{SocketAddr, ToSocketAddrs};
use std::time::{Duration, Instant};

/// How often an address that is not here yet is tried again.
pub const RETRY_EVERY: Duration = Duration::from_millis(250);

/// `address` resolved to the one specific address it must name: a listener
/// that answers on every interface is a reach nobody chose.
pub fn resolve(address: &str) -> Result<SocketAddr> {
    let resolved: Vec<SocketAddr> = address
        .to_socket_addrs()
        .map_err(|e| Error::Config(format!("[daemon] listen = {address:?}: {e}")))?
        .collect();
    match resolved.as_slice() {
        [one] if one.ip().is_unspecified() => Err(Error::Config(format!(
            "[daemon] listen = {address:?} would answer on every interface; name this \
             machine's tailnet address instead"
        ))),
        [one] => Ok(*one),
        _ => Err(Error::Config(format!(
            "[daemon] listen = {address:?} must resolve to exactly one address"
        ))),
    }
}

/// The one error worth waiting out: no interface holds this address yet.
/// Rust's std decodes `EADDRNOTAVAIL` (99 on Linux, 49 on macOS) as
/// [`io::ErrorKind::AddrNotAvailable`] and `EADDRINUSE` as `AddrInUse`, which
/// is not waited for; both the raw errno and the kind are checked, so neither
/// a std remapping nor a synthesized error slips past.
pub fn not_here_yet(e: &io::Error) -> bool {
    e.raw_os_error() == Some(libc::EADDRNOTAVAIL) || e.kind() == io::ErrorKind::AddrNotAvailable
}

/// How long to wait, how often to try, and the clock both are measured on.
/// `now` and `sleep` are the real ones in the daemon ([`Pace::real`]); tests
/// drive a clock of their own.
pub struct Pace<'a> {
    /// The whole list's wait, from the first attempt. Zero is no wait.
    pub wait: Duration,
    pub every: Duration,
    pub now: &'a dyn Fn() -> Instant,
    pub sleep: &'a dyn Fn(Duration),
}

impl Pace<'static> {
    pub fn real(wait: Duration) -> Self {
        Self {
            wait,
            every: RETRY_EVERY,
            now: &Instant::now,
            sleep: &std::thread::sleep,
        }
    }
}

/// Bind every `(address, resolved)` with `attempt`, in order, or none.
///
/// An address that is not here yet is logged once, as `log` gets it, when the
/// wait for it starts, and once more if it binds after all. When the wait
/// runs out the error names every address still missing and how long it
/// waited. Whatever already bound is dropped with the error.
pub fn bind_all<T>(
    targets: &[(String, SocketAddr)],
    pace: &Pace<'_>,
    mut attempt: impl FnMut(SocketAddr) -> io::Result<T>,
    log: &mut dyn FnMut(&str),
) -> Result<Vec<T>> {
    let start = (pace.now)();
    let mut bound: Vec<Option<T>> = targets.iter().map(|_| None).collect();
    let mut waiting = vec![false; targets.len()];
    loop {
        for (i, (address, addr)) in targets.iter().enumerate() {
            if bound[i].is_some() {
                continue;
            }
            match attempt(*addr) {
                Ok(t) => {
                    if waiting[i] {
                        log(&format!(
                            "{address} is here now; bound it after {}",
                            secs((pace.now)().saturating_duration_since(start))
                        ));
                    }
                    bound[i] = Some(t);
                }
                Err(e) if not_here_yet(&e) && !pace.wait.is_zero() => {
                    if !waiting[i] {
                        waiting[i] = true;
                        log(&format!(
                            "{address} is not on this machine yet; waiting up to {} for it",
                            secs(pace.wait)
                        ));
                    }
                }
                Err(e) => return Err(Error::Config(format!("could not bind {address}: {e}"))),
            }
        }
        if bound.iter().all(Option::is_some) {
            return Ok(bound.into_iter().flatten().collect());
        }
        // Elapsed against the wait, never `start + wait`: any configured
        // wait is representable, however long.
        let elapsed = (pace.now)().saturating_duration_since(start);
        if elapsed >= pace.wait {
            let missing: Vec<&str> = targets
                .iter()
                .zip(&bound)
                .filter(|(_, b)| b.is_none())
                .map(|((a, _), _)| a.as_str())
                .collect();
            return Err(Error::Config(format!(
                "could not bind {}: not on this machine after waiting {} \
                 ([daemon] listen_wait_secs); is the interface up, or did its address change?",
                missing.join(", "),
                secs(pace.wait)
            )));
        }
        (pace.sleep)(pace.every.min(pace.wait - elapsed));
    }
}

/// A duration as people read one in a log: `120 s`, `0.25 s`, `1.5 s`.
fn secs(d: Duration) -> String {
    let s = format!("{:.2}", d.as_secs_f64());
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{s} s")
}

#[cfg(test)]
#[path = "remote_bind_tests.rs"]
mod tests;
