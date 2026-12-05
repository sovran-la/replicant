# F6 report: simplify the leaf backup model, plus remaining fixes (loose-per-file-20261203)

Base: `bsneed/loose-per-file` at cf91b00 (source = 6bdb1b5). All changes are uncommitted; the coordinator owns git. I made no git writes. Every mutant was applied to a working file, run, and reverted by copying back a saved original. Each restore was checked with `cmp`, and the final tree was checked with `git status`/`git diff --stat`. I did not touch `docs/loops/**` or `docs/reviews/**`.

## Order of work
1. `docs/PLAN.md` first: the two rules went into the rev 25 changelog line, rev 22 "Conflicts", rev 25 Apply steps 2 and 4, rev 25 Resume, and "Journal". The superseded text came out: `.~N`, run reuse on resume, and the EXB-01 marker re-put.
2. Code.
3. Tests and mutants.

## The model as built

### Rule 1: a fresh run for every attempt that keeps
- **Where runs are made:** `src/plan/apply_backup.rs`.
  - `new_backup` → `new_run` (`:47`) makes `backup/resolved/<when>/<rel>`, where `<when>` is `timefmt::compact(now)`.
  - The run is claimed with `create_dir` on its last component. If that already exists (`AlreadyExists`), it tries `<when>-2`, `-3`, … up to `MOST_RUNS = 1000`, then fails loudly.
  - So two attempts in the same second never share a run, and nothing already on disk is ever taken over.
- **How the sweep ages a run:** `run_made` (`:74`) parses `<when>` or `<when>-<n>` (n ≥ 2, no leading zero) to the second the run was made. `leaf_sweep.rs:47` uses it in place of `parse_compact`.
  - The 14-day rule and the "an open marker's run is spared" check are unchanged.
  - A run's name is its true age, so a copy is kept 14 days from when it was kept.
- **Per-file take** (`src/plan/apply_files.rs:112`): `run` is a new run when `taken` is non-empty, else `None`.
  - The pull gets `backup: run`, plus `named_in: Some(ctx.journal())` (`:181-183`).
  - `Halves.backup = run` (`:207`), so the report names this attempt's run only.
- **Whole take** (`apply_backup.rs:22` `leaf_backup`): a new run when the decision is `Resolved{take: Home}`, or when the open marker names a run.
  - The marker's run is still the flag a resumed whole take uses to know it is a take.
  - A resume never writes into an earlier run.
- **What a marker carries now:**
  - A whole take's marker is written once, naming the first attempt's run (`apply_unit.rs:126`). It is never re-put.
  - The per-file marker names this attempt's run when it takes, else keeps naming the earlier attempt's run (`apply_files.rs:124`).
  - Both are bookkeeping only: the sweep spares the named run while the marker is open, and a whole-take resume knows it is a take. Nothing depends on the marker to find a copy.

### Rule 2: the run is named in the leaf's journal at its first keep
- **The leaf journal is the established one.**
  - `Dirs::journal()` = `<root>/journal.log`. The leaf daemon already writes `sync` and `backup-sweep` lines there (`leaf.rs`, `leaf_sweep.rs`).
  - `LeafCtx::journal()` (`src/plan/ctx.rs:43`) derives it from `state_dir` the same way `backup_dir()` does.
  - No new journal was invented.
- **How a run gets named:**
  - `Transfer` gains `named_in: Option<PathBuf>` (`src/native/transfer.rs:60`).
  - The leaf pull (`transfer_run.rs:158`) builds `Backup::new(run).only(taken).named_in(journal, me, unit)`.
  - A backup with no journal is refused (`Err`), so a run that cannot be named never keeps anything.
- **The line itself:** event `backup`, host = the leaf, path = the unit. The detail is `what this sync replaces is kept in <run dir>` (`backup_place.rs:53` `named_line`).
- **When it is written:** `Backup::name_run` (`backup_place.rs:100`) writes it once per run.
  - It runs under a mutex shared by the backup's clones, which are the pull's workers.
  - It runs after `place` says a copy is needed, and *before* any link, rename or copy.
  - So the run is named before it holds bytes, whatever the attempt does next.
  - If the journal cannot be written, the keep fails ("could not back up X: its run could not be named in the journal"), and with it the unit, before the path is replaced.
- **Runs that keep nothing:** a run that ends up holding nothing gets no line. It stays empty and is swept after 14 days. That was already rev 22's behaviour for a pull that replaced nothing.

