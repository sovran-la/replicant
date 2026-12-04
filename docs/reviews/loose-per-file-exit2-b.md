# Exit-gate review 2, part B: applying a two-direction loose unit (rev 25, 0.4.15)

Review date 2026-12-04. Fresh full exit-gate review, part B of two, for loop
run `loose-per-file-20261203`.

**New correctness or safety issues: yes.** E2B-01 (major, SAFETY).

## Summary

Reviewed how a loose unit decided per file is applied in two directions, and
the guards that keep data safe (brief D5). The structure holds up: both
halves are decided again and held to the plan before anything is written.
The per-file marker goes first. Home is fenced only when it needs to be. The
push half runs under home's push backup, and the pull half is held to the
target the plan saw. Both sides are hashed and then read again, and a path
that did not land as sent stops the unit. The baseline hash is recorded only
when every recorded entry matches. Every error after the halves reports the
push run. The test suite catches 28 of 30 targeted mutations, and the other
2 are test gaps rather than defects. One real data-loss path remains, and I
reproduced it with an end-to-end test (E2B-01). Suppose an interrupted run
already moved a taken file's old copy into the backup run. The person then
edits that file again, and on the resume takes home's copy again. The
newer edit is overwritten with no backup anywhere. This happens even though
the question says the leaf's copy "is kept in a backup here", and the
pull-half guardrail 6 skips taken paths on exactly that promise.

## Scope and Evidence

