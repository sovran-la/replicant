# Exit-gate review: home waits for its listen addresses at boot (0.4.14)

Prior review: [bind-retry-r1.md](bind-retry-r1.md)

## Summary

This branch makes home's daemon retry any `listen` bind that fails with `EADDRNOTAVAIL`, every 250 ms. One monotonic wait covers the whole list (`[daemon] listen_wait_secs`, default 120, where 0 means no wait). Every address must still bind, and every other error still fails at once with the old message. The retry policy sits behind a small seam in `src/daemon/remote_bind.rs`, and `Daemon::start` changes by one call.

This fresh, full review found **no correctness or safety issue and no new findings**. All gates pass. Both R1 findings are resolved: the R1-01 mutant is now caught, and only by the new test.

Verification limit: everything ran on macOS only. The Linux path, where the failure was seen, was checked by reading the code, not by running it.

## Scope and Evidence

- **Date:** 2026-11-26. This is the exit-gate review, fresh and full.
- **Range:** `33e1ce7f472a81ded078e2ac787550fdd4126c6d..6dd45078ed97adb930c4b599a8ad51662803798e` on branch `bsneed/bind-retry`. It has two commits:
  - `6ebd976fab3880f7dabc0a16b43b9259fb32e8c8`, "0.4.14: home waits for its listen addresses at boot"
  - `6dd45078ed97adb930c4b599a8ad51662803798e`, "Test a hard bind error that arrives mid-wait"
- **Reviewed head:** `6dd4507`. HEAD was at this commit throughout.
- **Uncommitted inputs:** none. The untracked `docs/loops/` and `docs/reviews/` were present beforehand and were not treated as candidate input. This report is the only file I wrote to the repo.
- **Contract:**
  - the owner-decided contract in the exit-gate brief;
  - `docs/PLAN.md`: the rev list, including rev 24, and the listen/addresses section at lines 409–470.
  - The repo has no `AGENTS.md` or `REVIEW.md`.
