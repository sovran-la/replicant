# Review R6: bounded re-review of fix round F6 (loose-per-file-20261203)

Date: 2026-12-05. Follow-up to [loose-per-file-r5.md](loose-per-file-r5.md),
[loose-per-file-exit3-a.md](loose-per-file-exit3-a.md) and
[loose-per-file-exit3-b.md](loose-per-file-exit3-b.md).

## Summary

F6 replaces the reused leaf run and `.~N` naming with two rules. Every
attempt that keeps a copy keeps it in a fresh run named for when the run was
made. The run is named in the leaf's journal before its first copy goes in.
Both the leaf and home now fail loudly when one transfer keeps the same path
a second time. The code matches the owner's 2026-12-04 #3 ruling.

All seven prior findings are resolved, and all six briefed mutants plus two
re-checked ones are killed by targeted tests. All gates are green.

There is one new finding, R6-01 (minor, not SAFETY), with a reproduced
trigger. A resumed **whole** take reports and journals its own fresh run even
when that run is empty. The leaf's copy is in the first attempt's run, which
only the journal names. So the CLI line points the person at an empty
directory. It is the whole-take twin of E3B-01, and F6 introduced it: before
F6, a resume reported the marker's run, which held the copy. There is also
one nit (R6-02, PLAN wording).

**New correctness or safety issues: yes.** R6-01 is minor and not SAFETY: no
kept copy is lost, swept early, or left out of the journal. A report names
the wrong run.

## Scope and Evidence

- **Reviewed:** commit `28f01678df3a63a9e0256663091640105a0afdb0`, i.e.
  `git diff cf91b0014e38a25bce29e756ba94175650d14024 28f01678df3a63a9e0256663091640105a0afdb0`.
  The source of cf91b00 equals 6bdb1b5.
- **Where:** a detached worktree at 28f0167, outside the main checkout,
  with `CARGO_TARGET_DIR=…/target-r6`.
- **Uncommitted inputs:** none. The main checkout had two untracked loop
  files, `docs/loops/loose-per-file-20261203/journal.md` and `state.md`. I
  read `state.md` for the rulings; neither was review input.
- **Contract:**
  - `docs/loops/loose-per-file-20261203/brief.md`;
  - `state.md`, "Owner decisions during the run", 2026-12-04 #3 (F6);
  - findings R5-01..03, E3A-01 and E3B-01..03;
  - `docs/PLAN.md` at 28f0167.
- **Independence:** I formed findings from the ruling, the prior reports and
  the code before I read `f6-report.md`. The fixer's account matches the
  code. The fixer did not mention R6-01.
- **Scope:** as briefed.
  - Run naming and uniqueness, and `run_made` (`apply_backup.rs`).
  - The sweep (`leaf_sweep.rs`).
  - `place`, `name_run`, the journal line before the first keep, the
    second-keep error, the same-inode case and the parent-not-a-directory
    case (`backup.rs`, `backup_place.rs`).
  - `named_in` (`transfer*.rs`).
  - `apply_files.rs`, and the whole take in `apply_unit.rs`.
  - Home's receive paths for R5-02.
  - PLAN text against the code.

### Commands and results

| Command (worktree, target-r6) | Result |
|---|---|
| `cargo fmt --check` | exit 0 |
| `cargo clippy --all-targets -- -D warnings` | exit 0 |
| `cargo test --all-targets` | exit 0. lib: 987 passed, 0 failed, 1 ignored (194 s). Other targets: 2 passed. |

### Mutants (applied in the review worktree, `cargo test --lib --no-fail-fast` unless noted; each reverted with `git checkout -- src`, and the tree verified clean afterwards)

