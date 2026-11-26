# Review R1 — home waits for its listen addresses at boot (0.4.14)

## Summary

This commit makes home's daemon retry a `listen` bind that fails with
`EADDRNOTAVAIL`. It retries every 250 ms under one monotonic wait for the
whole list (`[daemon] listen_wait_secs`, default 120; 0 means no wait). Every
other error still fails at once, and every address must still bind. The
retry lives in a small seam (`src/daemon/remote_bind.rs`) with an injected
clock, sleep, bind and log. The daemon wiring changes by one line.

I found **no correctness or safety defects**. These all hold:

- the deadline math and the clamp on the last sleep;
- overflow handling for a huge `listen_wait_secs`;
- the waiting message is logged once per address;
- bound listeners are released on both failure paths;
- every entry is resolved before any wait.

The tests caught 10 of the 12 mutants I ran. Of the two that survived, one
is equivalent to the original code.

The one real gap is a missing test. Nothing checks that a *non*-`EADDRNOTAVAIL`
error on an address that is already waiting fails at once. A mutant that
keeps waiting through such an error passes the whole suite (R1-01, minor).
One test comment also claims more than its assertion proves (R1-02, nit).

Limit: everything ran on macOS only. Linux, where the failure was seen, was
not tested by running anything.

## Scope and Evidence

- **Review date:** 2026-11-26. This is the first, full review (R1).
- **Reviewed commit:**
  - head: `6ebd976fab3880f7dabc0a16b43b9259fb32e8c8` ("0.4.14: home waits for its listen addresses at boot")
  - base: `33e1ce7f472a81ded078e2ac787550fdd4126c6d`
  - range: `33e1ce7..6ebd976` (one commit), branch `bsneed/bind-retry`
- **Uncommitted inputs:** none reviewed. The checkout had one untracked
  directory, `docs/loops/`. It is not part of the candidate and I did not
  treat it as input. This report is the only file written to the repo.
- **Contract:** the owner-decided contract in the R1 brief, plus
  `docs/PLAN.md`: the rev list, and the "Addresses are routing, not trust
  (rev 15)" section (lines ~409–469). The repo has no `AGENTS.md` or
  `REVIEW.md`.
- **Independence:** I saw the commit message before reading the code
  (`git show --stat` prints it). I treated it as claims to check.
- **Files read in full:**
  - `src/daemon/remote_bind.rs` and its three test files: `remote_bind_tests.rs`, `remote_bind_now_tests.rs`, `remote_bind_real_tests.rs`
  - the diffs of `remote.rs` and `mod.rs`, and all of `Daemon::start`
  - `daemon_listen_tests.rs`: the new test and the tests around it
  - `tests/real_binary.rs`: the new test
  - `config/fleet.rs`, `fleet_check.rs`, `fleet_raw.rs`, and the `fleet_tests.rs` diff
  - `config/addresses.rs`, for the rule that the list is never empty
  - the `PLAN.md` diff
  - `scripts/install-linux.sh`: the systemd unit and its start check, to see how the wait interacts with boot
- **Isolation:**
  - Probes ran in a `git archive 6ebd976` export at `/tmp/loops/bind-retry-20261126/r1/`, built with `CARGO_TARGET_DIR=/tmp/loops/bind-retry-20261126/target`.
  - I deleted the export after the review.
  - The main checkout is unchanged: `git status --short` shows only `?? docs/loops/`.
- **Toolchain:** rustc 1.94.1 on macOS (Darwin 24.6.0).

### Commands and results (pristine export of 6ebd976)

| Command | Result |
|---|---|
| `cargo build` | ok |
| `cargo fmt --check` | ok (exit 0) |
| `cargo clippy --all-targets` | ok, 0 warnings |
| `cargo test --all-targets` (run 1, before any mutation) | lib 810 passed / 0 failed / 1 ignored (the existing `bench_pull_over_mtls_loopback`); bin 0; `real_binary` 2 passed |
| `cargo test --all-targets` (run 2, after mutations, on freshly extracted sources) | same: 810 / 0 / 1; `real_binary` 2 passed |
| `cargo test --lib -- bind listen_tests listen_wait` ×10 | 10/10 ok, 26 passed each |
| `cargo test --test real_binary` ×3 | 3/3 ok |

The log shows every new test running by name, including
`home_waits_for_an_absent_listen_address_then_exits_naming_it` in
`real_binary`.

**Harness incident:**