### One run per transfer, a second keep is loud (E2B-01 invariant, R5-02)
`Backup::place` (`backup_place.rs:66`) no longer has a ledger or a reused mode. Both the leaf's and home's runs belong to one transfer, so:
- **Final name not held:** the path is kept there.
- **Final name held by the very file** (same dev/inode: a hard link a rename never replaced): `None`. Nothing is lost; `keep` removes the path and `keep_beside` does nothing.
- **Final name held by anything else:** `Err("… this transfer kept it already, and something is there again (put back while the transfer ran); it was left alone")`.
  - This is a second keep of one path in one transfer.
  - Legitimate single-transfer visits never reach it, because the receiver only keeps a path that is present:
    - a kind change displaces `x`, then the commit finds nothing there;
    - `delete`/`replace` skip a missing path;
    - directories are never kept.
- **A parent held as a file or link:** `Err("… not a directory")`. The link is never followed, as review p08 requires.

### Deleted as dead
- In `backup_place.rs`: `Ledger`, the `moved` map, `free`, `MOST`, and `.most()`.
- In `backup.rs`: `Backup::reused()` and the `Arc<Mutex<Ledger>>`.
- The `.~N` naming.
- `src/native/backup_reused_tests.rs` (10 tests of the removed behaviour). It is replaced by `backup_once_tests.rs`.
- The EXB-01 marker re-put (`Some(m) if m.backup.is_none() && backup.is_some()` in `apply_unit.rs`). It is redundant: the run is found through the journal.
- Stale comments: `backup.rs` module doc, `dirty.rs:6-10`, `diff_files.rs:214-217`, `marker.rs` `backup` doc, `leaf_sweep.rs` module doc, `apply_files.rs` module doc, `apply_files_finish.rs` `Halves.backup` doc.

### Write set
`src/write_set_allowed.rs` adds `plan/apply_backup.rs` `create_dir(` ×1, which claims the run. Nothing else in the write set moved. The journal append is through `Journal::append`, which is already listed.

## Per finding

### R5-01 (major, SAFETY): fixed by rule 1
- **Change:** `apply_backup.rs` (`new_run`, `run_made`, `leaf_backup`), `apply_files.rs:112-124`, `apply_unit.rs:122-139`, `leaf_sweep.rs:47`.
- **Regression test:** `plan::apply::tests::files_tests::keeps::a_copy_kept_late_is_kept_14_days_from_its_own_keep`.
  1. The first attempt keeps L1 (cut at `Agree`).
  2. Its run is aged 20 days: the `<when>` dir is renamed and the marker pointed at it.
  3. `sweep(now)` → 0. The open marker spares it.
  4. L2 is edited and the resume takes home's copy → Done, with L2 in a new run B.
  5. `sweep(now)` → 1: the first run is gone, 20 days after its keep.
  6. `sweep(now + 13 d)` → 0, and B still holds L2.
  7. `sweep(now + 15 d)` → 1, and B is gone.