| ID | Mutation | Result: tests that fail on the mutation |
|---|---|---|
| M1 | Journal line written **after** the keep, in both `keep_beside` and `keep` | **Killed** (2): `once_tests::a_run_that_cannot_be_named_keeps_nothing`, `keeps::a_take_whose_copy_cannot_be_kept_stops_and_leaves_the_leafs_copy` |
| M2a | Per-file take reuses the marker's run (`apply_files.rs:114`) | **Killed** (5): `keeps::a_copy_kept_late_is_kept_14_days_from_its_own_keep` (R5-01), `a_resumed_take_keeps_the_newer_edit_in_a_run_of_its_own` (E2B-01), `every_take_keeps_its_copy_in_a_run_of_its_own`, `a_take_whose_copy_cannot_be_kept…`, `resume::a_stopped_pull_only_unit_leaves_no_marker_on_home` |
| M2b | Whole take reuses the marker's run (`apply_backup.rs:34`) | **Killed** (2): `keeps::a_whole_take_after_a_per_file_one_keeps_the_newer_edit_in_its_own_run`, `resolve_tests::an_interrupted_resolved_pull_resumes_into_a_run_of_its_own` |
| M3a | Sweep by marker only: the age check is dropped, so every unnamed run goes | **Killed** (3): `sweep::a_second_run_of_one_second_is_aged_by_its_name`, `sweep::runs_older_than_the_keep_go_and_newer_ones_stay`, `keeps::a_copy_kept_late…` |
| M3b | Sweep by age only: the open-marker spare is dropped | **Killed** (3): `sweep::a_run_an_open_marker_names_is_never_swept`, `backups::a_run_an_attempt_kept_a_copy_in_is_named_whatever_follows` (E3B-02), `keeps::a_copy_kept_late…` |
| M4 | Second keep silently `Ok(None)` (the R5-02 shape) | **Killed** (5): both `once_tests` second-keep tests, `backup::tests::keeping_beside_leaves_the_path_and_links_or_copies_it`, `receive::backup_tests::a_path_put_back_after_a_kind_change_moved_it_is_left_alone`, `receive::backup_tests::with_a_backup_what_is_replaced_or_deleted_is_renamed_into_it` |
| M07 | `sync_again` view: the pull half is replaced by the push half (`cargo test --all-targets per_file_`) | **Killed**: `cli::sync::tests::files::again::a_per_file_pull_half_whose_deletions_changed_is_shown_again` |
| M17 | `!target_moved(&f.pull.target, …)` removed (`cargo test --lib edited_after_the_plan`) | **Killed**: `moved::a_taken_leaf_file_edited_after_the_plan_stops_the_unit` |

