# Exit-gate review, part B: applying a two-direction loose unit (rev 25, 0.4.15)

Review date: 2026-12-04. Loop run `loose-per-file-20261203`, exit gate part B
(part A reviewed separately).

## Summary

The change decides a loose unit per file and applies it in two halves: a
push onto home, then a pull onto this leaf, each under its own marker. It
then reads both sides again and records a baseline whose hashes stand only
if every recorded entry matches that re-read. Part B covers the apply path,
markers and resume, backups, the exactness rule and the crash points. The
design holds up under adversarial reading, and the guards are well tested:
30 of 32 targeted mutants were killed, nearly all of them by a test named
for the guard they attacked.

**EXB-01 (minor)** is one new correctness issue. Take home's copy of a unit
whole while a per-file sync of it is still open, and the leaf's copies go
into a backup run the open marker does not name. A resume then does not
reuse that run, no report points to it, and the 14-day sweep may delete it.
Two mutants survived. Each exposes an untested data-safety guard, and a
probe showed each one is not equivalent to the original (EXB-02, EXB-03).
There is also one nit (EXB-04).

**New correctness or safety issues: yes.** EXB-01, minor: a backup run is
not named by the marker, so nobody can find it and the sweep can remove it.
Nothing is lost at once.

## Scope and Evidence