- **Independence:** I read the commit messages before the code, because `git log` prints them, and treated them as claims to check. I recorded my own findings before opening `bind-retry-r1.md`.
- **Files read:**
  - read in full: `remote_bind.rs`, `remote_bind_tests.rs`, `remote_bind_now_tests.rs`, `remote_bind_real_tests.rs`, `fleet_check.rs` and `daemon/mod.rs` (`Daemon::start` and around it);
  - the diffs of `remote.rs`, `fleet.rs`, `fleet_raw.rs`, `fleet_tests.rs`, `daemon_listen_tests.rs`, `tests/real_binary.rs`, `PLAN.md` and `Cargo.toml`;
  - `config/addresses.rs` (how `one` and `new` deduplicate);
  - the tail of `scripts/install-linux.sh` (the unit's start check);
  - `tls.rs::server_config`, which returns an `Arc`, so `config.clone()` per listener is cheap.
- **Isolation:**
  - The probes ran in a `git archive 6dd4507` export at `/tmp/loops/bind-retry-20261126/exit/src`, with `CARGO_TARGET_DIR=/tmp/loops/bind-retry-20261126/target`.
  - After each mutant I restored the file with `cp`, then ran `touch` and a `diff` against the saved original.
  - I deleted the export before writing this report. The shared target directory is still there.
  - `git status --short` on the main checkout is unchanged.
- **Toolchain:** `/Users/bsneed/.cargo/bin/cargo` on macOS (Darwin 24.6.0).

### Gate results (pristine export of 6dd4507)

| Command | Result |
|---|---|
| `cargo fmt --check` | exit 0 |
| `cargo build` | ok |
| `cargo test --all-targets` | exit 0. lib: 811 passed, 0 failed, 1 ignored (the existing `bench_pull_over_mtls_loopback`). bin: 0 tests. `tests/real_binary.rs`: 2 passed. |
| `cargo clippy --all-targets` | ok, 0 warnings |

The test log shows the new tests running by name, including:

- `now::a_hard_error_mid_wait_fails_at_once_with_the_old_message`
- `listen_tests::listen_wait_secs_zero_fails_an_absent_address_at_once`
- `fleet::tests::listen_wait_defaults_to_120_s_and_zero_is_no_wait`
- `real_binary::home_waits_for_an_absent_listen_address_then_exits_naming_it`

### Mutation probes (isolated copy only)

| ID | Mutation | Result |
|---|---|---|
| X1 (R1-01) | `remote_bind.rs:102` becomes `Err(e) if (not_here_yet(&e) \|\| waiting[i]) && !pace.wait.is_zero()` | **Caught.** Only `now::a_hard_error_mid_wait_fails_at_once_with_the_old_message` fails (panic at `remote_bind_now_tests.rs:98`); the other 19 bind tests pass. |
| X2 | `daemon/mod.rs` passes a fixed 120 s instead of `f.listen_wait` | **Caught.** `real_binary::home_waits_…` fails with "home did not exit" after 20 s. `listen_wait_secs_zero_fails_an_absent_address_at_once` also fails, after 120 s. No child process was left running: `pgrep` found none, and `Running`'s `Drop` kills the child. |
| X3 | the once-per-address log guard becomes `if true` | **Caught.** 5 seam tests fail, and so does `real_binary::home_waits_…` (its `matches(waiting).count() == 1` check). |

I did not repeat R1's other mutants. R1 ran 12 against `6ebd976`. Commit `6dd4507` touches only test files, so those results still hold for the production code.

### Other checks

- **Ephemeral ports:** some tests bind port 0, drop the listener, then bind again. Could two of those binds collide? I ran a probe that bound and dropped port 0 twice in a row, 20,000 times. It got 0 identical ports on macOS. Not flagged.
- **Attribution:** the commit messages carry no AI attribution (I grepped for co-authored, claude, generated and anthropic).
- **Versioning:** `Cargo.toml` and `Cargo.lock` move to 0.4.14 in the feature commit `6ebd976`, together with the PLAN.md rev 24 entry.

### Unverified

- **Linux was not run.** The errno 99 assertion (`cfg(target_os = "linux")`) and the TEST-NET premise on Linux were checked by reading the code only. On a Linux host with `net.ipv4.ip_nonlocal_bind=1`, the real tests would fail at their premise check (`absent_is_not_here`), loudly and by design.
- **The thistledown incident** is taken from the brief.

## Checklist Results

### 1. Panic & Crash Paths
No issues found. I checked:

- `MtlsListener::bind` calls `.remove(0)` on the result of a one-address `bind_all`. On `Ok` that result always has exactly one item.
- `pace.wait - elapsed` (`remote_bind.rs:134`) runs only after the `elapsed >= pace.wait` early return.
- `flatten()` runs only when every entry is `Some`.
- There is no `start + wait`, so a huge wait cannot overflow; `a_huge_wait_does_not_overflow` tests `u64::MAX`.
- `secs()` gives sensible output from `0` up to `u64::MAX`.
- `Addresses` cannot be empty.

### 2. Concurrency & Thread Safety
No issues found.

- **No other threads during the wait:** the wait runs on the start thread before any server thread is spawned.
- **Lock held during the wait:** this is intended, so a second daemon is refused. I checked that it does no harm:
  - `main.rs` installs no SIGTERM handler, only `SIGPIPE` set back to default. So `systemctl stop` during the wait ends the daemon at once.
  - The installer's `systemctl is-active` check sees a `Type=simple` unit as active during the wait.
- **CLI socket bound after the wait:** PLAN.md:467-469 documents this.

### 3. Resource Management
No issues found.

- Listeners that already bound are dropped on all three failure paths: a hard error in the first round, a hard error mid-wait, and the deadline. The drop counters in the seam tests (including the new test) and the real test's re-bind check cover these.
- No temp files or processes are created in production code.
- The `real_binary` child is reaped by `Running::drop`.

### 4. Error Handling & System Boundaries
No issues found.

- The deadline error names every missing address and the wait, and names the config key.
- The hard-error text is byte-identical to the pre-0.4.14 text, `could not bind {address}: {e}`. Tests assert it exactly, including the mid-wait case.
- The deadline message reports the configured wait. The real elapsed time is longer by at most one round of non-blocking binds, so the figure is accurate.
- No errors are swallowed.

### 5. Input Validation & Security
No issues found.

- `listen_wait_secs` is a `u64` under `deny_unknown_fields`. `fleet_tests.rs` checks that negatives, floats, strings, booleans and arrays are rejected, and that a misspelled key is rejected.
- No fallback address is possible: `bind_all` only ever binds the `SocketAddr` that `resolve` produced, and `resolve` still refuses the unspecified address and names with several addresses.
- No IP_FREEBIND, no new dependencies, no new capabilities.

### 6. Semantic Correctness
No issues found. Each contract item traced to the code and to a check that would catch a violation:

| Contract item | Implementation | Check |
|---|---|---|
| Raw errno 99/49, or the kind | `not_here_yet`, `remote_bind.rs:46-48` | `std_maps_…`, `addr_not_available_kind_without_an_errno_is_waited_for` |
| Retry every 250–500 ms | `RETRY_EVERY = 250 ms` | the sleep sequence in `the_last_sleep_stops_at_the_deadline` |
| Default 120 s; key named consistently and documented | `DEFAULT_LISTEN_WAIT_SECS`, `listen_wait_secs` (the `_secs` suffix matches `*_hours` and `*_days`); PLAN.md rev 24 and lines 454-469 (PLAN.md is where the other `[daemon]` keys are documented) | `listen_wait_defaults_to_120_s_and_zero_is_no_wait` |
| One deadline for the whole startup; every address must bind | one `start` at `:84`, one `elapsed` check | `elapsed == wait` in the seam tests for two addresses |
| Fail at the deadline naming each missing address and the wait; never hang | `:120-132` | seam and real tests; `real_binary` (exit status within 20 s) |
| Log once per address that it is waiting, and once when it binds after waiting | `waiting[i]` | exact log assertions; `real_binary` counts the line |
| Every other error fails at once, including mid-wait | the catch-all arm at `:111` | `any_other_bind_error_…`, `a_hard_error_behind_…`, `a_hard_error_mid_wait_…` (mutant X1), `an_address_in_use_fails_at_once` (elapsed measured) |
| Resolution errors are immediate | resolve-all-first, `remote.rs:138-141` | `a_bad_entry_fails_at_once_even_behind_an_absent_one` |
| Monotonic clock only | `Instant` | inspection |
| `tests/real_binary.rs` still passes | — | 2 passed |
| 0.4.14 with a PLAN.md rev entry, in the feature commit | `6ebd976` | inspection |

I also checked the claims in the commit messages against the code. All of them hold.

### 7. Architecture & Design
No issues found.

- The policy sits next to its listener, behind a seam that has only what the tests need: two `&dyn Fn`s, an `attempt` closure and a `log` sink.
- `MtlsListener::bind` is now used only by tests. It is `pub` in the library, so removing it would change the public API. Keeping it as a wrapper with no wait, under its own test, is reasonable.
- No Tokio, std only.

### 8. Test Quality
No issues found (the R1 findings are reconciled below).

- The fake clock makes the seam tests exact.
- The real-clock tests check their own premise and have one-sided timing bounds.
- The `real_binary` test covers the whole path from config key to exit status.
- The mutants were each caught by the test you would expect.
- Context: the real-clock tests could flake if another process took a freed ephemeral port between drop and re-bind. This pattern already exists in the repo, and my probe found no immediate port reuse on macOS. Not flagged.

### 9. Code Organization
No issues found.

- **File sizes** at `6dd4507`: `remote_bind.rs` 147 lines, `remote_bind_tests.rs` 259, `remote_bind_now_tests.rs` 108, `remote_bind_real_tests.rs` about 224, `fleet.rs` 294, `fleet_check.rs` 37. `daemon/mod.rs` is 305, down from 307 before the branch; the overage was already there.
- **The fleet checks move** into `fleet_check.rs` unchanged.
- **Conventions:** logs use the established `replicant: ` prefix through `eprintln!`.

## Severity Summary

- **Critical:** none
- **Major:** none
- **Minor:** none
- **Nit:** none

**Correctness or safety issues found: none.**

## Prior Finding Resolutions

**R1-01 (Minor: no test for a hard error after `EADDRNOTAVAIL` mid-wait): fixed.**

- `src/daemon/remote_bind_now_tests.rs:75` adds `a_hard_error_mid_wait_fails_at_once_with_the_old_message`. In it:
  - A binds and is held by a drop counter;
  - B returns `EADDRNOTAVAIL` twice, then `EADDRINUSE`.
- It asserts:
  - the exact old message;
  - `b_tries == 3`;
  - `elapsed == RETRY_EVERY * 2`;
  - the drop count is 1;
  - exactly one "waiting" log line.
- That is everything R1 asked for.
- In the isolated copy, mutant X1 makes this test fail and no other. Without the new test the mutant would survive, as R1 found.

**R1-02 (Nit: comment overclaims at `remote_bind_real_tests.rs` ~77): fixed.**

- Lines 77-80 now say the 5 s bound is a guard against a hang, not a check of one deadline.
- The comment credits the right checks: the message assertion (both absent addresses named in one error) and the seam test `every_address_that_never_appears_is_named_and_logged_once`.
- The assertion is unchanged, as R1 recommended.

**Unresolved prior findings: none.**

## What's Done Well

- The deadline is computed as `elapsed >= wait`, so no configured value can overflow `Instant`. The last sleep is clamped so the wait ends on its deadline. Both are pinned by exact tests.
- Every entry is resolved before the first bind, so a typo behind a missing address fails in milliseconds.
- The follow-up commit closes R1-01 with the narrowest test that does the job, and it carries the drop-counter release check over to the mid-wait path.
- The `real_binary` test proves the property that matters operationally: the daemon exits, never hangs, logs exactly once and never binds the CLI socket.
