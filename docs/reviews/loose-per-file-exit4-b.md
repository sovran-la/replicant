# EXIT4-B — fresh full exit review, part B (applying a two-way loose unit, data safety)

Review date: 2026-12-05. Loop run `loose-per-file-20261203`, 0.4.15 "per-file
three-way sync for loose units".

**New correctness or safety issues: yes.** E4B-01 is a minor correctness
issue, not safety: a case-only rename pushed onto a case-folding home now
fails on every attempt. There is no new safety issue in the code. E4B-02 is
a minor test gap on a data-safety guard. A mutant that disables that guard
survives the whole suite, and I reproduced the data loss it would allow.
E4B-03 is a documentation nit.

## Summary

The apply side of D5 holds under every attack I made. A per-file unit's
push half runs only after `BeginPush`, and home refuses any push data
connection without it. Home therefore backs up everything the push half
replaces or deletes. The pull half is held to the target it was decided
against, path by path, and only the files the person took home's copy of
are kept. They go into a run this attempt made, which is named in the leaf's
journal before its first copy goes in. Any keep that fails, including a
second keep of one path, fails the unit before the path is replaced.

Resume re-decides per file against the same baseline. What already moved
reads as "changed alike". Anything changed again on either side becomes a
pull, a conflict or a brought-back copy, and never a silent push over
home's work. I checked every stop point: before `BeginPush`, in the push
half, between the halves, in the pull half, and at `Rehash`, manifest,
`Agree`, sidecar, baseline, `Settle` and marker delete. Each one resumes
per file and reports the push half's run.

The 26 targeted mutations against the D5 guards were all killed but one
(E4B-02). The gates are green.

The one behavioral regression is E4B-01, on home. R5-02 made a run's second
keep of a path fail instead of deleting the path, which is right for a path
that reappeared. A case-folding home hits the same branch for an ordinary
case-only rename (`README` → `readme`), and that push now fails every time.
Base 6ef41d0 converged on the second attempt.

## Scope and Evidence

- **Reviewed:** `6ef41d0881397a4b6235f8f0996e97654ffc3265..28f01678df3a63a9e0256663091640105a0afdb0`
  (branch `bsneed/loose-per-file`, 15 commits, 8111593 through 28f0167). I
  reviewed it in a detached worktree at 28f0167
  (`/Users/bsneed/work/.scratch-loose-per-file-20261203/ex4b-wt`) with its own
  `CARGO_TARGET_DIR`. Worktree, targets and probes were removed afterwards.
- **Uncommitted inputs:** none reviewed. The main checkout's untracked
  `docs/loops/loose-per-file-20261203/{journal,state}.md` were read only for
  the owner rulings. The `exit4-a` and `r6` reports written concurrently by
  the other reviewers were not read.
- **Contract:** `docs/loops/loose-per-file-20261203/brief.md`, especially
  D5, plus the owner rulings in `state.md` under "Owner decisions during the
  run". The latest backup model is #3 (F6). The design is `docs/PLAN.md`
  rev 25 "Loose units per file" and rev 22 "Conflicts". The repo has no
  AGENTS.md or REVIEW.md.
- **Independence:** my own view came from the brief, the rulings, PLAN and
  `git diff 6ef41d0 28f0167`. I read `docs/reviews/*` and `f*-report.md`
  only at the end, to look for regressions and overlap. Neither E4B-01 nor
  E4B-02 appears in an earlier report. The earlier mutation sets disabled the
  overall `missed` stop, which push-side tests catch, but never the pull
  branch on its own.
- **Read in full:** `plan/apply_files.rs`, `apply_files_finish.rs`,
  `apply_files_stop.rs`, `files_record.rs`, `apply_unit.rs`,
  `apply_after.rs`, `apply_backup.rs`, `apply_each.rs`, `apply_step.rs`,
  `apply_gate.rs`, `xfer.rs`, `diff_files.rs`, `diff_xfer.rs`,
  `decide_all.rs`, `native/transfer.rs`, `transfer_run.rs`,
  `transfer_done.rs`, `select.rs`, `backup.rs`, `backup_place.rs`,
  `backup_copy.rs`, `receive.rs`, `receive_file.rs`, `receive_tree.rs`,
  `receive_guard.rs`, `daemon/leaf_sweep.rs`, `journal.rs`, `baseline.rs`,
  `baseline_files.rs`, `marker.rs` diff, `record.rs` diff, `write_set_*`
  diffs, and `decide.rs` (`decide` / `resume_per_file`).