- **Reviewed:** `6ef41d0..d5b0276` on `bsneed/loose-per-file`.
  - Base `6ef41d0` (as briefed). Head
    `d5b0276705808341f06c797554865e260db8558c` ("Per-file sync: answers and
    the same bytes carry through the sync").
  - Reviewed frozen, in a detached worktree at `d5b0276`. It was clean at
    the start and after every probe and mutant.
- **Uncommitted inputs:** none. The main checkout had two untracked loop
  bookkeeping files (`docs/loops/loose-per-file-20261203/journal.md` and
  `state.md`), which were not review input.
- **Contract:**
  - `docs/loops/loose-per-file-20261203/brief.md`, especially D5.
  - The owner ruling of 2026-12-03 on comparing content.
  - `docs/PLAN.md`: the rev 25 line and "Loose units per file (rev 25)".
  - The repo has no `AGENTS.md` or `REVIEW.md`.
- **Independence:** findings were formed from the brief, PLAN.md and the
  diff before opening `docs/reviews/loose-per-file-*` or `f*-report.md`.
  Those were consulted afterwards, only to check for regressions and
  duplicates. EXB-01 to EXB-04 were not raised in R0, R1-A, R1-B, R2 or R3.
- **Files read, in full or in their changed parts:**
  - `src/plan/`: `apply_files.rs`, `apply_files_finish.rs`,
    `apply_files_stop.rs`, `files_record.rs`, `apply.rs`, `apply_each.rs`,
    `apply_unit.rs`, `apply_after.rs`, `apply_backup.rs`, `apply_step.rs`,
    `apply_gate.rs`, `xfer.rs`, `diff_files.rs`, `diff_xfer.rs`,
    `diff_same.rs`, and the guardrail part of `diff.rs`.
  - `src/native/`: `transfer.rs`, `transfer_run.rs`, `transfer_done.rs`,
    `backup.rs`, `select.rs`, and the receiver (`receive.rs`, guard, tree,
    file).
  - `src/daemon/`: `home_apply.rs`, `home_data.rs`.
  - Also `src/marker.rs`, `src/baseline.rs`, `src/baseline_files.rs`,
    `src/decide.rs`, `src/decide/{decision,rollback,resolve,unserved}.rs`,
    `src/write_set_*.rs` and `src/guard.rs`.
  - The per-file apply tests: `apply_files_*_tests.rs`,
    `files_record_tests.rs`, `apply_exact_tests.rs`.

### Commands and results

All commands ran in the worktree with `CARGO_TARGET_DIR=…/target-exb` and
`/Users/bsneed/.cargo/bin/cargo`.

| Command | Result |
|---|---|
| `cargo fmt --check` | exit 0 |
| `cargo clippy --all-targets -- -D warnings` | exit 0, no warnings |
| `cargo build` | exit 0 |
| `cargo test --all-targets` | exit 0. Library: 951 passed, 0 failed, 1 ignored (114.6 s). The two other targets: 0 and 2 passed. |

### Mutants

Each mutant was applied in the worktree, run with
`cargo test --lib -- --skip limits_tests` (M01 ran the full suite), then
restored with `git checkout`.

| ID | Mutation (at `d5b0276`) | Result | Killed by |
|---|---|---|---|
| M01 | No leaf backup for taken files (`apply_files.rs:167`) | killed | `rows::taking_homes_copy…`, `backups::…` |
| M02 | Skip the leaf's per-file marker (`apply_files.rs:125`) | killed | 11 resume, report and late tests; `write_set_tests` |
| M03a | The fence ignores this host's own push marker (`:132`) | killed | resume and report tests |
| M03b | Always fence the unit on home | killed | `a_stopped_pull_only_unit_leaves_no_marker_on_home` |
| M04 | `Settle.changes` includes the pull half (`finish.rs:146`) | killed | `rolling_back_a_two_way_push_leaves_the_pull_halfs_sources` |
| M05 | Skip the exactness rule, per file (`finish.rs:89`) | killed | 8 tests |
| M06 | Skip the exactness rule, whole transfer (`apply_after.rs:147`) | killed | `a_home_edit_after_a_whole_push_was_verified_is_never_pushed_over` |
| M07 | Ignore "not what was sent" (`finish.rs:78`) | killed | `a_pushed_file_not_as_sent_stops_the_unit` |
| M08 | No push journal when the unit stops (`stop.rs:34`) | killed | 7 tests |
| M09 | A failed pull half does not report the push half (`apply_files.rs:179`) | killed | resume and report tests |
| M10 | No guardrail 6 per file (`diff_files.rs:216`) | killed | `guardrail_6_holds_the_resumed_pull_half` |
| **M11** | A whole take deletes the per-file marker before `Settle` (`apply_unit.rs:237`) | **survived** | none (**EXB-02**) |
| M12 | No `replaced_push` (`apply_unit.rs:253`) | killed | `a_whole_take_of_homes_copy_ends_the_push_halfs_marker_on_home` |
| **M13** | `landed(None, any)` is true (`files_record.rs:56`) | **survived** | none (**EXB-03**) |
| M14 | Same-bytes pairs recorded as read now (`files_record.rs:114`) | killed | `an_edit_after_the_comparison_is_never_lost` |
| M15 | `keep_only` keeps nothing (`backup.rs` `keeps`) | killed | 3 backup tests |
| M16b | No abort check before the pull (`transfer_run.rs:152`) | killed | `a_pull_begun_after_the_abort_writes_nothing` |
| M17 | Skip `as_planned` (`apply_files.rs:99`) | killed | `a_half_that_changed_since_the_plan_writes_nothing`, `a_comparison_gone_stale…` |
| M18 | A resume does not reuse the backup run (`:108`) | killed | `a_stopped_pull_only_unit_leaves_no_marker_on_home` |
| M19 | No per-file resume (`decide.rs:113`) | killed | 12 tests |
| M22 | A fenced unit's `Settle` is sent as a pull (`finish.rs:141`) | killed | 20 tests |
| M23 | A resume restarts `started_at` (`apply_files.rs:119`) | killed | `a_second_interruption_keeps_the_first_start` |
| M25 | `desired` keeps no parent directories (`select.rs:58`) | killed | 3 tests |
| M26 | `keep_only` empty, so everything is kept | killed | 2 backup tests |
| M27 | A replacing take leaks the leaf marker (`apply_unit.rs:270`) | killed | 2 behaviour tests; `write_set` |
| M28 | Manifests read before the rehash (R0-01, `finish.rs:57-59`) | killed | 4 tests |
| M29 | Pull half before push half (`apply_files.rs:154-174`) | killed | 3 resume and report tests |
| M30 | `taken_home` ignores the answers (`diff_files.rs:61`) | killed | 5 tests |
| M31 | `held` ignores the leaf's entry (`diff_same.rs:68`) | killed | 2 tests |
| M32 | A whole transfer does not drop sidecars (`baseline.rs:55`) | killed | `baseline_files` test |
| M33 | `Remove` keeps the sidecars (`baseline.rs:61`) | killed | 2 tests, including the F5 `Remove` test |

M16's first regex did not compile; it was rewritten as M16b and run again.
Every other mutant applied as intended.

### Probes

Scratch tests in the worktree, removed afterwards.

- **P1 (EXB-01):** reproduced; see EXB-01.
- **P2 (M11):** passes on the original. Under M11 the next plan is
  `Resume { direction: Push }`, with no leaf marker and home's push marker
  kept.
- **P3 (M13):** on the original the unit stops `Interrupted` ("after the
  transfer 1 paths are not what was sent: pushed.txt"). Under M13 it ends
  `Done`, and the next plan is `Nothing { why: "unchanged" }` while home
  holds `pushed.txt` and the leaf does not.

### Flaky test (not caused by this change)

`daemon::remote::bind_real_tests::one_ready_and_one_absent_fail_once_naming_only_the_absent_one`
failed during three unrelated mutants (M04, M07, M12) with `AddrInUse (os
error 48)`. That was while the part-A reviewer ran a suite on the same
machine. It passed in the clean gate run and in 6 of 6 runs on its own, and
`src/daemon/remote*` is untouched by this diff. The likely cause is two
concurrent suites binding one fixed port. It was left out of the mutation
verdicts.

### Not verified

- A real two-host run over mTLS between daemons. Everything ran in-process.
- Real power-loss crashes. The crash points were analysed from the write
  order (see "Checked and sound"), not injected. Only failures of `Settle`,
  `Agree` and `Rehash`, and cut data connections, were injected, by the
  existing tests and the probes.
- I could not use the Monitor tool (denied for this agent type). I waited
  on the mutants with background shell loops instead.

## Findings

### EXB-01 — minor — taking home's copy whole under an open per-file marker keeps the leaf's copies in a backup run the marker does not name

- **Where:**
  - `src/plan/apply_unit.rs:120-136`: the `Direction::Pull` arm writes a
    marker only when no marker is open (`if open.is_none()`).
  - `src/plan/apply_backup.rs:16-27`: `leaf_backup` makes a new run when the
    open marker names none.
- **Contract:**
  - PLAN.md "Conflicts" (rev 22, kept by rev 25): taking home's copy keeps
    the leaf's under `backup/resolved/<when>/<rel>`, and "the marker names
    that run, so a resume keeps writing into it; the next sync sweeps runs
    older than 14 days that no marker names."
  - Brief D5: leaf backups under `backup/resolved` hold per file.
- **Scenario (reproduced, probe P1):**
  1. A per-file sync stops after its push half. The leaf marker is
     `per_file: true, backup: None`.
  2. The unit's sidecar is lost, so it becomes the resolvable whole conflict
     (rev 25). The person takes home's copy.
  3. `transfer()` creates `backup/resolved/<when>/work/` and keeps the
     leaf's `pulled.txt` there. A marker is already open, so none is
     written, and the open per-file marker still says `backup: None`.
  4. `Agree` fails. The outcome is
     `Failed { why: "remote: injected: home went away" }`, which names no
     backup.
  5. On the next attempt, `leaf_backup` creates a second run. The first one
     holds the leaf's original copies, is named by no marker and no report,
     and `daemon/leaf_sweep.rs` deletes it after `KEEP_DAYS`.

  The same take with no per-file marker open writes a marker that names its
  run (`apply_unit.rs:124-135`).
- **Impact:** the overwrite is what the person chose, but the backup they
  were promised is split across runs, cannot be found from any report, and
  is swept after 14 days. The trigger is narrow: an interrupted per-file
  sync whose sidecar is lost, a whole take of home's copy, and a failure
  after the pull.
- **Fix:** in the `Direction::Pull` arm, put the open marker again when it
  names no backup and one is now in use:
  ```rust
  match &open {
      None => markers.put(&Marker { /* as today */ })?,
      Some(m) if m.backup.is_none() && backup.is_some() => {
          markers.put(&Marker { backup: backup.clone(), ..m.clone() })?
      }
      Some(_) => {}
  }
  ```
  Add P1 as a test: take home's copy under a per-file marker with no backup,
  fail `Agree`, and assert that the marker names the run and the next take
  writes into it.

### EXB-02 — minor (test gap on a data-safety guard) — nothing tests that a replacing whole take keeps the leaf's per-file marker until home has settled

- **Where:** `src/plan/apply_unit.rs:236-239`, together with `:270-272`.
- **Contract:** R1B-01, and the brief's "never pushing a stale leaf copy
  over home's newer files". The leaf's per-file marker must outlive home's
  push marker. Otherwise home's marker alone resumes as a whole push
  (`decide.rs:119-133`).
- **Evidence:** M11 deletes the marker before `replaced_push` and `Settle`
  (`if direction == Direction::Pull {`), and the full suite still passes.
  Probe P2 shows it is not equivalent. When `Settle` fails after a whole
  take of home's copy that replaced a per-file sync, M11's next plan is
  `Resume { direction: Push }`, which would push over home's later edit to
  `quiet.txt`. On the original, the per-file marker keeps it a per-file
  resume.
- **Fix:** add P2 as a test, the variant of
  `a_whole_take_of_homes_copy_ends_the_push_halfs_marker_on_home` where
  `Settle` (and `BeginPush`) fail. Assert that the leaf marker stays and the
  next plan is not a whole push.

### EXB-03 — minor (test gap on a data-safety guard) — nothing tests that a path a half deleted is still gone when the unit is read again

- **Where:** `src/plan/files_record.rs:54-58` (`landed`).
- **Contract:** PLAN.md "Apply", step 5: every path a half wrote must now be
  what it sent, or the unit stops interrupted. Only a directory the receiver
  kept counts as done.
- **Evidence:** M13 counts any entry left where a deletion was sent as
  landed (`(None, Some(_)) => true`), and the full suite still passes. Probe
  P3:
  1. The leaf deletes `pushed.txt`, and home changes `pulled.txt`.
  2. `pushed.txt` reappears on home before `Rehash`.
  3. On the original, the unit stops `Interrupted`, and the resume decides
     it per file.
  4. Under M13, the sync ends `Done` with real hashes, and the next plan is
     `Nothing ("unchanged")`. Home now holds a file the leaf lacks, and
     nothing will ever move it.

  The existing test `a_directory_the_receiver_kept_is_done…` covers only the
  directory case.
- **Fix:** add P3 as a test (a file the push half deleted reappears on home
  before the re-read, so the unit stops interrupted), and a unit test in
  `files_record_tests.rs` for `landed(None, Some(file))`.

### EXB-04 — nit — a unit synced per file shows no live progress

- **Where:** `src/plan/apply_each.rs:75`, `:82`. `Step::Files` runs with
  `Ops::new(...)`, whose progress callback ignores counts. A whole transfer
  gets the `UnitProgress` closure (`:89-103`).
- **Impact:** a two-way sync of a large loose unit (the 75k-file `work`)
  shows no file or byte counts while it runs, though a whole transfer of the
  same unit does. No data risk.
- **Fix:** build the `counts` closure for `Step::Files` as well, and pass it
  to `files::apply`.

## Checked and sound

- **Home's push backup covers the push half.** The push half goes through
  the ordinary receiver, with home's push-run backup (`home_data.rs`,
  `push_run_dir`). Test: `taking_this_copy_pushes_it…`.
- **The leaf's backup holds only files whose home copy the person took, and
  a resume reuses it.**
  - `keep_only` is set to the taken files, and the backup is used only when
    there are some (`apply_files.rs:166-170`).
  - `Backup::keeps` covers a taken path's whole subtree.
  - A file outside the backup is removed exactly as with no backup at all.
  - The receiver's `expecting` guard applies with or without a backup.
  - Mutants M01, M15, M18 and M26 were killed.
- **Markers.**
  - The leaf's per-file marker (record version 2) is written before
    `BeginPush`.
  - Home is marked only when the push half moves something or this host
    already holds a push marker there (M02, M03a, M03b).
  - Home's marker is cleared at `Settle`, the leaf's after `finish`
    returns `Ran`.
  - A whole take that replaces a per-file sync clears home's marker through
    a new, empty run (M12), then the leaf's marker after `Settle` (M27).
    That ordering is untested; see EXB-02.
- **Resume, at every stop point.** An interrupted unit resumes per file,
  never as a conflict and never as a whole push. Stop points covered:
  - before the push, and mid-push (`a_stopped_push_half…`);
  - between the halves and mid-pull (`a_stopped_pull_half…`);
  - after the rehash and after `Agree` (`an_error_after_both_halves…`);
  - after the baseline, before `Settle` (`a_failed_settle…`);
  - after `Settle`, before the leaf marker is deleted (the next sync, with
    no fence, decides against the new baseline and moves nothing).

  What already moved reads as "changed alike". A path changed again on
  either side is a file conflict, never a push of a stale leaf copy. The
  leaf's per-file marker takes precedence over home's own push marker
  (`decide.rs:113`, M19). Home's marker never outlives the leaf's, because
  every deletion of the leaf marker follows the `Settle` that clears home's.
- **Guardrail 1.** Neither half lists a repo: the excludes come from
  `Scope::xfer` with the union. Receivers never delete a directory
  recursively (`remove_dir` keeps one that holds anything), and
  `dirty_target` applies to repos only. Test:
  `the_repos_inside_a_per_file_unit_are_left_to_themselves`.
- **Guardrails 6, 3, 4 and 5.** Guardrail 6 is applied per file on a
  resumed pull half, with the taken files exempt since they are backed up
  (M10, M23 killed). Guardrails 3, 4 and 5 are applied per half
  (`diff_files.rs:200-212`).
- **Unserved paths.**
  - A per-file marker over an unserved unit makes it a conflict
    (`decide/unserved.rs:90`).
  - `Remove` uses the unserved spec's excludes, so the repos inside are
    spared, and drops the sidecar through `baseline::remove`. M33 was
    killed, including by `removing_an_unsubscribed_per_file_unit…`.
  - Context, not a finding: the unserved rows read an `unresolved` baseline
    as "leaf changed". After a skip, unsubscribing then asks for `--force`
    instead of removing, which fails safe.
- **A rolled-back push** holds the unit as a conflict whether it is decided
  per file or resumed per file, while leaf and home differ
  (`decide/rollback.rs`).
- **`Settle` carries only the push half's changes** (M04). Home's
  `Interrupted` records a push run only for `Direction::Push`, so pull-half
  lines never reach rollback.
- **Every push run is reported on every error path once it is open:** a
  failed push half, a failed pull half, paths not as sent, and any error
  from `finish` (`apply_files.rs:197`). M07, M08 and M09 were killed. A
  `BeginPush` that errors has written nothing.
- **The exactness rule.**
  - Per file: hashed first, read after, and both sides recorded or neither
    (M05, M28).
  - Whole transfer: the target is read again after its hash (M06). The
    source's hash is the plan's, taken before the verification read, so a
    mismatch can only make a change read as one, never hide one.
  - No spurious wedge. I traced the case of a directory's mtime (a pushed
    mode change while the pull writes inside it): it converges on the next
    sync, because the recorded entry differs, the unit settles, and it is
    recorded exact. A unit stays `unresolved` only while a real difference
    remains, such as a skipped file or a path that moved.
