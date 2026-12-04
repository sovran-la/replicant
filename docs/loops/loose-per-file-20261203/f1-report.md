# F1 report — fix round 1, loop loose-per-file-20261203

Base: `bsneed/loose-per-file` at fae185d. All changes are uncommitted in the shared checkout; there were no git writes. No worktree was created. Mutants were applied in place by a scratch script that restored each file afterwards. `git worktree list` shows only the main checkout, and the scratch script dir has been deleted. I did not touch `docs/loops/**` or `docs/reviews/**`.

## Gates (final tree, after the last edit)
`CARGO_TARGET_DIR=/Users/bsneed/work/.scratch-loose-per-file-20261203/target`, `/Users/bsneed/.cargo/bin/cargo`:
- `fmt --check`: exit 0
- `build`: exit 0
- `test --all-targets`: exit 0. Lib: 920 passed, 0 failed, 1 ignored (baseline before my changes: 904 / 1 ignored, so 16 new tests). Bin: 0. real_binary: 2 passed.
- `clippy --all-targets -- -D warnings`: exit 0
- Tokio: 0 matches in Cargo.toml and Cargo.lock. No dependency changes. No version bump; this is still 0.4.15.

## Per finding

**R1B-01 (major) — fixed.** A whole take of home's copy that replaces an open per-file sync now clears this host's push marker on home and keeps every run reported.
- `src/plan/apply_unit.rs:234-272`: `replaces` = an open per-file marker on this leaf. The leaf marker is deleted only after Settle when `replaces` is true; plain pulls keep the old order.
- `src/plan/apply_after.rs:90` `replaced_push`: if `p.snap.markers` holds this host's own push marker on the unit, it sends `BeginPush`, which opens a new empty run of the same push, then Settles as `Push` with no changes. `record_run` marks that new run reported and finished, and `clear_push_marker` removes the marker. Earlier runs keep their reported changes. There is no wire change: these are existing requests.
- Test: `plan::apply::tests::files_tests::report::a_whole_take_of_homes_copy_ends_the_push_halfs_marker_on_home` (probe P2). It asserts that after the take there are no markers on either side, run-0 keeps `~ pushed.txt`, and all runs are reported. A later home-only edit of `quiet.txt` plans as `Pull`, is pulled, and home keeps it.
- Mutant (`replaces && …` → `false && …`): **fails**.

**R1A-01 (major) — fixed, with a different algorithm from the one the review suggested.**
- The reviewer's single-pass cut is **incorrect**. `a`, `a b`, `a-c`, `a.txt`, `a/x` sort in that byte order, because space, `-` and `.` all sort before `/`. A sibling therefore resets the cut before `a/x` is reached, and `a/x` survives under the file `a`.
- I used an ancestor lookup instead, at `src/native/select.rs:31-47`. Collect the non-directory paths into a `BTreeSet`, then `retain` a key only if none of its `rsplit_once('/')` ancestors is in that set. This is O(N·depth·log N) and has exactly the old semantics: a path is dropped iff a proper ancestor is a non-directory.
- Tests in `native::select::tests`:
  - `what_sorts_between_a_file_and_its_old_children_does_not_save_them` (the ordering case, both directions);
  - `a_hundred_thousand_files_decide_per_file_in_bounded_time`: 100k files plus 401 dirs, `decide_files`, both `desired` calls and both `half` calls, bounded at 60 s with `tests_fixture::bounded`. It takes about 1 s in debug.
- Mutants:
  - old quadratic prune: the bounded test **fails** (still running at 60 s);
  - reviewer's single cut: the ordering test **fails**.

**R1A-07 — fixed.** A whole transfer of a directory loose unit now rereads its target after the rehash. If the target is not what the sidecar records, both hashes become `unresolved`.
- `src/plan/apply_after.rs:141` `exact()`, wired in at `apply_unit.rs` where `agreed` is computed, before `Agree`.
- New `Transfer::target_manifest` (`src/native/transfer.rs:167`) and `Ops::target_manifest` (`src/plan/xfer.rs:131`) read only the target side.
- Only the target is checked. The source hash is the plan's, taken before the verification read, so a later source edit already reads as changed. Adoption is unaffected for the same reason, and because the manifests are checked to agree. PLAN says this.
- Test: `files_tests::late::a_home_edit_after_a_whole_push_was_verified_is_never_pushed_over`. A whole push runs, home edits `quiet.txt` in the `Rehash` hook, and the baseline is unresolved/unresolved. A later leaf edit of the same file is `per_file(["quiet.txt"])`, `--yes` blocks, and home's edit stays.
- Mutant (`if true || now.entries == …`): **fails**.
- Not covered: the whole-**pull** side of this race has no hook point, because the leaf rehash is local with no home call between verification and rehash. The same `exact()` code covers both directions.