- My first ×10 repeat failed 10/10, in `one_ready_and_one_absent_fail_once_naming_only_the_absent_one`.
- The cause was my mutation script, not the candidate. It restored each file with `mv`, which put back the file's older mtime. Cargo then treated the last mutant's build as current; the failure text matched mutant m20 exactly.
- I extracted the sources again from `git archive`, checked them byte-for-byte against `6ebd976`, and touched them. After that, the repeats and the full suite passed as shown above.
- Each mutant wrote its file with a fresh mtime, so every mutant was rebuilt. After fixing the script I re-ran both surviving mutants and got the same results.

### Mutation probes (isolated copy only)

| ID | Mutation | Caught by |
|---|---|---|
| m01 | drop `&& !pace.wait.is_zero()` | `a_zero_wait_fails_at_once_as_before`, `bind_alone_does_not_wait` |
| m03 | log "waiting" on every retry | 4 seam tests |
| m05 | no clamp on the last sleep | `the_last_sleep_stops_at_the_deadline` |
| m13 | once an address is waiting, keep waiting on *any* error | **survived** (R1-01) |
| m14 | `mem::forget(bound)` on the hard-error path | `home_with_one_unbindable_listen_address_does_not_start` |
| m14b | `mem::forget(bound)` on the deadline path | the seam test's drop counter, and the real test's re-bind check |
| m15 | name only the first missing address | 2 tests |
| m16 | no "bound after waiting" log | 2 seam tests |
| m17 | match on `ErrorKind` only, not the raw errno | survived, but **equivalent**: std always maps raw 49/99 to `AddrNotAvailable`, and no `io::Error` with that errno can carry another kind. `std_maps_eaddrnotavail_…` pins the mapping. Not a defect. |
| m18 | match on the raw errno only | `addr_not_available_kind_without_an_errno_is_waited_for` |
| m19 | the daemon passes `Duration::ZERO` instead of `f.listen_wait` | `real_binary::home_waits_for_…` |
| m20 | the wiring waits for each address in turn | `one_ready_and_one_absent_…`, caught by its message assertion, not its timing (see R1-02) |

**Not run:** changing `elapsed >= pace.wait` to `>`. Under the fake clock,
the last `sleep(min(every, 0))` never moves time forward, so the seam tests
would loop forever instead of failing. I skipped it because of that hang
risk. Under the real clock the mutant behaves almost the same (one extra
round).

### Unverified

- **Linux:** not run. The failure was seen on Ubuntu. Errno 99, the
  `libc::EADDRNOTAVAIL` constant and the TEST-NET premise were checked only
  by reading the code, plus a `cfg(target_os = "linux")` assertion that did
  not run here.
- **Incident details:** the commit message's account of the thistledown
  failure (11-15, four attempts 3 s apart) matches the brief, but nothing in
  the repo confirms it.

## Checklist Results

### 1. Panic & Crash Paths

No issues found. I checked:

- `MtlsListener::bind`'s `.remove(0)` is safe: `bind_all` returns exactly one item on `Ok` for a one-address list.
- `pace.wait - elapsed` (`remote_bind.rs:134`) cannot underflow: when `elapsed >= pace.wait` the function returns first (`:120`).
- `bound.into_iter().flatten()` is reached only when every entry is `Some`.
- `Duration::from_secs` takes a `u64`, so it accepts any TOML integer.
- `secs()` works for `0`, `u64::MAX` and `i64::MAX`.
- Elapsed time uses `saturating_duration_since`.
- The code never computes `start + wait`, so `Instant` cannot overflow (`a_huge_wait_does_not_overflow`).
- `Addresses` cannot be empty (`addresses.rs:22-38`), so `bind_all` never returns zero listeners.

### 2. Concurrency & Thread Safety

No issues found.

- **No shared state:** the wait runs on the daemon's start thread before any server thread exists.
- **Lock held during the wait:** this is intended, so that a second daemon is refused. I checked that it causes no harm:
  - `main.rs` installs no SIGTERM handler, so `systemctl stop` during the wait kills the daemon at once.
  - The installer checks startup with `systemctl is-active`. A `Type=simple` unit reports active during the wait, so the installer does not misreport.
- **CLI socket bound after the wait:** the CLI reads home as "not running" for up to `listen_wait_secs`. PLAN.md:467-469 documents this, and nothing starts a daemon automatically, so this is not a problem.
- **Context, not a defect:**
  - Listeners that bind early sit in `listen()` with no accept thread until the wait ends.
  - A leaf that connects to one of them during the wait gets into the TCP backlog, then waits out its 10 s handshake timeout instead of being refused at once.
  - This only happens during the boot wait and is bounded by it. Std's bind call always listens too, so it is inherent to all-must-bind. I mention it so it is not a surprise.