- **Read in part:** `decide/per_file.rs` (`decide_files_with`),
  `decide/unserved.rs`, `decide/rollback.rs`, `home_apply.rs` (`BeginPush`,
  `Agree`, `Settle`, `Interrupted`), `home_backup.rs` (`open_run`,
  `record_run`), `home_data.rs` (admission, `push_run_dir`), `send.rs`
  (batching), `manifest.rs` (`unmoved`, `Entry::of`), and the tests
  `apply_files_keeps_tests`, `apply_files_resume_tests` and
  `apply_files_late_tests`, with an index of the remaining test names.

### Gates (worktree at 28f0167)

| Command | Result |
|---|---|
| `cargo fmt --check` | exit 0 |
| `cargo build` | exit 0 |
| `cargo clippy --all-targets -- -D warnings` | exit 0 |
| `cargo test --all-targets` (first run, load average about 25 from three parallel reviewers) | lib 985 passed, **2 failed**, 1 ignored. The two were `native::transfer::limits_tests::a_push_deleting_80k_paths_completes` and `a_push_making_90k_directories_completes`, both panicking at `tests_fixture.rs:181` ("still not done after 240s"). |
| `cargo test --lib limits_tests` (alone) | 7 passed in 112s, under the 240s bound. The two tests take about 110s each in debug. |
| `cargo test --all-targets --no-fail-fast` (rerun, low load) | lib **987 passed, 0 failed, 1 ignored**; main 0; `tests/real_binary.rs` 2 passed; exit 0 |

The first run's two failures were timing under load. Both tests are
unchanged by this branch and pass alone and on the rerun. Separately,
`daemon::remote::bind_real_tests::one_ready_and_one_absent_fail_once_naming_only_the_absent_one`,
which comes from the base branch and is unrelated to this change, failed in
two mutant runs whose mutations cannot reach it. It is intermittent under
parallel load. I recorded it rather than chased it.

### Mutations (isolated worktree; each reverted with `git checkout`, and the tree confirmed clean afterwards)

Each mutant ran under `cargo test --lib -- --skip limits_tests`, which
covers the whole lib suite except the two slow bound tests.