**R1B-02 — fixed.** The post-halves block moved to a new `src/plan/apply_files_finish.rs` (`finish`): lease check, both rehashes, manifests, record/missed, Agree, baseline, Settle.
- `apply_files.rs:190-197`: any `Err` from `finish` becomes `interrupted(ops, u, why, push_half, pull_half)`, so the push half is reported before the unit stops. The leaf marker delete stays after a successful `finish`.
- Settle-fails resume (R0-03 stop point): the simplest correct choice was the same wrap. A failed Settle sends `Interrupted{Push, push_changes}`, which reports run-1 with its changes. The resume's run-2 then moves nothing and is reported empty. No home-side change was needed.
- Remaining gap: if home is unreachable, the `Interrupted` cannot land either. The outcome then says `journaled: false`, as the whole path does.
- Behavior change: `a_failed_settle_resumes_per_file_and_moves_nothing` now expects `Interrupted { journaled: true }` instead of `Failed`. That is required by this finding. The test also asserts run-0 reported `~ pushed.txt` before and after the resume, and that run-1 is reported empty.
- New test `report::an_error_after_both_halves_reports_the_push_half` (probe P3), which loops over a failing `Rehash` and a failing `Agree`. It asserts `Interrupted { journaled: true }` with the injected why, run-0 reported with `~ pushed.txt`, "push interrupted" and "pull interrupted" journal lines, both markers kept, and a resume that settles with run-0 still reported.
- Mutant (`Err(e) => Err(e)`): **both tests fail**.
- The whole-push path is unchanged and still pre-existing (PLAN says so).

**R1B-03 — fixed.** `src/plan/apply_files_stop.rs:33,50`: `journaled` is now `sent && every call ok`, so it is false when nothing was sent. `resume::a_stopped_push_half_resumes_per_file` now asserts that run-0 is `reported` and that a "push interrupted" journal line exists. Mutant M25 (push failure sends `None`): **fails**.

**R1B-04 — fixed.** `apply_files.rs:166`: the pull half's `Xfer.backup` is `backup.filter(|_| !taken.is_empty())`. The marker still names the run. Test: `files_tests::backups::a_resume_that_takes_nothing_keeps_nothing` (probe P5). Mutant (`backup: backup.clone()`): **fails**.