### 3. Resource Management

No issues found.

- Listeners that already bound are dropped on both failure paths: the hard-error path (m14) and the deadline path (m14b). Rust drops `bound` on `return`.
- Collections are sized to the target list.
- Production code creates no temp files or processes.
- The `real_binary` test waits on its child through `Running` and `try_wait`, and reads stderr only after the child exits. The output is small, so the pipe cannot fill and block.

### 4. Error Handling & System Boundaries

No issues found.

- The deadline error names every missing address and the configured wait, and points at `[daemon] listen_wait_secs` and the likely cause.
- The hard-error message is byte-identical to the old `could not bind {address}: {e}`, as the seam and real tests check.
- "How long it waited" reports the configured wait. The real elapsed time is longer by at most one round of non-blocking binds, so the figure is accurate.
- Resolution and validation errors keep their old text (`resolve_refuses_what_it_always_refused`).
- No errors are swallowed.

### 5. Input Validation & Security

No issues found.

- `listen_wait_secs` is a `u64`. `fleet_tests.rs` checks that negatives, floats, strings, booleans and arrays are rejected with an error naming the key. `deny_unknown_fields` catches misspelled keys.
- Nothing falls back to `0.0.0.0` or any other address. `resolve` still refuses the unspecified address and names that resolve to several addresses, and the bind uses only the address the entry resolved to.
- No new capabilities: no new network use beyond the existing bind, no subprocesses, no environment reads, no file writes.
- No new dependencies. `Cargo.lock` changes only by the version bump, and `libc` was already a dependency.
- IP_FREEBIND is not used.

### 6. Semantic Correctness

No issues found. Each contract item traced to the code:

| Contract item | Where it is met |
|---|---|
| EADDRNOTAVAIL matched by raw errno and by kind | `remote_bind.rs:46-48` |
| Retry interval of 250–500 ms | `RETRY_EVERY` = 250 ms |
| Default 120 s, config key named consistently | `listen_wait_secs`, matching `rsync_timeout_secs` and the `*_hours` / `*_days` keys; documented in PLAN.md, which the README names as the config reference |
| One deadline for the whole list, from the first attempt | `start` at `:84`; one `elapsed` check at `:118-120`. Every address starts waiting in the first round, so per-address deadlines would come out the same anyway. |
| Every address must bind | met |
| An address that never appears fails at the deadline, by name | `:120-132` |
| Log once per address, and log when it binds after waiting | `waiting[i]`, at `:103-109` and `:94-99` |
| Every other error fails at once | `:111`, before any sleep. The first round tries every address, so a hard error behind a missing address is not delayed (`a_hard_error_behind_a_missing_address_fails_in_the_first_round`). |
| Monotonic clock | `Instant` only |
| `0` is no wait, with the old message and no log | the guard at `:102` |
| Everything resolved before any wait | `remote.rs:138-141` |

The doc comments, the PLAN.md rev 24 entry and the prose at lines 454-469
all match the code.