| ID | Guard mutated (file at 28f0167) | Result | Killed by (examples) |
|---|---|---|---|
| M1 | push half fenced only by an existing marker (`apply_files.rs:137`) | killed (33) | many: home refuses unfenced push data |
| M2 | pull keeps everything, not only the taken files (`apply_files.rs:182`) | killed (4) | `a_pulled_deletion_beside_a_taken_file_is_not_kept` |
| M3 | taken files pulled with no backup run (`apply_files.rs:181`) | killed (9) | `taking_homes_copy_pulls_it_and_keeps_the_leafs_in_a_backup_here` |
| M4 | run never named in the journal (`backup_place.rs:105`) | killed (12) | `a_named_run_is_named_once_before_its_first_copy` |
| M5 | second keep treated as "already held" (the old R5-02 hazard) (`backup_place.rs:87`) | killed (6) | `a_second_keep_of_a_path_in_one_transfer_fails_and_leaves_it`, `a_path_put_back_after_a_kind_change_moved_it_is_left_alone` |
| M6a / M6b | `keeps()` always true / always false (`backup.rs:142`) | killed (4 / 60) | backups and rows tests |
| M7 | `exact` always true (`files_record.rs:123`) | killed (10) | `a_home_edit_after_a_file_was_pulled_is_pulled_next_time` |
| M8 | any entry counts as a kept directory (`files_record.rs:56`) | killed (2) | `a_file_the_push_half_deleted_back_on_home_stops_the_unit` |
| M9 | push half not journaled on stop (`apply_files_stop.rs:34`) | killed (6) | `a_pushed_file_not_as_sent_stops_the_unit` |
| M10 | `Settle` carries the pull half's changes (`apply_files_finish.rs:147`) | killed (1) | `rolling_back_a_two_way_push_leaves_the_pull_halfs_sources` |
| M11 | guardrail 6 dropped on per-file resume (`diff_files.rs:224`) | killed (1) | `guardrail_6_holds_the_resumed_pull_half` |
| M11b | guardrail 6 does not exempt taken files (`diff_files.rs:222`) | killed (5) | `a_resumed_take_keeps_the_newer_edit_in_a_run_of_its_own` |
| M12 | pull not held to its target (`transfer_run.rs:172`) | killed (2) | `a_leaf_file_edited_after_the_re_decide_is_not_pulled_over` |
| M13 | `create_dir_all` (reuses an existing run) (`apply_backup.rs:53`) | killed (3) | `runs_made_in_one_second_are_each_their_own` |
| M14 | resume reuses the marker's earlier run (`apply_files.rs:114`) | killed (5) | `a_copy_kept_late_is_kept_14_days_from_its_own_keep` |
| M16 | hashes stand even when not exact (`apply_files_finish.rs:90`) | killed (8) | `a_skipped_file_lets_the_rest_go_and_ends_the_run_with_exit_2` |
| M17 | leaf marker never cleared (`apply_files.rs:211`) | killed (37) | many |
| M18 | push admitted under a dry run's queue entry (`home_data.rs:147`) | killed (1) | `the_head_of_the_queue_gets_a_data_connection_and_nobody_else_does` |
| M20 | push-side "landed as sent" check off (`files_record.rs:102`) | killed (4) | `a_pushed_file_not_as_sent_stops_the_unit` |
| **M20b** | **pull-side "landed as sent" check off (`files_record.rs:109`)** | **SURVIVED** (980 passed) | **none (E4B-02)** |
| M21 | apply's pull "no listed path moved" check off (`apply_files.rs:82`) | killed (1) | `a_taken_leaf_file_edited_after_the_plan_stops_the_unit` |
| M24 | a push-half failure reports no push changes (`apply_files.rs:176`) | killed (1) | `a_stopped_push_half_resumes_per_file` |
| M25 | an error after the halves propagates without `Interrupted` (`apply_files.rs:215`) | killed (8) | `a_run_an_attempt_kept_a_copy_in_is_named_whatever_follows` |
| M29 | the sweep does not spare a run an open marker names (`leaf_sweep.rs:51`) | killed (3) | `a_run_an_open_marker_names_is_never_swept` |
| M31 | a resume resets the marker's start (`apply_files.rs:122`) | killed (1) | `a_second_interruption_keeps_the_first_start` |

### Probes (in the isolated worktree, plus a `git archive` copy of 6ef41d0 for comparison; all removed)