**R1B-05 — missing tests added, except M20.**
- M11b: `late::a_home_edit_after_a_file_was_pulled_is_pulled_next_time`. Home edits `pulled.txt` at `Rehash`; the baseline home is unresolved and the next plan pulls `~ pulled.txt`. Mutant `(sent, l)` → `(h, l)`: **fails**.
- M16: `resume::a_stopped_pull_only_unit_leaves_no_marker_on_home` now calls `testutil::next_second()` before the resume. Mutant (marker's backup ignored): **fails**.
- M17: `late::a_second_interruption_keeps_the_first_start` (interrupt, next second, interrupt again; `started_at` unchanged). Mutant (`started_at: now_secs()`): **fails**.
- M18: `late::a_pushed_file_not_as_sent_stops_the_unit`. Home edits `pushed.txt` at `Rehash`, giving `Interrupted` "1 paths are not what was sent … pushed.txt", both markers kept, and the resume asks about `pushed.txt` with home's edit intact. Mutant (`if false && !rec.missed…`): **fails**.
- M21: `backups::a_pulled_deletion_beside_a_taken_file_is_not_kept` (a deletion pulled beside a taken file, with a backup active). Mutant (`!keeps` → `Ok(())`): **fails**.
- M27: `late::an_abort_before_the_first_write_writes_nothing`. A custom link raises the abort when home answers `work`'s `Manifest` after `UnitStarted`. It asserts `Failed … nothing of it written`, no markers, no push, and both trees unchanged. Mutant (check removed): **fails**.
- **M20: not done.** I found no deterministic way to reach the lease check after the halves. A lost lease always raises the abort (`Watch::lose`), and every abort is seen first by the half's own carry check, the new pull check, or an earlier check. There is no home call between the last half and `watch.check()` to hook. Sleeps were ruled out.
  - The check is kept at `apply_files_finish.rs`: `watch.check()?`, now inside the R1B-02 wrap.
  - Without it, home's `at_head` would still refuse `Rehash` for an ended lease. The check is defense in depth for the case where the leaf saw the loss and home did not.

**R1B-06 — fixed, at the transfer level.** `src/native/transfer_run.rs:152`: `Transfer::pull` returns `Err("stopped")` before its first-phase leaf writes (mkdirs, replaces) once the abort is raised. That covers the per-file pull half after the push half.
- I put it there because no deterministic hook exists between the halves in `apply_files`; see M20. A check in `apply_files` could not be mutation-tested.
- Test: `native::transfer::fault_tests::a_pull_begun_after_the_abort_writes_nothing`. A dry run has a replace and a mkdir; the abort is raised; `apply_half` returns `stopped`, and the leaf manifest is unchanged.
- Mutant (check removed): **fails** (the leaf gains `k/` and `made/`).
- In `apply_files`, a stopped pull is reported through the existing `interrupted(push, pull)` path.

**R1A-09 / R1B-07 — fixed.** The "children first" loop is deleted from `select::desired`, and the doc comment now says one mechanism ("every directory above a path that stays is kept or made"). I verified the equivalence argument: the loop only re-inserted `target.get(p)` where `source` lacks `p`, which is exactly the parent loop's fallback. All select and rows tests pass without it, including `a_directory_is_kept_for_a_child_and_made_for_one`.

**R1A-03 — tests added.**
- `decide::per_file::tests::tree::homes_kind_change_against_a_leaf_addition_under_it_is_one_conflict`: base `[d/, d/x]`, home `[d file]`, leaf `[d/, d/x, d/new]` gives a conflict at `d` with both halves empty.
- End to end: `files_tests::guards::homes_kind_change_never_deletes_a_file_only_the_leaf_has`. `per_file(["d"])`; `--yes` blocks; skipping `d` finishes the rest and keeps the leaf's `d/new`.
- Mutant M26 (`false => false`): **both fail**.

**R1A-04 — test added.** `files_tests::rows::a_lone_skip_is_still_shown_unresolved`. Mutant M21 (`settles = moves || resumed`): **fails**.

**R1A-05 — test strengthened.** In `rows::answers_that_name_no_file_conflict_block`, a skip of both `both.txt` (valid) and `keep.txt` (stale) now blocks with exactly `["work/keep.txt: skipped as a file conflict, but it is none now; run `replicant sync` again"]`, and nothing is written. Mutant M10 (`if !open` → `if false`): **fails**.

**R1A-06 — test added.** `plan::files_record::tests::alike_links_keep_each_sides_mode` (0o777 against 0o755 links to one target: each side is recorded as-is and the record is exact). Mutant M25 (`(h, h)`): **fails**.

**R1A-08 — fixed.** `diff_files::run` takes `baselines: &[Baseline]` from `plan::diff::run`, which loads them from the same store in `plan/mod.rs:155`, so they are now also the set the decision used. `scope.xfer(...)` is built only when the unit is `adoptable` or `Decision::PerFile` (`diff_files.rs:141-146`). No new test: the behavior is unchanged and covered by the existing per-file and adopt tests.

**R1A-10 — fixed.** The PLAN rev 25 line now reads "Nothing home acts on changes: wire and data versions stay, … a 0.4.14 home only missing a per-file unit's report".

**R1A-02 — HELD, not implemented**, as instructed. No follow-up message about it reached me during the run.

## PLAN.md (rev 25 text)
- Rev line: R1A-10 wording, and "the code review's [findings] are in the text".
- Apply step 4: R1B-06 (no pull once the abort is raised) and R1B-04 (a run that takes nothing keeps nothing).
- Step 5: "stops interrupted" instead of "fails".
- After "Push first": R1B-02. Errors after both halves are interrupted, the push run is reported, the resume reports an empty run, and the whole-push gap is noted as unchanged.
- The "every loose baseline" sentence is now true and explained: R1A-07 for whole transfers, plus why adoption is safe.
- Resume paragraph: R1B-01, the whole take ending home's push marker through an empty run.

## Files touched (line counts; all under 300)
New:
- `src/plan/apply_backup.rs` 48 (`leaf_backup`/`new_backup`/`RESOLVED` moved out of `apply_unit.rs`, which was at 299)
- `src/plan/apply_files_finish.rs` 146
- `src/plan/apply_files_report_tests.rs` 108
- `src/plan/apply_files_backup_tests.rs` 60
- `src/plan/apply_files_late_tests.rs` 206

Modified:
- `apply_unit.rs` 283; `apply_files.rs` 198; `apply_files_stop.rs` 52; `apply_after.rs` 239
- `diff_files.rs` 230; `diff.rs` 275; `xfer.rs` 139
- `native/select.rs` 99; `select_tests.rs` 151; `native/transfer.rs` 274; `transfer_run.rs` 200; `transfer_fault_tests.rs` 289
- `apply_files_tests.rs` 162; `apply_files_resume_tests.rs` 243; `apply_files_rows_tests.rs` 293; `apply_files_guard_tests.rs` 209
- `files_record_tests.rs` 138; `decide/per_file_tree_tests.rs` 125; `write_set_allowed.rs` 239
- `docs/PLAN.md`

`write_set_allowed.rs`: the `create_dir_all(` entry moved from `apply_unit.rs` to `apply_backup.rs`. `apply_unit.rs` `.delete(` goes from 1 to 2, because the replaced per-file marker is deleted only after Settle.

## Not done / uncertain / todos
- R1A-02 held (owner decision).
- M20 has no test; see R1B-05 above. Candidate todo: a test seam for lease loss between the halves and `finish`, if one is wanted.
- R1A-07 is tested for the whole-push direction only; the pull direction has no hook point.
- R1B-02 when home is unreachable: the push run stays unreported, with `journaled: false` surfaced. The whole push has the same pre-existing gap, which I left unchanged. Candidate todo: home-side reporting of unreported runs.
- I did not run real binaries or daemons, or do a cross-OS run.
