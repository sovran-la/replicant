# R2 re-review: fix round F1 (loose units per file, rev 25)

Review date 2026-12-04. Loop run `loose-per-file-20261203`, round R2. This
is a bounded re-review of the fixes and the code they touch, not a fresh
full review. Prior reports: [R1-A](loose-per-file-r1a.md),
[R1-B](loose-per-file-r1b.md).

## Summary

F1 resolves every R1-A and R1-B finding in scope. Each behavior fix is
correct on the paths I traced, and each has a test that a targeted mutant
shows is load-bearing. Both rebuttals hold:
- **R1A-01:** the ancestor-lookup prune is correct and sub-quadratic.
  R1-A's single-pass cut really is wrong, and I reproduced that with a
  mutant.
- **R1B-05 / M20:** the lease check after the halves has no deterministic
  test seam. Home's `at_head` makes its removal observable only as a
  different `why` string.

I found no new correctness or safety problem in the F1 behavior changes.
Specifically, R1A-07's exactness check does not wedge units: a transient
mismatch settles on the next sync through adoption. I found one new minor
test gap (R2-01): the "paths not what was sent" stop reports the push
half's run, but no test asserts it. All gates are green.

## Scope and Evidence

- **Reviewed:** commit `9bcc871` ("Per-file sync: fixes from the first code
  review"), the range `fae185d..9bcc871`, i.e. `git diff fae185d 9bcc871`.
  - Base: `fae185d` (docs: rev 25 code review, round 1).
  - Head: `9bcc871`.
  - Every line reference below is to `9bcc871`.
- **Source state:** a detached worktree of `9bcc871` under the loop's
  scratch root, built with its own `CARGO_TARGET_DIR`.
  - No uncommitted inputs were reviewed.
  - The main checkout's working tree was not read, because another agent
    is editing it.
- **Contract:** `docs/loops/loose-per-file-20261203/brief.md` (D1-D6,
  Acceptance) and PLAN.md rev 25 "Loose units per file", plus the F1 PLAN
  text changes.
- **Order:**
  1. The brief, then the R1-A and R1-B findings.
  2. The full source diff, plus the code each fix touches:
     - `apply_unit.rs`, `apply_after.rs`, `apply_files.rs`,
       `apply_files_finish.rs`, `apply_files_stop.rs` and
       `apply_backup.rs`;
     - `select.rs`, `transfer.rs` and `transfer_run.rs`;
     - `diff_files.rs`, `apply_step.rs` and `apply_each.rs`;
     - `home_apply.rs` (`BeginPush`, `Settle`, `Interrupted`,
       `begin_push`, `clear_push_marker` and `at_head`);
     - `lease.rs` (`lose` and `check`), `manifest.rs` and
       `files_record.rs`.
  3. The fixer's `f1-report.md`, read only after my own assessment of each
     fix was recorded.
- **Excluded:** R1A-02 is being implemented separately under an owner
  ruling.

### Commands and results

| Command | Result |
|---|---|
| `cargo fmt --check` | exit 0 |
| `cargo clippy --all-targets -- -D warnings` | exit 0 |
| `cargo test --all-targets` (clean tree, after the probes were removed) | exit 0: lib 920 passed, 0 failed, 1 ignored; bin 0; `real_binary` 2 passed |
| `cargo test --lib a_hundred_thousand` | 1 passed, about 1.1 s in a debug build |

### Mutants (applied in the worktree, then restored with `git checkout`)

The filter was `plan:: native:: decide` for N3-N11. N1 and N2 ran with
`native::select`, and the R1 re-runs with `plan:: decide`.

| ID | Mutation | Result |
|---|---|---|
| N1 | the old quadratic prune in `select::desired` | **killed**: the bounded test timed out at 60.01 s |
| N2 | R1-A's single-pass cut | **killed**: `what_sorts_between_a_file_and_its_old_children_does_not_save_them` |
| N3 | `replaced_push` never fires (R1B-01) | **killed**: `a_whole_take_of_homes_copy_ends_the_push_halfs_marker_on_home` |
| N4 | `exact()` always keeps the hash (R1A-07) | **killed**: `a_home_edit_after_a_whole_push_was_verified_is_never_pushed_over` |
| N5 | the abort check in `Transfer::pull` removed (R1B-06) | **killed**: `a_pull_begun_after_the_abort_writes_nothing` |
| N6 | the pull half's backup no longer filtered by `taken` (R1B-04) | **killed**: `a_resume_that_takes_nothing_keeps_nothing` |
| N7 | `finish` errors propagate as `Failed` (R1B-02) | **killed** by 2 tests |
| N8 | M20, `watch.check()` at `apply_files_finish.rs:52` removed | survived, an accepted rebuttal (below) |
| N9 | `journaled: journaled` (drops `sent &&`) | survived, **equivalent**: every caller of `interrupted` passes at least one `Some` |
| N10 | the `missed` stop does not report the push half | **survived**, R2-01 |
| N11 | `replaces` only for pushes (the old marker order for a pull take) | **killed** |
| M26 (R1-A) | `per_file.rs:96` `false => false` | **killed** by 2 tests, as F1 claims |
| M10 (R1-A) | `apply_gate.rs:155` `if false && !open` | **killed**, as claimed |
| M21 (R1-A) | `settles = moves \|\| resumed` | **killed**, as claimed |
| M11b (R1-B) | a pulled path records `(h, l)` | **killed**, as claimed |

Totals: 15 run, 12 killed, 3 survived. Of the survivors, N8 is an accepted
rebuttal, N9 is equivalent and N10 is R2-01. All four of F1's mutant claims
that I re-ran reproduce.

### Probes (scratch test file in the worktree, removed afterwards)

- **`r2_probe_missed_reports_push_run`:**
  - Home edits `pushed.txt` at `Rehash`.
  - It asserts that the unit is `Interrupted`, that `runs[0]` is reported
    and that `runs[0]` holds `~ pushed.txt`.
  - It passes on `9bcc871` and fails under N10, which is R2-01.
- **`r2_probe_transient_file_after_whole_push`:**
  - During a whole push, home gains `transient.txt` at `Rehash`. The file
    is then deleted before the next sync.
  - Result: the baseline is `unresolved`/`unresolved`. The next plan is
    `Nothing { "both changed identically" }`, which adopts with real
    hashes.
  - Every later plan is `unchanged`.
  - So no wedge occurs (see R1A-07 below).

## Resolution table

| ID | Status | Evidence |
|---|---|---|
| R1A-01 (major) | **fixed** | `select.rs:30-47`: the ancestor-lookup prune; see the rebuttal verdict. N1 and N2 are killed. |
| R1A-03 | **fixed** | Two new tests: `per_file_tree_tests::homes_kind_change_against_a_leaf_addition_under_it_is_one_conflict` and `guards::homes_kind_change_never_deletes_a_file_only_the_leaf_has`. M26 is killed by both (re-run). |
| R1A-04 | **fixed** | `rows::a_lone_skip_is_still_shown_unresolved`. M21 is killed (re-run). |
| R1A-05 | **fixed** | In `rows::answers_that_name_no_file_conflict_block`, a valid skip plus a stale skip now block for the stale one, with the exact `why`. M10 is killed (re-run). |
| R1A-06 | **fixed** | `files_record_tests::alike_links_keep_each_sides_mode`, with 0o777 and 0o755 links. F1 claims M25 is killed; I did not re-run it. The test asserts each side's own entries and `exact`, which is exactly what `(h, h)` breaks. |
| R1A-07 | **fixed**, no new problem | See the behavior section below. N4 is killed. The whole-pull direction has no test hook; it shares the same `exact()` code. |
| R1A-08 | **fixed** | `diff_files.rs:141-146` builds the `xfer` only for adoptable or `PerFile` units. This is equivalent to the old flow, whose loop already `continue`d otherwise. `baselines` comes from the same store read (`plan/mod.rs:155`). |
| R1A-09 / R1B-07 | **fixed** | The children-first loop is deleted. I re-derived R1-A's equivalence: the loop only inserted `target.get(p)` where the source lacks `p`, which is the parent loop's fallback. The full suite passes. |
| R1A-10 | **fixed** | The PLAN rev 25 line now reads "Nothing home acts on changes … a 0.4.14 home only missing a per-file unit's report". |
| R1B-01 (major) | **fixed**, no new problem | See the behavior section below. N3 and N11 are killed. |
| R1B-02 | **fixed**, no new problem | See the behavior section below. N7 is killed. R2-01 is a test gap on one of its paths. |
| R1B-03 | **fixed** | `a_stopped_push_half_resumes_per_file` now asserts run-0 is `reported` and that a "push interrupted" line exists, which addresses the original vacuous assertion. The new `sent &&` guard is unreachable (N9 is equivalent). It is harmless and not a finding. |
| R1B-04 | **fixed** | `apply_files.rs:166`. This only changes resumes: a fresh run with nothing `taken` already had no backup (`:107-111`). N6 is killed. |
| R1B-05 | **fixed, except M20 (rebuttal accepted)** | M11b, M16, M17, M18, M21 and M27 have tests. I re-ran M11b (killed). The rest I checked by reading the tests: each asserts the specific difference R1-B named. |
| R1B-06 | **fixed**, no new problem | See the behavior section below. N5 is killed. |

**No R1-A or R1-B finding in scope remains unresolved.** R1A-02 is
excluded by owner ruling and was not assessed.

## Rebuttal verdicts

### R1A-01: an ancestor lookup instead of R1-A's single-pass cut. **Accepted.**

- **The single-pass cut is wrong.** In byte order `"a" < "a b" < "a-c" <
  "a.txt" < "a/x" < "a0"`, because space, `-` and `.` all sort below `/`.
  - The cut is reset by the sibling file `a b` before `a/x` is reached.
  - `a/x` then survives under the file `a`.
  - Mutant N2 makes the new ordering test fail on exactly that.
- **The new prune is correct.** It keeps `k` iff no proper ancestor
  (`rsplit_once('/')` repeatedly) is in the set of non-directory paths.
  - That is exactly the old `k == l || !is_within(k, l)` over every
    non-directory `l`.
  - Leaves nested under other leaves change nothing, because the outer
    leaf already removes their descendants.
- **It is sub-quadratic.** The cost is O(N · depth · log N) set lookups.
- **The bounded test is meaningful in the gate's configuration.**
  - It runs `decide_files`, both `desired` calls and both `half` calls on
    100k files in about 1 s (debug).
  - The quadratic version hits the 60 s bound (N1).
- **Caveat (context, not a finding):** in a release-mode test run the old
  algorithm would take about 20 s for this input (R1-A measured about
  6 s per call at 75k, release). It would pass the 60 s bound there. The
  project's gate is the debug `cargo test --all-targets`, so the test
  guards what is run.

### R1B-05 / M20: no test for the lease check after the halves. **Accepted.**

- **No deterministic seam.** `Watch::lose` (`lease.rs:34-40`) records the
  loss and then raises the abort. A loss while a half is carried is seen
  by `carry`'s own abort check (`transfer.rs:204-207`), so it surfaces as
  a stopped half, not at `finish`. The only window that reaches
  `apply_files_finish.rs:52` lies between the last half's return and that
  check, and there is no home call or hook in it. A test would need a
  test-only hook or a sleep.
- **The mutant is equivalent in effect.** With the check removed (N8), the
  next step is home's `Rehash`, which calls `at_head(lease, host)`
  (`home_apply.rs:98`).
  - If home ended the lease, it refuses, and R1B-02's wrap turns that
    into the same `Interrupted` with both markers kept. Only the `why`
    text differs.
  - If home still holds the lease at head (the leaf lost it only to a
    failed heartbeat), then `Rehash`, `Agree` and `Settle` are authorized
    by home's queue. No other entry can have run, so finishing is safe.
- The check is defense in depth. Keeping it and leaving it untested is
  reasonable. N8 survives the full filter, as expected.

## The behavior changes: new-problem analysis

### R1B-01: a whole take of home's copy ends home's push marker

Path: `apply_unit.rs:234-272`, then `apply_after.rs:90-114`, then home's
`BeginPush` / `Settle` (`home_apply.rs:81-91, 137-154, 190-243`).

- **Another host's marker cannot be cleared.**
  - `replaced_push` only fires when the plan snapshot holds a push marker
    with `rel == u.rel` and `host == me`.
  - `begin_push` refuses any covering marker that is another host's or
    not a push.
  - `clear_push_marker` refuses a marker whose host differs.
- **A different unit's marker cannot be cleared.** Both `begin_push`'s
  `own` and `clear_push_marker` address exactly `rel`.
- **Rollback is reported correctly.**
  - `BeginPush` reuses this host's marker and push, and only opens a new
    run (`open_run(.., own)`).
  - `Settle(Push, [])` then calls `record_run(.., [], true)`, which
    reports that empty run and finishes the push.
  - Run-0 keeps the push half's report: it was sent by `Interrupted` when
    the pull half was cut. The test asserts `runs[0].changes == ["~
    pushed.txt"]` and that every run is reported.
  - If run-0 was never reported (the leaf died without `Interrupted`),
    rollback warns about an unreported run. That is the existing,
    conservative whole-push behavior, not a misreport.
- **Settle without the pull's changes.** The whole pull's changes are no
  longer sent. Home ignores `changes` for a `Pull` settle anyway, so
  nothing is lost.
- **Failure ordering is safe.**
  - The leaf's per-file marker is now deleted only after `Settle`. If
    `BeginPush` or `Settle` fails after the baseline is written, the
    per-file marker stays.
  - The next sync resumes per file against the sidecar the whole take
    wrote. `own_push` fences it, nothing moves, and `Settle(Push)` clears
    home's marker.
  - If `Settle` fails after `BeginPush` succeeded, one extra empty run
    stays unreported until that resume. At worst rollback shows a
    conservative warning.
- **A pull-only per-file marker** (no home marker) gets `None` from
  `replaced_push` and an ordinary `Settle(Pull)`. The leaf marker is still
  deleted after it.

No new problem.

### R1B-02: errors after the halves become `Interrupted`

Path: `apply_files.rs:180-197` and `apply_files_finish.rs`.

- **The leaf marker is deleted only on `Ok(Done::Ran)`** (`:191-193`).
  Every error and every `Stopped` keeps both markers.
- **A baseline is written only after `Agree` succeeds**, as before. Two
  error cases come after it:
  - **Settle fails** after both baselines are written. The resume is per
    file because the per-file marker forces it (R0-03). The test now also
    asserts that run-0 is reported, and that the resume's run-1 is empty
    and reported.
  - **`put_with_files` fails** after home's `Agree`. Home holds the new
    baseline and the leaf the old one. The per-file resume against the
    old sidecar sees the moved paths as "the same now" on both sides.
    That is the same outcome as before F1, only labelled `Interrupted`
    instead of `Failed`.
- **The changed label has no other effect.** `apply_each.rs` stops the
  sync on both `Interrupted` and `Failed`. The outcome kind only changes
  the message and the journal.
- **A cosmetic side effect:** a "pull interrupted" line is journaled for a
  pull half that completed when, for example, `Settle` fails. The unit
  itself did stop, so that is accurate enough.

No new problem.

### R1A-07: whole-transfer exactness

Path: `apply_after.rs:135-156` and `apply_unit.rs:210-220`.

- **The same reader is used.** The verification read (`transfer.rs`
  `verify`, then `self.manifests`) and the reread (`target_manifest`) use
  the same function on the same side, with the same excludes, union and
  worktrees. A mismatch therefore needs a real change on disk.
- **Directory mtimes cannot cause it.** They are recorded as 0
  (`manifest.rs:100`), so a temporary or excluded file appearing and
  disappearing in a directory cannot flip it. Only an entry that appears,
  or a file whose size, mtime or mode changes, inside the rehash window
  can.
- **Mtime rounding cannot cause it either.** Both reads come from the same
  filesystem state through the same `mtime_ns`.
- **No systematic false positive.**
  - Many existing tests do a whole sync and then assert
    `Decision::Nothing { "unchanged" }` (`settled()`).
  - Every one of them would fail if whole transfers went `unresolved`
    spuriously, and all 920 pass.
- **No wedge.** Probe `r2_probe_transient_file_after_whole_push` makes the
  mismatch real and then removes it.
  - The next plan sees both hashes equal and adopts them ("both changed
    identically").
  - From then on the unit is `unchanged`.
  - When the sides really differ, the next sync is per file, which is the
    intended, correct decision, and it records an exact baseline once a
    quiet window passes.
- **Failure mode.** A failing reread (home's `Manifest`) is an `Err` after
  the transfer, which becomes `Failed` with the markers kept. That is the
  same as an `after()` failure before F1.

No new problem.

### R1B-06: the abort check in `Transfer::pull`

Path: `transfer_run.rs:148-154`.

- **Callers.** `Transfer::pull` is reached only through `carry`
  (`ops.apply` in `apply_unit.rs:165` and `ops.apply_half` in
  `apply_files.rs:154,172`).
- **Whole pulls.** `apply_unit` already refuses to start once the abort is
  raised (`:84, :113`). So the new check only matters for an abort raised
  after the marker is written.
  - Before F1, that pull's first phase ran and then stopped at its
    connections.
  - Now it writes nothing and returns `stopped` (`carry` sets
    `stopped: true` because the abort is raised). It then follows the
    existing `Interrupted` path with the leaf marker kept, which is a
    correct resume state.
- **P2 rule unaffected.** The "hangup after exit 0 still finishes" rule
  applies after a whole transfer, not before it.

No new problem.

### R1B-04 and R1A-08

Covered in the resolution table; no new problem in either.

## New findings

### R2-01: minor (test gap). The "not what was sent" stop's push-half report is untested

- **Where:**
  - code: `src/plan/apply_files_finish.rs:78`
    (`let push = h.fenced.then_some(&push_changes[..]);`);
  - test: `src/plan/apply_files_late_tests.rs`,
    `a_pushed_file_not_as_sent_stops_the_unit`.
- **Violates:** R1B-02's intent and R0-07: whenever the unit stops after
  the push half ran, home must be told what that half wrote, so rollback
  knows. F1 reports the push half on this path, but nothing checks it.
- **Reproduced:** mutant N10 drops the push half's report on the `missed`
  stop by passing `None`.
  - All 454 tests in `plan:: native:: decide` still pass.
  - Probe `r2_probe_missed_reports_push_run` (home edits `pushed.txt` at
    `Rehash`, then the probe asserts `runs[0].reported` and
    `runs[0].changes == ["~ pushed.txt"]`) passes on `9bcc871` and fails
    under N10.
- **Impact if the line regressed:** the push half's run stays unreported.
  A later rollback of that push would leave every file the half created
  on home and warn about an unreported run. That is the R1B-02 bug,
  reintroduced on one path.
- **Fix:** in `a_pushed_file_not_as_sent_stops_the_unit`, add
  `assert!(home.pushes().unwrap()[0].runs[0].reported)` and assert that
  run's changes are `["~ pushed.txt"]`. Optionally also assert a "push
  interrupted" journal line, as `an_error_after_both_halves_reports_the_push_half`
  does.

No other new findings.

## Checklist (bounded to the fixes)

1. **Panic and crash paths.** No issues found.
   - `select.rs`: `rsplit_once` on owned keys.
   - `apply_after.rs`: the new functions use no indexing.
   - `finish`: `take(5)` on `missed`.
2. **Concurrency.** No issues found.
   - All new home calls are under the lease (`BeginPush` and `Settle`
     through `at_head`).
   - The lease-loss handling was analysed in the M20 verdict.
3. **Resource management.** No issues found. R1B-04 stops the over-keeping
   in backups. No new long-lived state.
4. **Error handling.** No issues found.
   - Errors after the halves are now `Interrupted` and reported.
   - `replaced_push` failures keep a resumable state (above).
5. **Security.** Not applicable beyond the earlier review. No new input
   crosses a trust boundary, and there are no new dependencies or
   capabilities. The new requests are existing ones (`BeginPush`,
   `Settle`, `Manifest`).
6. **Semantic correctness.** No new issues; see the behavior section.
7. **Architecture.**
   - No issues found.
   - Moving the backup helpers to `apply_backup.rs` and the post-halves
     block to `apply_files_finish.rs` keeps every file under 300 lines,
     and `write_set_allowed.rs` was updated to match.
8. **Test quality.**
   - R2-01.
   - Otherwise the new tests assert specifics: exact runs, journal lines,
     marker counts, file contents and the exact `why`.
   - 12 of 15 mutants were killed. The three survivors are N8 (accepted
     rebuttal), N9 (equivalent) and N10 (R2-01).
9. **Code organization.** No issues found. The dead loop was removed.

## Severity Summary

- **Critical:** none.
- **Major:** none.
- **Minor:** R2-01 (`src/plan/apply_files_finish.rs:78`;
  `src/plan/apply_files_late_tests.rs`, `a_pushed_file_not_as_sent_stops_the_unit`).
- **Nit:** none.

No R1-A or R1-B finding in scope remains unresolved.

## What's Done Well

- The R1A-01 fix rejected a reviewer's suggested algorithm on evidence (the
  byte-order counterexample) and added the counterexample as a test, which
  kills the suggested version.
- R1B-01 reuses existing home requests. Adding a new run instead of
  rewriting old ones keeps every earlier run's report intact, and there is
  no wire change.
- R1B-02 wraps the whole post-halves block once, instead of adding a check
  at each `?`.
- The tests stop the sync at real points: `Rehash` and `Agree` hooks, a
  hook that raises the abort on `Manifest`, and connection cuts. They
  assert home's run records and journal lines, not just the outcome.