1. **Leaf edit right after the pull** (`two_ways` bed; at home's `Rehash`
   the leaf's `pulled.txt` is rewritten):
   - **28f0167:** `Interrupted: "after the transfer 1 paths are not what was sent … pulled.txt"`. Next, after home edits it again, `PerFile{resumed, conflicts:[pulled.txt]}`. `--yes` is `Blocked`, and the leaf's edit is intact. Correct.
   - **With M20b:** the first sync is `Done` and the baseline records the leaf's edit with real hashes. Home's next edit makes the decision whole `Pull`, which is `Done` and overwrites the edit. There is no backup and no question. (E4B-02.)
2. **Case-only rename pushed onto a case-folding home** (macOS APFS
   tempdir: home has `README`, the leaf has only `readme` with new text;
   transfer-level push after `BeginPush`):
   - **28f0167:** planned `Delete README, Create readme`. Fails with "could not back up README: this transfer kept it already, and something is there again (put back while the transfer ran); it was left alone". Attempts 2 and 3 fail identically. Home keeps `README` holding the new text, and run-1 holds the old text.
   - **6ef41d0:** attempt 1 fails ("still differ … readme"). Attempt 2 is `Create readme`, done. Attempt 3 has nothing to do. (E4B-01.)

### Not verified

- Linux (case-sensitive) home or leaf. Every run was on macOS APFS.
- The per-file path through E4B-01 end to end. I reproduced it at the
  transfer level, which every push and push half uses, and reasoned the
  per-file resume rather than running it.
- Power-loss durability ordering between a leaf run's hard link, its journal
  line and the pull's fsynced rename. The pattern is the same as rev 22's and
  home's, and the review did not cover it.

## Checklist Results

### 1. Panic & Crash Paths
No issues found. I checked `apply_files`, `finish`, `files_record`
(`binary_search` on `same`, which `decide_files_with` pushes in `BTreeSet`
path order, so it is sorted), `backup_place` (component walk and
`unwrap_or_else` on a poisoned mutex), `new_run` (bounded loop) and
`run_made` (a checked parse). Nothing indexes unchecked or casts narrowing
on these paths.

### 2. Concurrency & Thread Safety
No issues found. `Named` serializes the one journal line under a mutex
shared by every data connection of the transfer, and
`workers_name_the_run_once` covers that. `Journal::append_raw` uses
`O_APPEND` and a lock. Home admits a push only to the head of the queue
with its marker (M18 killed). A pull is now admitted under a dry run's
entry, which is read-only and was a coordinator ruling. The halves run
sequentially, and the abort is checked before the unit's first write and
before the pull half's first write (R1B-06).

### 3. Resource Management
No issues found. One empty, unjournaled run directory is left by an attempt
that took a file but stopped before any keep. That is consistent with rev 25
("made empty when the attempt begins") and is swept at 14 days. Temporaries
are cleaned on copy failure (`copy_whole`). The sidecars are pruned after
the baseline write.

### 4. Error Handling & System Boundaries
E4B-01. Its error text blames a concurrent writer for what is a case-folding
alias. Otherwise sound: every keep failure (rename, link fallback copy,
EXDEV copy, journal, place conflict) returns an error before the replacing
rename or remove, and the unit stops `Interrupted`, markers kept, both halves
reported (M3, M4, M5, M9, M24 and M25 killed).

### 5. Input Validation & Security
No issues found within scope. Receiver path checks are unchanged:
`check_rel`, real parent directories, home's policy. `place()` never follows
a link in a run (`a_file_or_link_in_the_way_of_a_parent_fails_and_is_not_followed`).
`record_run` still validates the change paths. Pull-only admission under a
dry run's entry is read-only. No new dependencies.

### 6. Semantic Correctness
E4B-01 and E4B-03. The rest checks out:
- **Push backup.** The push half is fenced exactly when it moves something
  or this host's marker is already there (R0-04), and home needs the marker
  for any push connection.
- **Leaf backups follow ruling #3.** Each attempt with a take makes a fresh
  run (`create_dir`, `<when>-n` per second; M13 and M14 killed). The run is
  named before its first copy whatever follows (M4 and M25 killed). A
  second keep fails (M5 killed). Retention runs from the run's own name
  (`a_copy_kept_late…`).
- **Markers and Settle.** Markers are bookkeeping only (M29), and the leaf
  marker is cleared only after `Settle` (M17). `Settle.changes` is the push
  half only (M10).
- **Baseline record.** The hashes stand only when the record is exact
  (M7 and M16), and recording kept directories does not wedge (M8,
  `a_deleted_directory_holding_excluded_content_settles_in_one_sync`).
- **Crash points.** Crashes between `Agree`, sidecar, baseline and prune all
  resume per file with nothing to move (R0-03 test). A sidecar written
  under an identical key, the same `at` and states, is indistinguishable
  from the old pair, so the pairing stays consistent.

### 7. Architecture & Design
No issues found. Halves reuse `native::diff` through `select::desired` and
`half`, and the receiver and backup code is shared by home and leaf, which
is why E4B-01's branch is common to both. The leaf runs for nested units in
one second can nest in each other's directories
(`resolved/<when>/work/personal/setup` inside `…/work`). That is
pre-existing from rev 22, cosmetic, and not a finding.

### 8. Test Quality
E4B-02. Otherwise the per-file apply tests are strong and assert
requirements rather than incidental output: exact run contents, the
journal, markers, home's push runs and their reported changes, and the
next plan. 25 of 26 mutants were killed by tests named for the requirement
they guard. The limits tests' 240s bound fails under heavy parallel load
(environmental, pre-existing).

### 9. Code Organization
No issues found. The changed source files are under about 300 lines
(`mod.rs` 297, `apply_unit.rs` 286). There is no dead code from the
superseded `.~N` or run-reuse mechanisms (`reused()` is gone), and the
`write_set` allow-lists were updated with each move.

## Findings

### E4B-01 — minor — SAFETY: no — a case-only rename pushed onto a case-folding home fails on every attempt

- **Where:** `src/native/backup_place.rs:87-94` (`Backup::place`), reached
  from `Receiver::delete` → `displace` → `Backup::keep` on home
  (`src/native/receive_tree.rs:152-154`).
- **Contract:** brief D5 ("every existing guarantee has to hold per file")
  and the EXIT4-B brief's question "can a legitimate push fail spuriously?"
  The R5-02 ruling covers "a displaced path that reappeared mid-push". Here
  nothing reappeared.
- **Scenario (reproduced, probe 2):** home's filesystem folds case (APFS
  default). The leaf renames `README` to `readme`, a legitimate edit, so the
  push lists `Create readme` and `Delete README`.
  1. The send of `readme` commits over the same directory entry: its old
     inode is hard-linked into `run-N/readme`, and the name on disk stays
     `README`.
  2. The delete of `README` then reaches `place()`, where `run-N/README`
     resolves to `run-N/readme`. That is not the same inode as the file now
     at `README`, so it returns "this transfer kept it already, and
     something is there again (put back while the transfer ran)".
  3. Every later attempt repeats this, and apply stops at the first unit
     that does not finish, so no later unit of that sync runs.

  Base 6ef41d0 took the "already kept" branch instead. It deleted home's
  fresh copy (`remove_tree(abs)`), failed verification once, and converged
  on attempt 2. The leaf still held the bytes. The new code is fail-closed
  and loses nothing, but it never converges, and the message points at a
  concurrent writer that does not exist.