- **Mutants:**
  - **MR1** (per-file resume reuses the marker's run) fails this test and 4 others. Under the new model, reuse cannot keep the second copy at all: the resume stops `Interrupted` with "…kept it already…". So the data is never silently at risk, but the take never completes.
  - **MR7** (sweep reads only plain `<when>` names) fails `a_second_run_of_one_second_is_aged_by_its_name`.
- **Pre-fix evidence:** R5's own probe on 6bdb1b5 (1 removed, L2 gone). This test cannot run on 6bdb1b5 as written, because the old code writes no journal line and `take_cut_at_agree` asserts one.

### E2B-01 sequence: still passing under the new rules
- `keeps::a_resumed_take_keeps_the_newer_edit_in_a_run_of_its_own`: take, stop before the baseline (cut at `Agree`), re-edit, resume, take again. Run A holds L1, run B holds L2, A ≠ B, `runs_holding == [A, B]`, and both are journaled.
- `keeps::every_take_keeps_its_copy_in_a_run_of_its_own`: three attempts, three runs (L1/L2/L3), untaken files never kept.
- The whole-take twin, `keeps::a_whole_take_after_a_per_file_one_keeps_the_newer_edit_in_its_own_run`: guardrail 6 blocks first, then `--confirm-delete`; A holds L1 and B holds L2.
- `keeps::a_take_whose_copy_cannot_be_kept_stops_and_leaves_the_leafs_copy`: the journal is made read-only, so the run cannot be named. The result is `Interrupted` with "could not back up both.txt … named in the journal". L2 is intact, the run holds nothing unnamed, and the per-file marker is kept. Once writable, the next take keeps L2.

### Rule 2 / EXB-01 / E3B-01 (major): fixed by rule 2
- **Change:** `backup_place.rs:31-117` (`Named`, `name_run`, `named_line`), `backup.rs:136,158,204`, `transfer.rs:60`, `transfer_run.rs:158-171`, `ctx.rs:43`. `apply_files.rs:204-207`: the report names only this attempt's run; earlier runs are already journaled.
- **"Journal line from an attempt that then fails":**
  - `keeps::take_cut_at_agree` (used by 5 tests) asserts that the outcome is `Interrupted`, that `r.applied` is empty (no report names the run), and that the journal names the run.
  - `report::a_whole_take_under_a_per_file_marker_names_its_run_in_the_journal`: a whole take, `Agree` fails, the outcome is `Failed`. The marker is not re-put (`backup: None`), but the run is found by its journal line. The next take uses a run of its own, and every run holding bytes is journaled.
  - `backups::a_run_an_attempt_kept_a_copy_in_is_named_whatever_follows` is the E3B-01 scenario. Take, cut at Agree (journaled). Resume with no answer, cut again. Resume with no answer → `Done`, with `backup: None` and no marker. The journal still names the run holding the leaf's copy.
- **Unit tests** (`native/backup_once_tests.rs`):
  - `a_named_run_is_named_once_before_its_first_copy`: one line; a path outside `only` names nothing.
  - `workers_name_the_run_once`: 8 threads and 32 keeps give one line.
  - `a_run_that_cannot_be_named_keeps_nothing`.
- **Mutants:**
  - **MR3** (never write the line) → 12 tests fail.
  - **MR4** (write the line after the rename in `keep`) → `a_run_that_cannot_be_named_keeps_nothing` fails.

### E3B-02 (minor, test): fixed
- **Test:** `backups::a_run_an_attempt_kept_a_copy_in_is_named_whatever_follows`. After a resume that takes nothing and is cut again, the marker still names run A, and `sweep(now + 365 d)` removes 0.
- **Mutant:** MR8 (`backup: run.clone()`, which drops the earlier run when nothing is taken) → that test FAILS.

### E3B-03 (minor, test): fixed
- New `src/plan/apply_files_moved_tests.rs`, wired in `apply_files_tests.rs`.
- The `Faulty::on_call` hook fires on home's `Manifest{rel: work}` requests.
  - **`a_taken_leaf_file_edited_after_the_plan_stops_the_unit`:** take home's copy, and edit the leaf's `both.txt` at call 0 (the plan, after its leaf walk). Asserts `Failed` "changed since the plan", the edit intact, no markers, nothing pulled, nothing kept.
  - **`a_taken_home_file_edited_after_the_plan_stops_the_unit`:** take the leaf's copy, and edit home's copy at call 1 (apply's re-decide). Asserts `Failed`, the edit intact on home, and no push run.
  - An edit at call 1 on the leaf side came too late for the re-decide: the pull guard caught it as `Interrupted`. That is why the two tests edit at different points.
- **M17** (`!target_moved(&f.pull.target, …)` removed) → only the leaf test FAILS (976 passed, 1 failed).
- **M18** (the push half's check removed) → only the home test FAILS.

### E3A-01 (minor, test): fixed
- New tests in `src/cli/sync_again_tests.rs`, sharing the fixture `per_file_halves_changed_while_answering`.
  - The fixture: repo conflict `work/r` is answered `1`, and loose `work` is per file with no conflict (`a.txt` changed here, `b.txt` on home). A change is made while the person answers.
  - **`a_per_file_pull_half_whose_deletions_changed_is_shown_again`:** home deletes `c.txt`. Between "resolved:" and "Apply this plan?" the output shows `← here: 1 changed, 1 deleted` and `- c.txt`. `c.txt` is absent from the first plan, and it is deleted after `y`.
  - **`a_per_file_push_half_whose_deletions_changed_is_shown_again`:** the push twin. The leaf deletes `c.txt`, and the output shows `→ home: 1 changed, 1 deleted` and `- c.txt`.
- **Mutants on `sync_again.rs` `differs`:**
  - **M07** (the pull half left out of the view) → the pull test FAILS.
  - The push half left out of the view → the push test FAILS.
  - The M07 run also failed `bind_real_tests::one_ready_and_one_absent_fail_once_naming_only_the_absent_one`, the port-collision flake EXIT3-A and R5 recorded. It passed in the gate run.

### R5-02 (minor, SAFETY, home): fixed
- **Change:** `backup_place.rs:66-95`. On home, a held final name is now a loud error, not `Ok(None)`.
  - Home's run is opened empty per `BeginPush`, so anything it holds this push kept.
  - So `commit`/`symlink` (via `keep_old` → `keep_beside`) and `delete`/`replace` (via `keep`) leave a path that reappeared alone and fail that path.
  - There is no copy-suffixing on home, so `home_backup::kept()` still reads run names as unit paths.
  - Across connections this needs no shared ledger: the run on disk is the record.
- **Tests:**
  - `native::receive::backup_tests::a_path_put_back_after_a_kind_change_moved_it_is_left_alone` is R5's probe:
    - `replace(x, Symlink)` displaces H0;
    - H1 is written;
    - `symlink(x)` gives `Err` "…left alone";
    - x is still H1, the run still holds H0, and no temp is left;
    - the same holds for a file put back;
    - a kind change with nothing put back still goes through.
  - `backup_once_tests::a_path_another_connection_kept_and_was_put_back_fails_too`: two `Backup` instances over one run.
- **Mutant:** MR2 (held name → first copy wins silently, the old behaviour) → 5 tests FAIL, including the R5-02 receiver test.
- **Changed assertions, required by the ruling:**
  - `receive_backup_tests::with_a_backup_what_is_replaced_or_deleted_is_renamed_into_it` ended by writing `a` a second time in one receiver and expected first-copy-wins. It now expects the loud error, with `a` left as the transfer first wrote it ("new a").
  - `backup_tests::keeping_beside_leaves_the_path_and_links_or_copies_it` made the same change for `keep_beside`.
  - Both follow from the owner's rule that a second keep of one path in one transfer is a bug and fails loudly. No real transfer sends a path twice.

### Second keep of a path within one attempt
- `backup_once_tests::a_second_keep_of_a_path_in_one_transfer_fails_and_leaves_it` covers `keep_beside` and `keep`. In each case the path is left and the run's first copy stands.
- The very-file and link-parent cases are covered by `the_very_file_the_run_holds_is_not_kept_again` and `a_file_or_link_in_the_way_of_a_parent_fails_and_is_not_followed`.

### Same-second attempts
- `apply_backup_tests::runs_made_in_one_second_are_each_their_own` gives `<when>`, `<when>-2`, `<when>-3`, and another unit's run at plain `<when>`. Each parses back to the same second.
- `a_name_already_there_is_never_reused`.
- `run_made_reads_a_runs_name_and_nothing_looser` rejects `-1`, `-0`, `-02`, `-2-3`, `-x`, `-+2`, an empty suffix, and a missing time.
- The sweep tests are `a_second_run_of_one_second_is_aged_by_its_name` and the `-1` case in `what_is_not_a_run_is_left_alone`.
- **Mutant:** MR5 (`AlreadyExists` → reuse the dir) → 4 FAIL. Two of them are end-to-end tests whose attempts really land in the same second.
- **Mutant:** MR6 (a whole resume reuses the marker's run) → 2 FAIL (the resolve test and the whole-take twin).

### R5-03 (nit): moot
- Without `.~N`, no name is ever lengthened. A run holds the unit's own path components, which already fit NAME_MAX on the leaf.
- Pinned by `backup_once_tests::a_name_at_the_length_limit_is_kept_by_each_attempt`: a 255-byte name is kept by two attempts, each in its own run.
- PATH_MAX is a separate question. The run's prefix is longer than the unit's own path, so a path near PATH_MAX could fail to keep. That is pre-existing since rev 22, it fails loudly, and it is not tested.

### Other existing tests updated to the ruling
- `resolve_tests::an_interrupted_resolved_pull_resumes_into_the_same_backup` is renamed `…_resumes_into_a_run_of_its_own`. The resume's run differs from the marker's, every run holding bytes is journaled, and the leaf's work is in exactly one of them.
- `resume::a_stopped_pull_only_unit_leaves_no_marker_on_home`: the resume's own run holds the copy, and the first run (cut before any write) holds nothing and is not journaled.
- `report::a_whole_take_under_a_per_file_marker_names_its_backup_run` is replaced by `…_names_its_run_in_the_journal` (see above).
- The four F5 `keeps::` tests are replaced (see above).

## Gates (final tree)
`CARGO_TARGET_DIR=/Users/bsneed/work/.scratch-loose-per-file-20261203/target`, `/Users/bsneed/.cargo/bin/cargo`, run after the last edit:

| Command | Result |
|---|---|
| `fmt --check` | exit 0 |
| `build` | exit 0 |
| `clippy --all-targets -- -D warnings` | exit 0 |
| `test --all-targets` | exit 0. lib **987 passed**, 0 failed, 1 ignored; main 0 tests; real_binary **2 passed** |

The lib count is 977 − 10 (deleted `.~N` tests) + 20 new = 987.

No Tokio, no new dependencies: `Cargo.toml` and `Cargo.lock` are untouched.

Mutant runs used `cargo test --lib -- --skip limits_tests` (the two 80k/90k-path tests, which time out under load), with one full suite per mutant. All 12 mutants (MR1–MR8, M07, push-M07, M17, M18) were killed by the intended tests.

## Line counts of touched or new `.rs` files (all ≤ 300)
- **Native:**
  - backup.rs 229
  - backup_place.rs 122
  - backup_once_tests.rs 254 (new)
  - backup_tests.rs 196
  - receive_backup_tests.rs 247
  - transfer.rs 280
  - transfer_run.rs 215
  - transfer_compare.rs 205
  - tests_fixture.rs 184
- **Plan:**
  - apply.rs 262
  - apply_unit.rs 286
  - apply_backup.rs 90
  - apply_backup_tests.rs 68 (new)
  - apply_files.rs 236
  - apply_files_finish.rs 154
  - apply_files_tests.rs 174
  - apply_files_keeps_tests.rs 248
  - apply_files_backup_tests.rs 115
  - apply_files_moved_tests.rs 86 (new)
  - apply_files_report_tests.rs 221
  - apply_files_resume_tests.rs 246
  - apply_resolve_tests.rs 249
  - apply_tests.rs 224
  - ctx.rs 46
  - diff_files.rs 250
  - diff_xfer.rs 86
  - dirty.rs 59
- **Daemon:**
  - leaf_sweep.rs 66
  - leaf_sweep_tests.rs 144
- **Other:**
  - marker.rs 202
  - write_set_allowed.rs 245
  - cli/sync_again_tests.rs 123

## Files
- **Modified:**
  - docs/PLAN.md
  - src/cli/sync_again_tests.rs
  - src/daemon/leaf_sweep.rs
  - src/daemon/leaf_sweep_tests.rs
  - src/marker.rs
  - src/native/{backup.rs, backup_place.rs, backup_tests.rs, receive_backup_tests.rs, tests_fixture.rs, transfer.rs, transfer_compare.rs, transfer_run.rs}
  - src/plan/{apply.rs, apply_backup.rs, apply_files.rs, apply_files_backup_tests.rs, apply_files_finish.rs, apply_files_keeps_tests.rs, apply_files_report_tests.rs, apply_files_resume_tests.rs, apply_files_tests.rs, apply_resolve_tests.rs, apply_tests.rs, apply_unit.rs, ctx.rs, diff_files.rs, diff_xfer.rs, dirty.rs}
  - src/write_set_allowed.rs
- **New:** src/native/backup_once_tests.rs, src/plan/apply_backup_tests.rs, src/plan/apply_files_moved_tests.rs
- **Deleted:** src/native/backup_reused_tests.rs

## Todos and uncertainties
- **E2B-04** (`finish`'s lease check untested): still a todo by the earlier ruling. Not touched.
- **The rev 22 changelog line** (PLAN.md line 20) still says "named in the marker so a resume keeps writing into it". I left it as history. The rev 25 line says explicitly that its two rules replace it, and the living "Conflicts" text is updated. Edit line 20 too if changelog lines are meant to be rewritten.
- **Empty runs:**
  - A whole take's resume always makes a new run.
  - A per-file attempt makes one whenever it takes something.
  - The run is made at the start of the attempt, so an attempt that ends up keeping nothing leaves an empty, unjournaled run. The sweep removes it after 14 days, as rev 22 already did for such runs.
- **Journal append:** the backup's journal line is appended through its own `Journal::at(path)`, not the leaf daemon's `Leaf.journal` instance, so the in-process mutex is not shared. It relies on what `journal.rs` already relies on across processes: a single short `O_APPEND` write is atomic.
- **Home behaviour change (R5-02):** a push that would keep a path its run already holds now fails that path loudly instead of keeping the first copy silently. By the R5 invariant (one run per `BeginPush`), that only happens when something put the path back mid-push, or with a stale connection writing into its own earlier run.
- **Not verified:**
  - Linux; everything ran on macOS/APFS.
  - Real daemons; everything ran in-process.
  - EXDEV end to end. Covered only by the existing unit tests: the keep path through `copy_whole` is unchanged apart from `name_run` running first.