**Commit message:** every claim I checked is accurate. That includes
"resolved and checked before any wait", the seam ("the bind attempt, the
clock, the sleep and the log are injected"), and fleet.rs now at 294 lines.

### 7. Architecture & Design

No issues found.

- The retry policy sits next to the listener it serves, in `remote_bind.rs`. `Daemon::start` changes by one call.
- The seam is the least the tests need: two `&dyn Fn`s and a closure, no trait hierarchy.
- `MtlsListener::bind` stays as a thin wrapper with no wait. Production no longer calls it, but about 10 tests do, and its no-wait behaviour has its own test.
- Moving the fleet value checks into `fleet_check.rs` is a pure move (the function bodies are identical), done to stay under the ~300-line rule.
- Every new file is 266 lines or fewer. `mod.rs` is 305 lines, down from 307.

### 8. Test Quality

Two findings: R1-01 (minor) and R1-02 (nit), both below.

Apart from those, the tests are strong:

- The fake clock makes the seam tests exact. Elapsed time, the sleep sequence and the log lines are checked with `assert_eq!`.
- A drop counter proves that bound listeners are released.
- The real tests first check their own premise (`absent_is_not_here`).
- The `real_binary` test proves the whole path through the real binary: the config value reaches the bind, the daemon waits, logs exactly once, exits non-zero naming the address, and never binds the CLI socket.
- The timing assertions are one-sided and safe:
  - `took >= wait` holds by construction, because the test reads its clock before `bind_all` reads `start`.
  - The upper bounds are 10–20× the wait.
- The ×10 and ×3 repeat runs were stable.
- Some tests bind an ephemeral port, drop it, and bind it again (`one_ready_and_one_absent_…`, `every_listed_address_…`). In theory another process could take the port in between. The existing `home_with_one_unbindable_listen_address_does_not_start` does the same, so I did not flag it.

**R1-01 — Minor — missing test in `src/daemon/remote_bind_now_tests.rs` (the code at `src/daemon/remote_bind.rs:102-111` is correct)**

- **Requirement:** "Every other bind error … fails immediately with no wait." The brief also asks what happens when one address hard-fails mid-wait after others have bound.
- **Gap:**
  - Every hard-error test fails on the first attempt. No test has an address that returns `EADDRNOTAVAIL` first and a different error later.
  - Mutant m13 changes the match to `Err(e) if (not_here_yet(&e) || waiting[i]) && …`, so it keeps waiting through any error once an address is waiting. It passes all 811 tests.
- **Realistic regression:**
  - The Tailscale interface comes up, but another process already holds `100.x:7750`.
  - The mutant would sit out the rest of the wait, then report "not on this machine … did its address change?". That is the wrong diagnosis, and up to 120 s late.
- **Fix:** add a seam test. Address A returns `Ok(Held(..))`. Address B returns `not_here()` twice, then `EADDRINUSE`. Assert:
  - the error equals `config: could not bind {B}: {the EADDRINUSE error}`;
  - `run.elapsed() == RETRY_EVERY * 2`;
  - the drop counter is 1 (A is released on the mid-wait hard-error path);
  - `run.logs()` is exactly the one "waiting" line for B.

**R1-02 — Nit — `src/daemon/remote_bind_real_tests.rs:77-78`**

- **Problem:**
  - The comment "Two absent addresses, one deadline: well under two" sits on the assertion `took < 5 s`, with a 0.5 s wait.
  - A 5 s bound cannot tell one deadline (0.5 s) from two (1 s).
  - Mutant m20, which waits for each address in turn, was caught only by the message assertion a few lines above.
- **Impact:**
  - A reader may trust the timing line for a property it does not check.
  - If the message assertion were loosened later, nothing at the real-wiring level would check "one deadline". The seam test `every_address_that_never_appears_…` would still check it exactly.
- **Fix:**
  - Reword the comment so it credits the message assertion (both absent addresses named in one error) and the seam test.
  - Keep the 5 s bound as a guard against a hang.
  - I do not recommend tightening the bound toward 2× the wait; that would make the test flaky under load.

### 9. Code Organization

No issues found.

- **File sizes:** every file is under ~300 lines except `mod.rs`. It is 305 lines, down from 307 before this commit.
- **`bind_all`:** about 60 lines including comments, but it is one loop with three match arms and reads straight through. Splitting it would scatter the deadline logic.
- **Leftovers:** no dead code, no TODOs, no commented-out blocks.
- **Conventions:** log lines use the established `replicant: ` prefix through `eprintln!`, as `spawn_reaper` does. The tests moved into a `now` submodule keep each test file under 300 lines.
- **Release practice is followed:**
  - The feature commit sets 0.4.14 in `Cargo.toml` and `Cargo.lock`, and adds a PLAN.md rev 24 entry.
  - It is a patch bump for a compatible change. The new key is optional, and the 120 s default only changes a path that used to fail outright.

## Severity Summary

- **Critical:** none
- **Major:** none
- **Minor:** R1-01, a hard error during the wait is untested (`src/daemon/remote_bind_now_tests.rs`; behaviour at `src/daemon/remote_bind.rs:102-111`)
- **Nit:** R1-02, a timing comment claims more than its assertion checks (`src/daemon/remote_bind_real_tests.rs:77-78`)

## Prior Finding Resolutions

Not applicable: this is the first review.

## What's Done Well

- The deadline is checked as `elapsed >= wait`, never as `start + wait`, so even an absurd `listen_wait_secs` cannot overflow `Instant`. A test pins this.
- The last sleep is clamped to the time left, so the wait ends on the deadline rather than up to 250 ms past it. A test checks the exact sleep sequence.
- Every entry is resolved and checked before the first bind. A typo behind a missing address is reported in milliseconds, not after 120 s.
- The fake clock makes the seam tests exact and free (no real sleeps). The tests that use the real clock are few and short, and their timing bounds are one-sided.
- The drop counter turns "released on failure" into a checked property rather than an assumption.
- The real tests check their own premise. On a machine where TEST-NET happens to bind, they fail with a clear message instead of passing or failing confusingly.
- The `real_binary` test covers the whole path: config key → bind → stderr → exit status → CLI socket never created.