- **Exposure:** needs a case-folding home, such as a macOS home. The fleet's
  current home is believed to be Linux (not verified here). The leaf side
  already has `spelled_otherwise` and guardrail 4 for this class.
- **Fix:** the simplest correct option is a plan-time refusal with a clear
  remedy. When home folds case, refuse a push or push half whose change list
  holds a create and a delete that are equal under case-folding, naming both
  paths (guardrail 4's push-side twin, and part of PLAN's F7 case work).
  Alternatively, make home's `delete` treat a path whose on-disk entry is an
  inode this transfer just wrote, under another spelling, as already done.
  That mirrors `receive_guard::spelled_otherwise`. Either way, add the probe
  as a test, and reword `place()`'s message so it does not assert a
  concurrent writer when one is only one possible cause.

### E4B-02 — minor (test gap) — SAFETY: yes (the guard protects data; the code is correct) — the pull half's "landed as sent" check is untested

- **Where:** `src/plan/files_record.rs:107-113`, specifically
  `if !landed(sent, l)` at `:109`.
- **Contract:** PLAN rev 25 Apply step 5 ("every path a half wrote must now
  be what it sent, or the unit stops interrupted") and R0-01. Brief
  Acceptance: "each guardrail in D5 still holding per file".
- **Scenario (reproduced, probe 1 plus mutant M20b):** with the check
  disabled, the whole lib suite passes (980/980). Disabling it allows this:
  1. A leaf edit lands on a file the pull half just wrote, before the
     unit's manifests are re-read, which takes seconds on a large unit.
  2. The edit is recorded as the leaf's baseline entry. The record is
     "exact" because the hash was taken after the edit and matches.
  3. The next sync takes the fast path, and home's next change pulls whole
     over the edit with no question and no backup.

  The real code stops the unit, and the next plan asks. The push-side twin
  (M20) is killed by `a_pushed_file_not_as_sent_stops_the_unit`. Nothing
  exercises the pull side, because `a_home_edit_after_a_file_was_pulled…`
  edits home, not the leaf.
- **Fix:** add the probe as a test in `apply_files_late_tests.rs`. Rewrite
  the leaf's `pulled.txt` at home's `Rehash`, then assert all of:
  - the outcome is `Interrupted`, naming `pulled.txt` as "not what was
    sent";
  - both markers are kept;
  - after a further home edit, the next plan is `PerFile{resumed,
    conflicts:[pulled.txt]}`;
  - the leaf's edit is intact after `--yes`.

  Re-run M20b to confirm the test kills it.

### E4B-03 — nit — SAFETY: no — PLAN says a copy is kept 14 days "from when it was kept"; it is kept 14 days from when its run was made

- **Where:** `docs/PLAN.md:584-585` (rev 25 rule 1), against
  `src/plan/apply_files.rs:112-115` and `src/plan/apply_backup.rs:40-43`.
- **Detail:** the run is made, and named, when the attempt begins, before
  the push half, which on a large unit can take minutes to hours. Only then
  is the copy kept. Retention is therefore 14 days minus the push-half time.
  That matches ruling #3 ("named for its creation time") and the brief
  ("14 days from its own creation"), so only the PLAN sentence is
  imprecise.
- **Fix:** reword to "…so a copy is kept at least 14 days from when its
  attempt began". Alternatively, create the run lazily at the first keep, a
  larger change the ruling does not ask for.

## Checked and sound (D5, per item)

- **Home push backup for the push half:** fenced iff the push half moves or
  this host's marker is there. Home refuses push data without its marker
  (`push_run_dir`). Every replace and delete goes through
  `keep_beside`/`keep`.
- **Leaf backups (ruling #3):** a fresh run per attempt with a take, created
  with `create_dir` (never reused), `<when>-n` within a second, never an
  earlier run on resume. It is journaled before its first copy whatever
  follows, kept by `.dirs` notes and copies only under taken paths
  (`keep_only`), retained by its own name, and spared while a marker names
  it (bookkeeping only). The whole-take path does the same (`leaf_backup`
  plus `named_in`).
- **Keep failure fails the unit before the path is replaced:** the commit
  order is `guard` → `keep_old` → rename, `displace` precedes remove, and a
  journal failure stops the keep.
- **Markers:** the leaf marker comes first, is version 2 / `per_file`, keeps
  the first start across attempts, names the latest take's run or keeps an
  earlier one, and is cleared only after `Settle`. Home's marker is cleared
  by `Settle`. A whole take of home's copy ends home's push marker via
  `replaced_push`.
- **Resume at every stop point:** re-decided per file, never whole and never
  a conflict for what moved. A stale leaf copy is never pushed over home's
  newer file: home's change makes the path a pull, a conflict or a kept
  copy. Take → stop → re-edit → resume → re-take keeps both copies, each in
  its own run, both journaled.
- **Guardrail 1:** nested repos and worktrees are excluded from both walks.
  A directory holding one is kept, never forced, so it fails closed if
  replaced.
- **Guardrail 6 per file on resumed pull halves:** applies, with taken files
  exempt because they are kept. **4 and 5** apply per half.
- **Unserved paths:** a per-file marker over an unserved unit is a conflict,
  never a whole resume. F5 "Remove excludes repos" uses the unserved spec,
  and `baseline::remove` drops the sidecars.
- **Rolled-back push:** `PerFile` and resume per file are held as a conflict
  until `--accept-rollback`.
- **`Settle.changes` is the push half only.** `Interrupted` reports the push
  half first, and home records only `Push` runs.
- **Every push run reported on every error path after the halves:**
  `finish` errors, `missed`, `Agree` and `Settle` (M25 killed). A whole push
  failing after its transfer is the documented exception.
- **Baseline hash only when exact, without wedging:** kept directories are
  recorded as they are, same-bytes pairs as compared, and alike paths as
  now. Only skipped conflicts and moved paths force `unresolved`.
- **Crash points between sidecar, `Agree`, baseline and prune:** all leave
  the old pair or the new one, plus the per-file marker, and resume per
  file.
- **Receiver-kept directories:** counted as landed on either half.
- **Abort and lease:** nothing is written once the abort is raised before
  the marker, the pull half does not begin under an abort, and a lease lost
  before `finish` stops the unit `Interrupted`.
- **Same-bytes pairs at apply:** carried, not re-read. A changed pair
  becomes a conflict again, the plan changes and nothing is written.
- **Progress counters:** run over both halves against both totals.
- **Home R5-02:** a path that reappears after a kind-change displacement is
  left alone and fails (M5 killed). The one spurious failure I found is
  E4B-01.

## Severity Summary

- **Critical:** none.
- **Major:** none.
- **Minor:**
  - E4B-01 (`src/native/backup_place.rs:87-94`; correctness, not safety).
  - E4B-02 (`src/plan/files_record.rs:109`; a test gap on a safety guard).
- **Nit:** E4B-03 (`docs/PLAN.md:584-585`).

## What's Done Well

- The push half physically cannot write home without `BeginPush`. The fence
  is home's admission rule, not a leaf convention.
- Owner ruling #3 is implemented simply. `create_dir` claims a run, a lazy
  `Named` line is written once under a mutex, and the `.~N` and reuse
  machinery is deleted rather than left beside it.
- `place()` turns the old silent `remove_tree` on a second keep into a
  loud, non-destructive failure. E4B-01 is that rule meeting a case-folding
  alias, not a hole in it.
- The tests are requirement-named, and 25 of 26 targeted mutants die. The
  keep tests assert exact run contents, journal lines and sweep ages
  (`a_copy_kept_late_is_kept_14_days_from_its_own_keep`).
