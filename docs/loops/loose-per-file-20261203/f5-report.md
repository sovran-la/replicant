# F5 report — fix round after the second exit review (loose-per-file-20261203)

Base: `bsneed/loose-per-file` at 3d53200. All changes are uncommitted (the coordinator owns git). I made no git writes. Every mutant and pre-fix swap was reverted by copying back a saved file, and each restore was checked with `cmp`/`git diff`. The scratch save dirs are deleted; only `target/` and the earlier reports remain in the scratch dir.

## Baseline (before any change)
`cargo test --all-targets`: lib 959 passed, 1 ignored; 0-test target; real_binary 2 passed. Exit 0.

## E2B-01 design: keep/next-name and "already kept"

**Two kinds of run, two meanings of "already kept"**
- **Home's push run `run-<n>`** (`Backup::new`, the old behaviour). `open_run` opens it empty for one transfer, and several independent data connections write into it, each through its own `Receiver`/`Backup` (`home_data::serve_data` → `serve::receive`). So whatever the run holds, this transfer kept, and its first copy stands. That is what rollback needs: `home_backup::kept()` reads every name in the run as a unit path, so a `.~N` name must never appear there. An in-memory per-instance ledger could not cover home's other connections, which is why home does not use the reused mode.
- **Leaf resolved run `backup/resolved/<when>/<unit>`** (`Backup::new(d).reused()`, set in `transfer_run.rs:159`, the only pull backup site). A marker names this run, and each resume writes into it again. The pull uses one `Receiver`, shared by all its worker threads, so one `Backup` sees every keep of the transfer.

**How "this transfer" is told from "an earlier sync"**
- Each `Backup` has a `Ledger` behind `Arc<Mutex<_>>`, shared by its clones (`backup.rs:101`). It records each unit path this backup kept: `led.kept(rel)` runs only after a successful keep (`backup.rs:185`, `:239`).
- A path in the ledger is "already kept in this transfer": first copy wins (`keep_beside` does nothing, `keep` removes the path).
- Anything else the run already holds came from an earlier sync. In reused mode the current bytes are kept beside it instead.
- The ledger is matched on the exact path only. A path under a directory this transfer kept is placed like any other path. My first version matched ancestors too, and that broke the hostile-peer test p08 (`a_link_kept_in_the_backup_is_not_written_through`): it would have skipped home's "not a directory" refusal. Exact-only is simpler, and it never drops bytes.
- **The very file:** if the run's entry is the same `(dev, ino)` as the path (a hard link whose rename never happened, e.g. after a crash), it counts as kept, in both modes. That avoids a spurious copy on resume.

**Placement** (`backup_place.rs:75`, `Backup::place`)
- It walks the path's components inside the run.
- If the final name is held, or a parent name is held by something that is not a directory (a file or a symlink), reused mode takes the first free `<name>.~2` … `.~MOST` at that level (`free`, `:121`; `MOST = 9_999`, `:34`). "Free" is checked with `symlink_metadata`, so a real file called `x.~2` is skipped, never overwritten.
- When a parent is moved this way, it is remembered in the ledger (`moved`), so the rest of that tree in the same transfer goes under the same `p.~N/`.
- A symlink in the run is never followed. That replaces the old `real_parents` check.
- In own-run mode (home) the old behaviour is kept exactly: a final name already held means first copy wins, and a non-directory parent is an error.

**Fail loudly**
- `place` and the keep run under the ledger lock, so no two threads pick the same name, and a name checked free is still free at rename/link time.
- Every way a keep can fail returns `Err(Transfer("could not back up <rel> …"))` before the receiver renames over the path: no free name, a `symlink_metadata` I/O error, `create_dir_all`, the rename, the link plus the copy fallback, or the EXDEV copy.
- That error stops the transfer. A per-file unit becomes `Interrupted`, a whole take `Failed`/`Interrupted`, with the markers kept and the leaf's file untouched.
- `keep_beside`'s fallback order is unchanged: hard link, else a whole copy, else error.
- A name too long for the filesystem (`name.~N` past NAME_MAX) fails the same loud way. That is not tested separately.