**Unrelated failures in mutant runs.** Every full mutant run also failed
`native::transfer::limits_tests::a_push_deleting_80k_paths_completes` and
`a_push_making_90k_directories_completes`. Both failed with "still not done
after 240s: timed out waiting on channel". The machine was under heavy
shared load (load average 63 from other reviewers' runs). Both tests passed
in the gate run on the unmutated tree, and neither touches the mutated code.
I count them as load timeouts, not kills, and attribute no mutant to them.

I did not re-run M18 (the push-half `target_moved`). The fixer reports it is
killed by `moved::a_taken_home_file_edited_after_the_plan_stops_the_unit`,
which exists and passes.

### Probe (temporary test in the review worktree; removed)

`r6_probe_whole_resume_reports_its_own_run`, added to
`apply_resolve_tests.rs`. It reproduces R6-01:

- **Setup:** the `conflicted()` bed, `take("work/r", Take::Home)` with
  `How::WritesThenFails`, then `yes()`.
- **Output:**
  ```
  first: Interrupted { rel: "work/r", why: "remote: injected: home's manifest after the transfer", journaled: true }
  first run holds scratch: true
  second: Done
  own …/backup/resolved/20261205T202019Z-2/work/r entries 0 journaled false
  first run journaled true
  ```
  This also shows that `<when>-2` uniqueness works within one second.

### Attacks attempted that found nothing

- **Spurious R5-02 failures on home.** I checked whether any legitimate
  single transfer reaches a second keep of one path.
  - A kind change: `replace` displaces the path, so `commit` finds nothing.
  - A dir→file change: `under` is deleted and kept, `remove_dir` runs, and
    the file arrives on an absent path.
  - A file→dir change: the run holds the file, and new children never
    exist.
  - `delete` skips missing paths. Hard-linked unit paths have distinct
    names. Each path is sent once across connections.
  - `begin_push` opens a fresh `run-n` per `BeginPush`.

  None of these is a second keep. `home_backup::kept()` and rollback still
  see run names as unit paths, because no suffixing remains (grep for
  `.~N`, `Ledger`, `reused()` and `MOST`: none in `src`).
- **The journal line under concurrency.** `Arc<Named>` is shared by the
  pull's workers. The mutex is held across the append, so no worker keeps
  before the line exists. `workers_name_the_run_once` covers this.
  `ctx.journal()` resolves to the same file as `Dirs::journal()`
  (`<root>/journal.log`).
- **A kept copy left out of the journal.** Every `keep` or `keep_beside`
  that writes bytes calls `name_run` first. The same-inode `None` path writes
  no bytes, and the inode is already in this run under this name, which an
  earlier, journaled keep put there.
- **A run reused across attempts.** Per file: `run` is `new_backup` whenever
  `taken` is non-empty (`apply_files.rs:112-115`). Whole:
  - `leaf_backup` always calls `new_backup`.
  - The `open.is_none()` guard only decides whether the marker is written.
  - Dropping the EXB-01 re-put is safe: the per-file marker stays, so the
    next sync resumes per file (`a_whole_take_whose_settle_fails_keeps_the_per_file_marker`)
    and never runs a whole `Resume` that would need the marker to know it is
    a take.
- **`run_made` and the sweep.**
  - `compact()` contains no `-`.
  - `Path::starts_with` is component-wise, so `<when>` never spares
    `<when>-2`.
  - Malformed names (`-1`, `-02`, `-2-3`, `../../etc`) are not runs and are
    never swept (unit-tested).
  - Same-second runs of nested units (`work` and `work/personal/setup`) get
    distinct directories through `create_dir` on the last component.
- **Test ordering.** `runs_holding` sorts by path, which would put
  `<when>-2` before `<when>`. The E2B-01 tests call `next_second()` between
  attempts (`edit()`), so their `[a, b]` order assertions are not
  timing-dependent.

## Resolution table

| ID | Status | Evidence |
|---|---|---|
| R5-01 (major, SAFETY) | **Fixed** | A fresh run per attempt (`apply_files.rs:112-115`, `apply_backup.rs:22-43`), and `run_made` ages `<when>` and `<when>-n` (`leaf_sweep.rs:47`). Regression test `keeps::a_copy_kept_late_is_kept_14_days_from_its_own_keep`: first run aged 20 d, spared while named, swept after the take; the new run survives at +13 d and goes at +15 d. Killed M2a, M3a, M3b. |
| R5-02 (minor, SAFETY) | **Fixed** | `backup_place.rs:89-94` errors, and the path is left alone: `commit` returns before the rename and removes the temp. `receive::backup_tests::a_path_put_back_after_a_kind_change_moved_it_is_left_alone` covers the link, the file, and the no-put-back control. No suffixing on home. Killed M4. I found no legitimate push that now fails (see the attacks above). |
| R5-03 (nit) | **Fixed** | There are no suffixes left, so a name at `NAME_MAX` is kept as is in each attempt's own run (`once_tests::a_name_at_the_length_limit_is_kept_by_each_attempt`). |
| E3A-01 (minor, test) | **Fixed** | `again::a_per_file_pull_half_whose_deletions_changed_is_shown_again` and its push twin. M07 re-applied and killed. |
| E3B-01 (major) | **Fixed for per-file**, with a whole-take follow-on (**R6-01**) | The run is named in the journal before its first keep (`backup.rs:158,204`, `backup_place.rs:100-120`). `backups::a_run_an_attempt_kept_a_copy_in_is_named_whatever_follows`, `report::a_whole_take_under_a_per_file_marker_names_its_run_in_the_journal`, and `keeps::take_cut_at_agree` (a journal line from an attempt that then fails). Killed M1. |
| E3B-02 (minor, test) | **Fixed** | The same test asserts the marker still names the run after a cut resume that takes nothing, and that `sweep(+365 d)` removes 0. Killed M3b. |
| E3B-03 (minor, test) | **Fixed** | `moved::a_taken_leaf_file_edited_after_the_plan_stops_the_unit` and `…home_file…`. M17 re-applied and killed. M18 not re-run (see above). |

### Ruling 2026-12-04 #3, item by item

| Item | Holds? |
|---|---|
| Fresh run per attempt that keeps, never an earlier one | Yes (M2a, M2b) |
| Run name = true age; existing sweep unchanged | Yes. The age is the attempt's start, not the keep; see R6-02 for the PLAN wording. |
| No `.~N`, no stamp | Yes (grep) |
| A second keep of a path in one attempt fails loudly | Yes, leaf and home (M4) |
| The run is named in the leaf's journal when its first copy is kept, whatever the outcome | Yes. The line is written before the bytes (M1). A journal that cannot be written stops the keep. |
| Markers are only bookkeeping | Yes. The marker spares the run in the sweep and marks a whole resume as a take. |
| PLAN updated first, dead code deleted | PLAN matches the code apart from R6-02. No dead code was found. |
| R5-02 on home: left alone, fails loudly, no suffixing | Yes |
| Tests for E3A-01, E3B-02, E3B-03, R5-03 | Present, pass |
| Regressions: the R5-01 sequence, the E2B-01 sequence, a journal line from a failing attempt | Present, pass, and killed by the mutants above |

All prior findings are resolved. R6-01 is new.

## New findings

### R6-01: minor, not SAFETY: a resumed whole take reports, and journals to home, its own empty run instead of the run holding the leaf's copy

- **Where (28f0167):**
  - `src/plan/apply_backup.rs:33-35`: a resumed whole take always makes a
    new run.
  - `src/plan/apply_unit.rs:250-255`: `detail` gets ` backup:<run>` and
    `applied.backup = backup`, whether or not this attempt kept anything.
  - `src/cli/render_sync.rs:142-151` prints "`<rel>`: what this pull
    replaced here is kept in `<run>`".
- **Requirement:**
  - Rev 22: "taking home's is a pull, which the leaf backs up …". The report
    line is that promise to the person.
  - E2B-05 and E3B-01 as built for per-file units: the report names this
    attempt's run only if it took something, and an earlier attempt's run is
    found by its journal line.
  - PLAN rev 25, Apply step 4: "the unit's report names no backup … a run
    an earlier attempt kept a copy in is in the journal already".

  F6 applied this to per-file units but not to whole takes.
- **Scenario (reproduced, probe above):**
  1. Repo `work/r` is a conflict, and the person takes home's copy.
  2. The transfer writes everything, keeping the leaf's `scratch.txt` in run
     A, which is journaled. Then home's verification fails: `Interrupted`.
  3. The next `sync` resumes. Nothing is left to replace, so the resume
     keeps nothing in its fresh run B.
  4. The outcome is `Done`. The report says "work/r: what this pull
     replaced here is kept in …/B/work/r", and home's journal detail says
     ` backup:…/B/work/r`.
  5. B is empty and not in the leaf's journal. The leaf's work is in A.

  Before F6, the resume reported A, which the marker named and which held
  the copy.
- **Impact:**
  - The person is directed to an empty directory. The real copy is
    findable only by reading the leaf's journal.
  - Every resume, and every whole take that replaces nothing, also leaves
    an empty `<when>[-n]/<rel>` directory for 14 days.
  - No bytes are lost, the sweep is not affected, and A is journaled.

  The trigger is common: any whole take cut after its transfer (verify,
  `Agree`, `Settle`, a lost lease).
- **Fix:** make the whole take match per-file.
  - Report a run, and put ` backup:` in the detail, only when this attempt
    kept something in it. For example, `backup.filter(|d| holds_anything(d))`
    with a non-empty `read_dir` that ignores `backup::is_unfinished`. Or have
    the transfer return whether `name_run` fired: `Named.done` already
    records exactly "this run holds a copy".
  - Optionally remove the empty run directory.
  - Add the probe as a test: assert `applied.backup == None`, no
    ` backup:` in the detail, and that `journaled(A)` holds A's copy.

### R6-02: nit, not SAFETY: PLAN says a copy is kept 14 days "from when it was kept"; the code keeps it 14 days from when its attempt began

- **Where:**
  - `docs/PLAN.md` "Conflicts", rule 1 ("a copy is kept 14 days from when
    it was kept"). The rev 25 line says the same.
  - The code: `apply_files.rs:112-115` and `apply_backup.rs:39-43` make and
    name the run before the push half and the pull transfer.
- **Scenario (by inspection):** the per-file run is made before a long
  push half and pull, and its copies are kept hours later. The sweep reads
  the run's name, so those copies can be swept up to that many hours before
  14 days from their keep.
- **Impact:** nil in practice. The ruling defines the name as the creation
  time, and the code matches the ruling. Only the PLAN sentence overstates
  it.
- **Fix:** reword to "14 days from when the attempt that kept it began". Or
  make the run lazily in `name_run` at the first keep, which would also
  remove R6-01's empty runs. That is a larger change.

## Checklist Results

### 1. Panic & Crash Paths
No issues found in the diff.
- `name_run` uses `lock().unwrap_or_else(into_inner)`.
- `run_made` parses with `ok`/`filter`.
- `new_run` is bounded by `MOST_RUNS` with a loud error.
- No new indexing or casts.

### 2. Concurrency & Thread Safety
No issues found.
- The `Named` mutex serializes the first-keep line across the pull's
  workers.
- `place` is lock-free now. That is safe because each path is kept once
  per transfer, and `create_dir_all` tolerates races.
- Runs are claimed with an atomic `create_dir`.

### 3. Resource Management
R6-01: empty run directories, swept after 14 days. No leaked handles.

### 4. Error Handling & System Boundaries
No issues found.
- A journal that cannot be written fails the keep with context.
- `named_in` missing with a backup present is refused.
- The second-keep and parent-not-a-directory messages say "could not back
  up `<rel>`" and why.

### 5. Input Validation & Security
No issues found.
- `run_made` rejects non-canonical names.
- A parent held as a file or link fails and is never followed (unit test).
- No new capabilities beyond the existing journal and backup directory
  writes. `write_set_allowed.rs` is updated for the one new `create_dir(`.
- No dependency changes.

### 6. Semantic Correctness
R6-01 (whole-take report), R6-02 (PLAN wording). Everything else matches the
ruling, item by item.

### 7. Architecture & Design
No issues found. The model is simpler than F5's: no ledger, no reused mode,
no suffix allocation. The on-disk run is the record across connections.

### 8. Test Quality
No issues found in the new tests, and the briefed mutants are all killed.
- The changed assertions in `receive_backup_tests` and `backup_tests`
  follow from the ruling's second-keep rule.
- Gap: R6-01 has no test (the existing whole-resume test does not check the
  reported run's contents).

### 9. Code Organization
No issues found. Files are under 300 lines (the largest touched is
`backup_once_tests.rs`, 254). Stale comments were updated, and the dead code
is gone.

## Severity Summary

- **Critical:** none.
- **Major:** none.
- **Minor:** R6-01: `src/plan/apply_unit.rs:250-255`,
  `src/plan/apply_backup.rs:33-35`.
- **Nit:** R6-02: `docs/PLAN.md` "Conflicts" rule 1 and the rev 25 line.

**New correctness or safety issues: yes.** R6-01, minor, not SAFETY.

## What's Done Well

- The fresh-run model removes a whole class of bookkeeping: the ledger,
  `.~N`, and the reused mode. Each removal is backed by a mutant-killing
  test.
- The journal line goes in before the bytes, under a shared mutex, and a
  journal that cannot be written stops the keep. That is the right order
  for "discoverable whatever the outcome".
- R5-02 is fixed with no shared state across connections: the run on disk
  is the ledger.
- The regression tests reproduce the exact review sequences (R5-01, E2B-01,
  E3B-01/02/03, E3A-01), not just their shapes.