- **Crash points around the sidecar.**
  - Per file, the order is `Agree`, the sidecar under a new name, the
    baseline, the prune, `Settle`, then the leaf marker. A crash at any
    point leaves the old pair or the new one, with both markers kept.
  - The sidecar is keyed by `(rel, at, leaf, home)`, so writing over one
    with the same key can only replace the sidecar of an identical baseline.
- **Directories the receiver kept** count as done, with their actual entry
  recorded (`a_deleted_directory_holding_excluded_content_settles_in_one_sync`).
  The file case is untested; see EXB-03.
- **Abort and lease.**
  - The abort is checked before the unit's first write.
  - The pull half does not start once the abort is raised (M16b).
  - A lease lost after the halves fails `watch.check()` at the start of
    `finish`, and the unit stops interrupted.
  - Home refuses `Agree` and `Settle` from a host without the head of the
    queue.
- **Same-bytes pairs at apply** are carried, never read again (`held` with
  `Some(carried)`). A pair gone stale becomes a conflict the plan did not
  show, so `as_planned` fails and nothing is written (M14, M17, M31).
- **Home serving a pull under a dry run's queue entry** only reads:
  `serve::answer` dispatches `Pull` to `serve_pull::send`, with no backup and
  no receiver. That host could already pull the same paths under a sync's
  entry.