**Sweep:** the run directory and the marker's path are unchanged, and the `.~N` copies live inside the run, so `leaf_sweep` still spares it. The new assertion in `a_third_take_keeps_its_copy_under_the_next_name` runs `sweep` a year later with the marker open: 0 removed, `both.txt.~2` still there.

**Restore/listing:** nothing reads leaf resolved runs by path. `leaf_sweep` removes whole runs only. Home's `kept()`/rollback reads home runs, which never get `.~N` names.

## Per finding

### E2B-01 (major, safety): fixed
**Changes**
- `src/native/backup.rs` (rewritten around the ledger: `reused()` `:143`, `keep_beside` `:169`, `keep` `:216`; module doc updated).
- New `src/native/backup_place.rs` (`Ledger`, `place`, `free`, `same_file`, module doc on both kinds of run).
- New `src/native/backup_copy.rs`: `copy_whole`/`copy_tree`/`remove_tree`/`is_unfinished`, moved out unchanged to keep `backup.rs` under 300 lines; public paths re-exported.
- `src/native/transfer_run.rs:159` adds `.reused()`.
- `src/plan/diff_files.rs:214-217`: the guardrail 6 comment now says why taken paths are exempt.
- `src/write_set_native.rs`: the allow-list follows the code that moved to `backup_copy.rs`. `fs::rename` is split 1+1; the counts are otherwise unchanged.
- `src/native/backup_tests.rs`: one import (`PermissionsExt`) that `backup.rs` no longer provides.

**End-to-end tests** (`src/plan/apply_files_keeps_tests.rs`, new, wired in `apply_files_tests.rs`)
- `a_resumed_take_keeps_the_newer_edit_beside_the_first`: take home's copy, `Agree` fails (interrupted), leaf re-edit to L2, resume asks again (guardrail 6 silent), take home's again → `x` = L1, `x.~2` = L2, home's copy in place, settled.
- `a_third_take_keeps_its_copy_under_the_next_name`: two cut rounds, then OK → `x`, `x.~2`, `x.~3`, plus the sweep check.
- `a_whole_take_into_the_markers_run_keeps_the_newer_edit_too`: the whole-take twin. The sidecar is removed so `Resolved{take: Home}` runs under the per-file marker whose run holds `both.txt`. It is first `Blocked` by guardrail 6 (rev 22 behaviour, asserted), then run with `--confirm-delete work` → L1 + `both.txt.~2` = L2.
- `a_take_whose_copy_cannot_be_kept_stops_and_leaves_the_leafs_copy`: the run dir is made read-only (0555) → `Interrupted` with why "could not back up both.txt…", the leaf's L2 intact, L1 intact, no `.~2`, the per-file marker still naming the run. Once writable, the next take keeps `.~2`.