- **Reviewed:** `6ef41d0..76de824` on `bsneed/loose-per-file`
  (base `6ef41d0`, head
  `76de824` "Per-file sync: fixes from the exit review"). Frozen in a
  detached worktree at 76de824; no uncommitted input was included (the main
  checkout's untracked `docs/loops/.../journal.md`, `state.md` and other
  reviewers' reports were not reviewed input).
- **Contract:** `docs/loops/loose-per-file-20261203/brief.md` (D1–D6,
  Acceptance), owner rulings 2026-12-03 (same-bytes, record each side's own
  entry, no wire change, unreadable → ask) and 2026-12-04 (changed re-plans
  shown before "Apply this plan?"), `docs/PLAN.md` rev 25 "Loose units per
  file". No AGENTS.md / REVIEW.md.
- **Independence:** findings were formed from the brief, PLAN.md and the
  diff before reading `docs/reviews/` and `f*-report.md`. Prior reviews were
  read only at the end, for the regression check.
- **Part B scope read in full:** `src/plan/apply_files.rs`,
  `apply_files_finish.rs`, `apply_files_stop.rs`, `files_record.rs`,
  `apply_unit.rs`, `apply_each.rs` (diff), `apply.rs` (diff),
  `apply_after.rs`, `apply_backup.rs`, `apply_step.rs` (diff),
  `apply_gate.rs` (diff), `xfer.rs`, `mod.rs` (diff), `diff_files.rs`,
  `diff_same.rs`; `src/native/transfer.rs` (diff), `transfer_run.rs`,
  `transfer_done.rs`, `backup.rs`, `select.rs`, `receive.rs`,
  `receive_tree.rs`; `src/decide.rs` (diff), `decide/per_file.rs`,
  `decide/rollback.rs` (diff), `plan/decide_all.rs` (diff);
  `src/baseline.rs` (diff), `src/baseline_files.rs`; `src/marker.rs`,
  `src/record.rs` (diff); `src/daemon/home_apply.rs` (diff),
  `src/daemon/leaf_sweep.rs`; `src/write_set_*.rs` (diff); the per-file
  test files `apply_files_tests.rs`, `apply_files_backup_tests.rs`,
  `apply_files_resume_tests.rs`, `apply_files_guard_tests.rs` (names).
  `home_backup`/`home_rollback` were not changed by this range. I covered
  them only through the tests that exercise them
  (`rolling_back_a_two_way_push_leaves_the_pull_halfs_sources`).

### Commands and results (worktree at 76de824, own target dir)

| Command | Result |
|---|---|
| `cargo fmt --check` | exit 0 |
| `cargo build --all-targets` | exit 0 |
| `cargo clippy --all-targets -- -D warnings` | exit 0, no warnings |
| `cargo test --all-targets` | exit 0: lib 959 passed, 1 ignored; integration 2 passed |

### Probe (reproduced)

`src/plan/apply_files_ex2b_probe_tests.rs`, a temporary probe added to the
review worktree only and then removed with the worktree:

1. `work` is synced with `both.txt = "v1\n"`. Home changes it to `"home's\n"`
   and the leaf to `"the leaf's, longer\n"`.
2. Sync with `both.txt` answered "take home's copy". Through `Faulty`,
   `Agree` for `work` fails, so both halves run but no baseline is written.
   The outcome is `Interrupted`. The leaf now holds `"home's\n"`, the per-file
   marker names backup run `D`, and `D/both.txt = "the leaf's, longer\n"`.
3. On the leaf, the person edits `both.txt` to `"leaf v3: new work, keep me\n"`.
4. The plan comes back as `PerFile { resumed: true, conflicts: [both.txt] }`
   with `refusals: []`. Guardrail 6 does not fire.
5. Sync again, taking home's copy. The outcome is `Done`.
6. The text `"leaf v3: new work, keep me\n"` is in no file under the leaf's
   home or the leaf's whole backup directory. **The assertion fails:**
   `the leaf's v3 was replaced and kept nowhere`.

### Mutations (temporary, in the isolated worktree; each reverted)

A fast filter (`plan:: native::backup daemon::leaf_sweep decide`, 315 tests)
was used first. I reran every survivor and every mutant that did not compile
against the full lib suite.

| ID | Mutation | Result |
|---|---|---|
| M01 | skip `as_planned` (apply_files.rs:100) | killed (2) |
| M02 | no leaf backup for taken files | killed (3) |
| M03 | `keep_only` empty (keep everything) | killed (2) |
| M04 | `exact` always true (files_record.rs:123) | killed (9) |
| M05 | ignore `missed` (finish.rs:78) | killed (2) |
| M06 | fence ignores this host's push marker | killed (5) |
| M07 | `Settle` carries the pull half's changes | killed (full suite: `rolling_back_a_two_way_push_leaves_the_pull_halfs_sources`) |
| M08 | no guardrail 6 on a resumed pull half | killed (1) |
| M09 | no abort check before the marker | killed (1) |
| M10 | no abort check before the pull half (transfer_run.rs:152) | killed (full suite: `native::transfer::fault_tests::a_pull_begun_after_the_abort_writes_nothing`) |
| M11 | no EXB-01 re-put of an open marker with the new run | killed (1) |
| M12 | sweep ignores runs a marker names | killed (full suite: `daemon::leaf::sweep::tests::a_run_an_open_marker_names_is_never_swept`) |
| M13 | `interrupted` drops the push half | killed (6) |
| M14 | resume resets the marker's `started_at` | killed (1) |
| M15 | `Backup::only` ignored | killed (2) |
| M16 | `Backup::only` keeps nothing | killed (3) |
| M17 | `landed(None, Some(_))` always true | killed (2) |
| M18 | whole transfer `exact()` always keeps the hashes | killed (1) |
| M19 | whole take ignores a per-file marker it replaces | killed (4) |
| M20 | per-file marker not resumed ahead of the table | killed (14) |
| M21 | `finish` without `watch.check()` | **survived** (E2B-04) |
| M22 | an error in `finish` not turned into `interrupted` | killed (2) |
| M23 | whole take deletes the per-file marker before `Settle` | killed (1) |
| M24 | guardrail 6 exempts every path | killed (1) |
| M25 | per-file marker written as record version 1 | killed (1) |
| M26 | same-bytes pairs not recorded as compared | killed (6) |
| M27 | `baseline::remove` keeps the sidecar (F5) | killed (1) |
| M28 | sidecar written after the baseline | **survived** (E2B-03) |
| M29 | pull receiver not held to its target (`.expecting`) | killed only by an unrelated case-only rename test (E2B-02) |
| M30 | progress counter ignores the earlier half | killed (1) |

Full-suite note: the M10 run also failed
`daemon::remote::bind_real_tests::one_ready_and_one_absent_fail_once_naming_only_the_absent_one`.
That is a bind/timing test that has nothing to do with the mutation. The
unmutated full run passed it. It is recorded here as possibly flaky, not
attributed to the change.

### Not verified

- Behaviour on Linux. Every run here was on macOS (APFS, case-insensitive).
- EXDEV (cross-filesystem) leaf backup for taken files. It is covered only
  by the existing `Backup` unit tests, not by a per-file test.
- Real daemons. All of this was in-process (`InProcess`/`Faulty` links).

## Findings

### E2B-01 — major — SAFETY — a resumed take of home's copy overwrites the leaf's newer edit without keeping it

- **Where (76de824):** `src/plan/apply_files.rs:109-113` (reuses the run the
  open marker names), `src/native/backup.rs:146-149` and `:211-214` (`keep_beside` / `keep`:
  "Kept earlier in this run: that copy is the original" → the current file is
  not kept), `src/plan/diff_files.rs:216-222` (guardrail 6 on the resumed pull
  half skips every taken path, "kept in a backup instead"). The whole-take path
  has the same root cause: `src/plan/apply_backup.rs:16-18` reuses the
  marker's run, and `apply_unit.rs:166-176` keeps into it.
- **Contract:** brief D3 and D5 ("leaf backups under backup/resolved" per
  file), PLAN.md rev 22/25: "taking home's is a pull, which the leaf backs up
  under `backup/resolved/<when>/<rel>`". The question itself
  (`src/cli/sync_conflicts.rs:166`) says "`1) use <home>'s copy (pull:
  <leaf>'s is kept in a backup here)`". Also guardrail 6, which per PLAN
  holds the resumed pull half and exempts taken files only because they are
  backed up.
- **Scenario (reproduced, see Probe):**
  1. A per-file sync takes home's copy of `x`.
  2. The pull half moves the leaf's `x` into run `D` and writes home's.
  3. The unit then stops before its baseline is written: `Rehash`, the
     manifest read, `Agree`, a `missed` path, or a lost lease.
  4. The person edits `x` again.
  5. On resume, `x` is a file conflict again (base `B`, home `H`, leaf `L2`),
     and guardrail 6 does not ask because `x` is taken.
  6. The person takes home's copy again, trusting the prompt.
  7. `keep_beside` finds `D/x` (the earlier `L1`) and keeps nothing.
  8. The rename replaces `L2`. `L2` is gone.
- **Why it is new:** the first-copy-wins rule is correct inside one
  transfer, which is what `backup.rs`'s module doc describes. Reusing the run
  across syncs is rev 22 behaviour too. But in rev 22 a resumed whole pull is
  held by guardrail 6, while this change exempts taken paths from guardrail 6
  on the assumption that they are backed up. That assumption fails exactly
  when the run already holds the path.
- **Fix:** keep the newer copy instead of skipping it. In
  `Backup::keep`/`keep_beside`, when `dest` exists and is not the same file
  as `abs` (compare `(dev, ino)` or size+mtime), keep `abs` under a new name.
  One option is a fresh run for this apply: `apply_files` creates
  `new_backup` when any taken path already exists under the named run, and
  puts the marker again naming the new run. Another is a suffixed name
  inside the run. Alternatively, apply guardrail 6 to a taken path whenever
  the named run already holds it. Add the probe above as a regression test,
  plus its whole-take twin (a `Resolved { take: Home }` under a per-file
  marker whose run already holds the path).

### E2B-02 — minor — not SAFETY in code (test gap on a data-safety guard) — nothing tests that the pull half refuses a leaf file changed between apply's re-decide and its write

- **Where:** `src/native/transfer_run.rs:157` (`.expecting(&d.target)`).
- **Contract:** PLAN rev 25 "Apply" step 4: "held to the target the plan
  saw, as a pull is". Brief Acceptance: each guardrail in D5 still holds per
  file.
- **Evidence:** M29 removes `.expecting`. The only test that fails is
  `native::transfer::order_tests::a_case_only_rename_on_a_pull_settles_within_three_runs`.
  No per-file or plain-pull test edits a leaf file after the dry run and
  checks that the pull refuses to overwrite it. The `Receiver::guard` unit
  tests do not cover the transfer wiring. The line itself predates this
  range, but per-file apply now depends on it for every non-taken path.
- **Scenario:** not reproduced. The code is correct today. A refactor that
  drops `.expecting`, for example while building the receiver with a backup,
  would pass the suite while a pull silently overwrites concurrent leaf edits.
- **Fix:** add a `Faulty`/hook test. Edit a leaf file the pull half will
  replace after `as_planned` passes (for example from an `on_call` hook on
  the first data request), then assert that the unit stops interrupted and
  the edit survives.

### E2B-03 — minor — not SAFETY (test gap) — the sidecar-before-baseline write order is untested

- **Where:** `src/baseline.rs:48-56` (`put_with_files`).
- **Contract:** PLAN rev 25: "The sidecar is written first, under a name no
  older baseline uses, then the baseline, then the unit's older sidecars go".
  `baseline_files.rs` module doc: "A crash anywhere between leaves either the
  old pair or the new one".
- **Evidence:** M28 swaps the order (baseline first) and the full suite
  passes. With the swap, a crash or a failed sidecar write after the
  baseline leaves a new baseline with no sidecar. That is fail-closed (the
  unit is decided whole once, or becomes a whole conflict under a per-file
  marker), so no data is at risk. It does break the stated crash invariant
  and costs a spurious whole-unit conflict.
- **Fix:** a test that injects a failure in `baseline_files::write` (or
  makes the sidecar directory unwritable) and asserts that the old baseline
  and its sidecar are still loadable as `Usable`.

### E2B-04 — nit — not SAFETY (test gap) — `finish`'s lease check is untested

- **Where:** `src/plan/apply_files_finish.rs:52` (`watch.check()?`).
- **Evidence:** M21 (removed) survives the full suite. In practice home's
  `Rehash` and `Agree` also check the lease, so I could not show a behaviour
  difference. I did not reproduce one. This is the per-file twin of
  `apply_unit.rs:204`'s "a lease lost while the transfer ran" rule.
- **Fix:** a test where the watch reports the lease lost between the pull
  half and `finish`, asserting `Interrupted` with both markers kept.

### E2B-05 — nit — not SAFETY — a per-file resume that kept nothing still says the pull's replacements are kept in a backup

- **Where:** `src/plan/apply_files.rs:109-113` → `Halves.backup` →
  `apply_files_finish.rs:122`; printed by `src/cli/render_sync.rs:143-151`.
- **Scenario (from reading the code):**
  1. An interrupted run took home's copy, so the marker names run `D`.
  2. On resume the person takes the leaf's copy instead. `taken` is empty and
     `pull_x.backup` is `None`, so nothing is kept (R1B-04).
  3. `AppliedUnit.backup` is still `Some(D)`, so the run ends with
     "`work: what this pull replaced here is kept in D`" and the journal
     detail ends with ` backup:D`, even though this pull kept nothing there.
     `a_resume_that_takes_nothing_keeps_nothing` does not assert
     `r.applied[0].backup`.
- **Fix:** report `backup` only when `taken` is non-empty. Keep `D` in the
  marker as R1B-04 requires.

## Checked and sound

- **Re-decide gate (step 1):** `as_planned` compares both halves' change
  lists, the conflicts with their answers, and `target_moved` on both
  targets. A carried same-bytes pair that went stale becomes a conflict
  again, so nothing of the unit is written (M01 killed).
- **Markers:** the leaf `per_file` v2 marker is put before any home call or
  write. `started_at` is kept across resumes (M14). Home's `BeginPush` is
  sent only if the push half moves something or `p.snap.markers` holds this
  host's push marker (M06). The marker is cleared only after `Settle` ran
  (`apply_files.rs:204-206`). For a whole take under a per-file marker it
  is cleared after `Settle`, and `replaced_push` closes home's push marker
  (M19, M23). 0.4.14 refuses a v2 marker (`marker.rs` tests, M25).
- **Push half:** home's receiver has an unfiltered `Backup`. A home file
  changed after the re-decide is still backed up before it is replaced.
  `Settle.changes` is the push half alone (M07). The pull half's sources
  survive rollback.
- **Pull half:** abort checks run before the marker and before the pull's
  first write (M09, M10). The receiver is held to `d.target` (but see
  E2B-02). Only taken paths and their subtrees go into the leaf backup
  (`Backup::only` / `is_within`, M02/M03/M15/M16). Directory deletions use
  `remove_dir` only, so excluded or nested-repo content keeps the directory
  and is reported as kept. `displace` is reached only for files and links,
  so `keep()`'s `remove_tree` for an unkept path never removes a directory
  tree.
- **Guardrail 1:** both walks exclude the union's repos (`within(p, u)`).
  `replace`/`delete` never recurse into a directory still holding
  unsynced content (`the_repos_inside_a_per_file_unit_are_left_to_themselves`).
- **Guardrail 6, per file:** applied when this leaf's per-file marker is
  open, using `changed_since` (mtime/ctime) on the pull half's updates and
  deletes (M08, M24), with taken paths exempt (but see E2B-01).
- **Guardrails 4/5:** `bounds`, `diff_bounds`, `source_mid_write` and
  `case_collision` run for each non-empty half, the same way `diff.rs` does
  for a whole transfer.
- **Steps 5–6:** home is rehashed, then the leaf, then both manifests are
  read. `record` marks a written path missed unless it landed (`landed`
  accepts only a directory the receiver kept, M17). Missed paths stop the
  unit interrupted with both markers kept (M05). The hashes stand only if
  `exact` holds (M04). Skipped and moved paths keep their old baseline
  entries, which makes `exact` false. I traced edits landing between the
  hash and the read, for paths that were written, settled alike, compared
  as the same bytes, or untouched. Each one either becomes `missed` or makes
  `exact` false. None is recorded under a hash that includes it.
- **Errors after the halves** (`finish` Err, `missed`, lease): all go
  through `interrupted`, which journals the push half first (M13, M22).
  `journaled` is true only if every half that was sent was accepted.
- **Crash points:** sidecar → baseline → prune (but see E2B-03). `Agree`
  comes before the leaf baseline. A crash before the leaf baseline resumes
  against the old baseline, where what already moved reads as "the same
  now". A crash after `Settle` and before the leaf marker is deleted resumes
  per file against the new baseline: nothing moves, it settles as a pull
  (unfenced), and the marker clears. A crash after the baseline and before
  `Settle` is R0-03 (tested; with the fence it settles as a push and opens
  an empty run).
- **The 2026-12-03 incident shape:** on resume, a leaf copy that home
  changed afterwards is decided against the same baseline. Both changed
  reads as a file conflict, never as a push over home's copy. A home push
  marker without this leaf's per-file marker cannot arise from this code,
  because the leaf marker is put first and deleted last.
- **Whole transfer of a loose unit:** `whole_files` records the manifests
  that verification read. `exact()` rereads the target after the hash
  (M18). Adoption records a sidecar only when the two manifests agree path
  by path.
- **F5 / unserved:** `baseline::remove` drops the sidecar (M27). Every leaf
  baseline write and removal goes through `baseline.rs`, as
  `write_set_allowed` checks.
- **Rolled-back push:** `hold_rolled_back` holds `PerFile` as a conflict,
  including when resumed.
- **Sweep:** runs named by an open marker are spared (M12). The run
  directory is `<when>`; a marker's `<when>/<rel>` path starts with it.
- **Same bytes at apply:** apply always passes `Some(&f.same)` (carried) and
  never reads content. A stale pair writes nothing (M01 via
  `a_comparison_gone_stale_before_apply_writes_nothing`). The recorded
  entries are the ones compared (M26).
- **Progress:** one set of counters over both halves that only goes up
  (M30).
- **Capabilities and dependencies:** no new crates, no Tokio. The only new
  writes are under the state directory (marker, sidecar) and the leaf backup
  directory, as listed in `write_set_*`. Home reads content only for pulls,
  over the existing data protocol.

## Checklist Results

1. **Panic & Crash Paths:** no issues found in part B scope. `split`,
   `rsplit_once` and `binary_search` are total. `comps[..len-1]` in
   `real_parents` is safe because `rel` is non-empty (checked upstream). The
   `debug_assert!` in `per_file.rs:174` is debug-only. The `unreachable!`
   arms in `apply_each.rs` are filtered beforehand.
2. **Concurrency & Thread Safety:** no issues found. Halves run in
   sequence. The data-plane workers are unchanged. The lease and abort are
   checked before the marker, before the pull half, and in `finish` (the
   last check is untested, E2B-04).
3. **Resource Management:** no issues found. Backup runs are swept after
   14 days unless a marker names them. Sidecars are pruned per unit. The
   `new_backup` directory is created before the marker names it, so at
   worst an empty run waits for the sweep.
4. **Error Handling & System Boundaries:** E2B-03 (untested ordering).
   Otherwise sound: every error after the halves is reported as interrupted,
   and an unusable sidecar is never an error.
5. **Input Validation & Security:** no issues found. Paths still go through
   `check_rel`, `real_dir`, and home's policy. `Backup::real_parents` stops
   links being followed. No new network, subprocess or env capability.
6. **Semantic Correctness:** **E2B-01** (backup promise and guardrail 6
   exemption), E2B-05 (report wording).
7. **Architecture & Design:** no issues found. The per-file apply reuses
   `native::diff`, the receiver and the transfer; `select::desired` keeps it
   a tree. Files stay small; the split into
   apply_files/finish/stop/files_record is clear.
8. **Test Quality:** E2B-02, E2B-03, E2B-04. Otherwise strong: 28 of 30
   targeted mutants killed, mostly by end-to-end per-file tests with fault
   injection.
9. **Code Organization:** no issues found in scope. `#[allow(clippy::too_many_arguments)]`
   on `apply`/`finish` follows the existing `transfer` convention.

## Severity Summary

- **Critical:** none.
- **Major:** E2B-01 (SAFETY): `src/plan/apply_files.rs:109-113`,
  `src/native/backup.rs:146-149`, `:211-214`, `src/plan/diff_files.rs:216-222`,
  `src/plan/apply_backup.rs:16-18`.
- **Minor:** E2B-02: `src/native/transfer_run.rs:157`. E2B-03: `src/baseline.rs:48-56`.
- **Nit:** E2B-04: `src/plan/apply_files_finish.rs:52`. E2B-05:
  `src/plan/apply_files.rs:109-113`, `src/cli/render_sync.rs:143-151`.

## Earlier findings (regression check only, read after the independent pass)

`docs/reviews/loose-per-file-exit-b.md`, EXB-01..04. I checked each against
76de824:

- **EXB-01** (whole take under a per-file marker names its run): fixed at
  `apply_unit.rs:139-142`. Its test kills M11.
- **EXB-02** (replacing whole take keeps the per-file marker until home
  settled): fixed and tested (kills M23).
- **EXB-03** (a path a half deleted is still gone when read again): tested
  (`a_file_the_push_half_deleted_back_on_home_stops_the_unit`, kills M05 and
  M17).
- **EXB-04** (live progress for a per-file unit): fixed and tested (M30).

No regression found. E2B-01 was not raised in any earlier report I read
(`docs/reviews/loose-per-file-*.md`).

## What's Done Well

- Push first, under home's backup, and the leaf's writes after, keeping
  only what the person chose. Combined with the leaf marker being put first
  and deleted last, this rules out the 2026-12-03 "whole push over home's
  newer copy" resume.
- `record` / `exact` / `missed` is a careful, checkable rule: hash, then
  read, then compare every recorded entry. I could not find an edit window
  that lets a hash stand for content the manifests lack.
- `apply_files_stop::interrupted` always reports the push run, including
  when the pull half or `Settle` is what failed.
- `Backup::only` keeps the plain-pull semantics for untaken paths, so no
  backup gets cluttered with files the leaf never changed.
- The fault-injected end-to-end tests (`Faulty` with `CutAfter`/`on_call`)
  cover nearly every stop point the brief lists.
