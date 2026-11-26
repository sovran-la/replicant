//! [`bind_all`]'s errors that are never waited for, through the same seam
//! and fake clock as its parent.

use super::*;

#[test]
fn any_other_bind_error_fails_at_once_with_the_old_message() {
    for e in [libc::EADDRINUSE, libc::EACCES, libc::EINVAL] {
        let run = Run::new();
        let mut tries = 0;
        let err = run
            .bind(&[A], Duration::from_secs(120), |_, _| -> io::Result<()> {
                tries += 1;
                Err(io::Error::from_raw_os_error(e))
            })
            .err()
            .unwrap()
            .to_string();
        let want = format!(
            "config: could not bind {A}: {}",
            io::Error::from_raw_os_error(e)
        );
        assert_eq!(err, want);
        assert_eq!(tries, 1);
        assert_eq!(run.elapsed(), Duration::ZERO, "no wait for errno {e}");
        assert!(run.logs().is_empty());
    }
}

/// A hard error on a later address is not held back by a wait on an
/// earlier one: the first round tries every address before any sleep.
#[test]
fn a_hard_error_behind_a_missing_address_fails_in_the_first_round() {
    let run = Run::new();
    let err = run
        .bind(
            &[A, B],
            Duration::from_secs(120),
            |_, addr| -> io::Result<()> {
                if addr.to_string() == A {
                    Err(not_here())
                } else {
                    Err(io::Error::from_raw_os_error(libc::EADDRINUSE))
                }
            },
        )
        .err()
        .unwrap()
        .to_string();
    assert!(err.contains(&format!("could not bind {B}:")), "{err}");
    assert_eq!(run.elapsed(), Duration::ZERO);
}

/// `listen_wait_secs = 0`: no wait, no log, and the error is the bind's own,
/// as before the wait existed.
#[test]
fn a_zero_wait_fails_at_once_as_before() {
    let run = Run::new();
    let err = run
        .bind(&[A], Duration::ZERO, |_, _| -> io::Result<()> {
            Err(not_here())
        })
        .err()
        .unwrap()
        .to_string();
    assert_eq!(err, format!("config: could not bind {A}: {}", not_here()));
    assert_eq!(run.elapsed(), Duration::ZERO);
    assert!(run.logs().is_empty());
}