**Unit tests** (`src/native/backup_reused_tests.rs`, new, 10 tests)
- Three successive instances give x, x.~2, x.~3.
- One transfer visiting a path twice (`keep_beside` then `keep` of the same path, and a directory kept, made again and deleted) makes no spurious `.~N`.
- A real `x.~2` is skipped (gives x.~3); taken again itself, it goes to `x.~2.~2`.
- Directories and symlinks are kept beside the earlier copy.
- A file, or a link, in the way of a parent moves the tree to `p.~2/`, and the link is never followed.
- Own run: a non-directory parent is still an error.
- The very file (hard link) is not copied again.
- Name exhaustion (`.most(3)`) fails for both `keep_beside` and `keep`, and the path stays.
- A denied rename, and a read-only run, fail with the path left intact; once the run is writable, the retry keeps it.
- Own run across two instances (home's connections): first copy stands, no `.~N`.

**Evidence the tests fail before the fix**
- With `backup.rs` and `transfer_run.rs` swapped back to their 3d53200 contents (`git show`), all 4 end-to-end tests FAIL:
  - three on `…/both.txt.~2: No such file or directory`;
  - the read-only one on `panic!` at the outcome match, because the pre-fix run reports `Done` (L2 overwritten, kept nowhere).
- With only `.reused()` removed, the same 4 fail.
- Mutants on the new code, each killed:
  - MA (ledger ignored) → `a_path_this_transfer_kept_is_not_kept_twice`;
  - MB (no same-file check) → `the_very_file_the_run_holds_is_not_copied_again`;
  - MC (`moved` ignored) → `a_file_or_link_in_the_way_of_a_parent_moves_the_tree_aside`.
- Not every test fails on the pre-fix code. The double-visit unit test cannot, since the old code never made `.~N`; its evidence is MA. The denied-rename/exhaustion/read-only unit tests need the new API. At the unit level, the old code also errored on a denied rename. What was silent before was the "dest exists → keep nothing" path, which the read-only end-to-end test covers.

### E2B-02 (minor, test): fixed
- Test: `src/plan/apply_files_guard_tests.rs:216` `a_leaf_file_edited_after_the_re_decide_is_not_pulled_over`. It uses `two_ways()`; the `on_call` hook on `BeginPush` (after `as_planned`, before either half) edits the leaf's `pulled.txt`.
- It asserts: `Interrupted`, the edit survives, the push half landed, and the marker is kept.
- M29 (`.expecting(&d.target)` removed at `transfer_run.rs:160`): the test FAILS (the `files_tests::` run: 59 passed, 1 failed).

### E2B-03 (minor, test): fixed
- Test: `src/baseline.rs:119` `a_sidecar_that_cannot_be_written_leaves_the_old_pair`. The old pair is written, then the sidecar directory is made read-only and `put_with_files` is called with a new baseline.
- It asserts: Err; the old baseline is still stored; the old sidecar loads `Usable`.
- M28 (baseline written before the sidecar): the full lib run FAILS that test.

### E2B-04 (nit): NOT implemented — todo, per the owner's ruling
`finish`'s `watch.check()` (`apply_files_finish.rs:52`) is still untested (M21 survives). There is no deterministic seam to lose the lease between the pull half and `finish` that home's `Rehash`/`Agree` lease checks would not also catch. This is consistent with the accepted M20 rebuttal.

### E2B-05 (nit): fixed
- Change: `src/plan/apply_files.rs:201`. `Halves.backup` is now `pull_x.backup.clone()`: `Some` only when this pull kept taken files. The marker still names the run (R1B-04). The `Halves.backup` doc is updated (`apply_files_finish.rs:35`).
- Test: `a_resume_that_takes_nothing_keeps_nothing` (`apply_files_backup_tests.rs`) now asserts `r.applied[0].backup == None`, and that no journal line carries ` backup:<that run>`.
  - A line with ` backup:leaf/<when>` is home's push-run id from the push half. That is correct, and the test allows it.
- Revert (`backup: backup.clone()`): the test FAILS on the first assertion (`left: Some(…/resolved/…/work)`). With that assertion removed, it fails on the journal assertion too.

### R4-01 (minor, test): fixed
New `src/cli/sync_again_tests.rs`, wired as `files::again` from `sync_files_tests.rs`:
- `a_pull_whose_deletions_changed_is_shown_again` (probe A): `r` pulls in both plans, and `extra.txt` is deleted between the dry runs. It asserts that `work/r` and `1 deleted` appear between "resolved:" and "Apply this plan?".
- `a_unit_new_in_the_re_plan_is_shown_before_the_question` (probe B): repo `work/s` is created between the dry runs; it is shown between "resolved:" and the question, and not before.

Mutants on `src/cli/sync_again.rs:55`:
- decision-only `.is_none_or(|w| w.decision != u.decision)` → probe A FAILS (cli:: 84 passed, 1 failed);
- `.is_some_and(` → probe B FAILS (cli:: 84 passed, 1 failed).

### R4-02 (nit): fixed
`src/plan/apply_each.rs`: the announcement comment is moved back down to sit directly above `let r = match s {` (`:89`). The counters comment now stands alone above its closure.

## PLAN.md
- Rev 25 changelog line: added a sentence on the distinct-name keeps and the fail-loudly rule.
- Rev 22 "Conflicts" paragraph: a reused run keeps every copy (`<name>.~2`, `.~3`, the first free name, never over anything; a directory or link in the way of a parent; what counts as already kept in one transfer; the very file), a backup that cannot keep fails the unit before the path is replaced with its markers kept, and home's runs are not reused and keep the first copy.
- Rev 25 Apply step 4: E2B-05's report rule; resuming into a run that already holds the path; a copy that cannot be kept stops the unit.
- Rev 25 Resume: why guardrail 6 lets a taken path pass.

## Gates (final tree, `CARGO_TARGET_DIR=/Users/bsneed/work/.scratch-loose-per-file-20261203/target`, `/Users/bsneed/.cargo/bin/cargo`)

| Command | Result |
|---|---|
| `fmt --check` | exit 0 |
| `build` | exit 0 |
| `clippy --all-targets -- -D warnings` | exit 0 |
| `test --all-targets` | exit 0. lib: **977 passed**, 0 failed, 1 ignored (959 + 18 new); 0-test target; real_binary: 2 passed |

No Tokio, no new dependencies (`Cargo.toml` and `Cargo.lock` untouched).

## Line counts of touched or new files (all ≤ 300)

| File | Lines |
|---|---|
| backup.rs | 249 |
| backup_copy.rs | 67 |
| backup_place.rs | 136 |
| backup_reused_tests.rs | 228 |
| backup_tests.rs | 193 |
| transfer_run.rs | 203 |
| apply_files.rs | 231 |
| apply_files_finish.rs | 154 |
| apply_files_backup_tests.rs | 65 |
| apply_files_keeps_tests.rs | 181 |
| apply_files_tests.rs | 171 |
| apply_files_guard_tests.rs | 235 |
| apply_each.rs | 181 |
| diff_files.rs | 250 |
| baseline.rs | 168 |
| sync_again_tests.rs | 73 |
| sync_files_tests.rs | 284 |
| write_set_native.rs | 207 |

## Files changed

**Modified**
- docs/PLAN.md
- src/baseline.rs
- src/cli/sync_files_tests.rs
- src/native/backup.rs
- src/native/backup_tests.rs
- src/native/transfer_run.rs
- src/plan/apply_each.rs
- src/plan/apply_files.rs
- src/plan/apply_files_backup_tests.rs
- src/plan/apply_files_finish.rs
- src/plan/apply_files_guard_tests.rs
- src/plan/apply_files_tests.rs
- src/plan/diff_files.rs
- src/write_set_native.rs

**New**
- src/cli/sync_again_tests.rs
- src/native/backup_copy.rs
- src/native/backup_place.rs
- src/native/backup_reused_tests.rs
- src/plan/apply_files_keeps_tests.rs

## Todos and uncertainties
- **E2B-04:** todo (see above).
- **Home's own-run mode keeps first-copy-wins** for a name the run already holds that this instance did not keep. By construction that is another connection of the same transfer, never an earlier sync. Silently is by design there: making it loud risks failing pushes on a legitimate cross-connection visit, and making it suffix would plant `.~N` names that rollback restores as real paths. If a home run were ever written by two transfers, this would need revisiting.
- **In reused mode, a path under a directory this transfer moved aside**, if visited again in the same transfer with its name held, is kept again under `.~N`. These are bytes the transfer wrote itself: harmless and never lossy. I found no real transfer that does this; only a hostile/duplicate sequence would.
- **Not verified:**
  - Linux: everything ran on macOS/APFS;
  - EXDEV in reused mode end to end: covered only by the shared `copy_whole` path and the existing EXDEV unit tests;
  - real daemons.