- **The write-set lists** account for the new `.apply_half(` calls, the
  marker and baseline writes, and the sidecar's `write_atomic` (M02 and M27
  were also killed by the write-set test).

## Checklist Results

1. **Panic & crash paths:** no issues found in the reviewed apply code.
   `unreachable!` is reached only for `Step::Skip`, which is filtered out
   first. Lookups use binary search or `get`.
2. **Concurrency:** no issues found. Units run one at a time under the
   lease, the data connections reuse the existing supervised workers, and
   the new code holds no lock across I/O.
3. **Resource management:** EXB-01 (a leaf backup run left unnamed, and so
   sweepable). Old sidecars are pruned after each baseline write. One left
   by a crash is pruned by the next write.
4. **Error handling:** EXB-01. Every error after `BeginPush` is reported to
   home, and `Interrupted` and `Failed` stay distinct.
5. **Input validation & security:** no issues found. No new path is built
   from wire input without `check_rel` and the unit's excludes. The only new
   capability is the dry-run pull admission, which only reads. No new
   dependencies; Cargo.lock changes only by the version bump.
6. **Semantic correctness:** EXB-01. Everything else listed under "Checked
   and sound" matches PLAN.md rev 25 and D5.
7. **Architecture:** no issues found. The halves reuse `native::diff`
   through `select::desired` and `select::half`, the per-file policy lives in
   `apply_files*`, and the reviewed files stay under about 300 lines.
8. **Test quality:** EXB-02 and EXB-03 (the surviving mutants). Otherwise
   strong: the per-file tests run the real transfer in-process, with fault
   injection, not mocks.
9. **Code organization:** EXB-04 (nit). No dead code or stale TODOs in the
   reviewed files.

## Severity Summary

- **Critical:** none.
- **Major:** none.
- **Minor:**
  - EXB-01: `src/plan/apply_unit.rs:120-136`, `src/plan/apply_backup.rs:16-27`.
  - EXB-02: `src/plan/apply_unit.rs:236-239`.
  - EXB-03: `src/plan/files_record.rs:54-58`.
- **Nit:** EXB-04: `src/plan/apply_each.rs:75`.

## Earlier findings (regression check only)

This is a fresh exit-gate review, not a follow-up, so it does not decide
earlier findings. For every earlier part-B fix my mutants attacked, the
test added for that fix killed the mutant: R0-01, R0-03, R0-04, R0-05,
R0-07, R1B-01, R1B-02, R1B-04, R1B-06, R2-01, R3-02 and R3-03. None has
regressed.

## What's Done Well

- **Push first, then pull, and the push half journaled whenever it ran.**
  Rollback always knows what it created, and the leaf overwrites the person
  chose come last.
- **The exactness rule sits at the right level.** Hash, then read, then
  record both sides or neither, and whole transfers follow the same rule.
  That closes the shape of the 2026-12-03 incident generally, not just for
  per-file units.
- **A resume is the plan made again, not a replay.** Every crash point
  becomes "both changed, the same now", with no separate recovery path.
- **The tests track the review IDs and use real fault injection.** Nearly
  every guard I attacked was caught by the test named for it.
