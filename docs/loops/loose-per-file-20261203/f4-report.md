# F4 report: final fix round (exit reviews EXIT-A, EXIT-B)

Loop run `loose-per-file-20261203`, branch `bsneed/loose-per-file` at
`a646d63`. Everything is uncommitted; the coordinator owns git. I made no git
writes. Mutants were reverted by hand (sed back, or a scratch copy restored
and byte-compared with `cmp`) and checked with `git diff`.

All eleven findings are resolved: 7 fixed or tested as ruled, and the 3
optional ones (EXA-02, EXA-03, EXB-04) were small enough to fix. No todos
are left.

Baseline before any change (same target dir): `cargo test --all-targets`
gave lib 951 passed / 1 ignored, a 0-test target, and real_binary 2 passed.

## Per finding

### EXB-01 (safety): FIXED
- **Change:** `src/plan/apply_unit.rs:120-147`, the `Direction::Pull` arm.
  It now computes the one marker to write:
  - no open marker: the plain pull marker, as before;
  - an open marker that names no backup while this pull now uses one: the
    same marker put again with `backup` set (`..m`, so `per_file`,
    `direction`, `started_at` and `source_state` are kept);
  - otherwise: nothing.

  The marker is written with one `markers.put`. My first version used a
  second `put`, which tripped `write_set_tests` ("apply_unit.rs `.put(`: 2
  found, 1 allowed"). I restructured instead of widening the write-set
  list.
- **Complete for whole-pull markers?** Yes. A non-per-file own leaf marker
  can never be open under `Resolved { take: Home }`, because
  `decide::resolvable` (`src/decide/resolve.rs:70-78`) refuses any
  non-per-file marker on the unit. A whole-pull marker therefore resumes as
  `Resume { Pull }`, where `leaf_backup` returns `None` unless the marker
  already names a run. The new arm does not test `per_file`, so it would
  also cover a whole-pull marker if one could reach it.
- **A resume writes into the named run:** `leaf_backup`
  (`apply_backup.rs:16-18`) returns the open marker's run first. The test
  asserts this.
- **Test:** `plan::apply::tests::files_tests::report::a_whole_take_under_a_per_file_marker_names_its_backup_run`
  (`src/plan/apply_files_report_tests.rs`). This is probe P1:
  1. A per-file sync is cut after its push half, so the marker has
     `per_file`, `backup: None`.
  2. The sidecar is removed, so the unit is a resolvable whole conflict.
  3. Take home's copy with `Agree` failing, and assert `Failed`.
  4. Assert the marker is still per file, names a run under
     `backup/resolved`, and that run holds the leaf's `pulled.txt` ("v1").
  5. Take home again and assert `Done`, `applied[0].backup` equals the same
     run, only one run exists, the leaf's copy is still kept, and both
     markers are cleared and settled.
- **Before-fix evidence:**
  - Unfixed tree: FAILED at `apply_files_report_tests.rs:166`, "the marker
    names the run".
  - After the restructure, with the new arm disabled (`if false && …`):
    FAILED at `:169`, "the marker names the run".
  - Restored, `cmp`-verified: passes.

### EXB-02: TEST ADDED, kills M11
- **Test:** `…::report::a_whole_take_whose_settle_fails_keeps_the_per_file_marker`.
  It is probe P2, run twice: once with `BeginPush` failing and once with
  `Settle` failing (both for `work`), each after a whole take of home's copy
  that replaces a stopped per-file sync. For each, it asserts:
  - the outcome is `Failed` and the leaf's per-file marker stays;
  - after home edits `quiet.txt`, the next plan is
    `PerFile { resumed: true, .. }` (not a whole push);
  - `--yes` ends `Done`, home's edit reaches both sides, and the markers
    clear.
- **Mutant M11** (`apply_unit.rs`: `if direction == Direction::Pull && !replaces {`
  → `if direction == Direction::Pull {`): the test FAILED at `:191`
  (`m.len() == 1 && m[0].per_file`). Reverted with sed; `git diff` showed
  only the EXB-01 change.

### EXB-03: TESTS ADDED, kill M13
- **Tests:**
  - `plan::files_record::tests::a_deleted_file_still_there_has_not_landed`
    (`src/plan/files_record_tests.rs`). Unit level:
    - `landed(None, None)` and `landed(None, Some(dir))` are true;
      `landed(None, Some(file))` and `landed(None, Some(link))` are false;
    - `record` with a pushed deletion whose file is back on home puts it in
      `missed`, and with the file gone it does not.
  - `plan::apply::tests::files_tests::late::a_file_the_push_half_deleted_back_on_home_stops_the_unit`
    (`src/plan/apply_files_late_tests.rs`). This is probe P3:
    1. The leaf deletes `pushed.txt` and home changes `pulled.txt`.
    2. `pushed.txt` reappears on home at `Rehash`.
    3. Assert the unit stops `Interrupted` with "1 paths are not what was
       sent … pushed.txt", the leaf marker is kept, and the next plan is
       `PerFile { resumed: true }`.
- **Mutant M13** (`files_record.rs:56`: `(None, Some(n)) => n.is_dir()` →
  `(None, Some(_)) => true`): both tests FAILED. Reverted; `git diff --stat`
  on `files_record.rs` is empty.
- One assertion I first wrote was wrong. I had `!r.exact` for the missed
  case, but `exact` compares the recorded sides with the re-read, and the
  missed path's actual entry is recorded. Callers stop on `missed`, not on
  `exact`, so I dropped that assertion. No product code changed for this.

### EXA-01: TESTS ADDED, kill M01 and M01b
- **Tests** (`src/decide/per_file_tree_tests.rs`, the reviewer's inputs):
  - `decide::per_file::tests::tree::a_kind_change_over_an_unchanged_child_goes_over`:
    base `d/`, `d/x`, `y`; the leaf makes `d` a file; home leaves `d/x` and
    edits `y`. Asserts no conflict, push `{d, d/x}`, pull `{y}`.
  - `…::tree::homes_kind_change_over_an_unchanged_child_goes_over`: the
    mirror. Asserts no conflict, pull `{d, d/x}`, push `{y}`.
- **Mutants:**
  - M01 (`per_file.rs:124` `h.is_some() && h != bh` → `h.is_some()`): the
    first test FAILED, the second passed.
  - M01b (`:125`, the leaf mirror): the second test FAILED, the first
    passed.
  - Both reverted; `git diff --stat src/decide/per_file.rs` was empty
    before the EXA-03 edit.

### EXA-02: FIXED (comment)
- `src/native/transfer_compare.rs:29-32`: the `COMPARE_BYTES` doc now says
  only one plan per sync compares (the terminal's first dry run, or
  `--yes`'s one plan) and the plans after it carry what it found
  (`plan::diff_same`, R3-02). Comment only; no test.

### EXA-03: FIXED
- `src/decide/per_file.rs:171-174`: the dead `out.kept.retain(|k| k != p)`
  is replaced by a `debug_assert!` stating the invariant (only the
  modified-against-deleted row keeps a path, with one side absent; a
  replaced directory has both present).
- Any `debug_assert` firing would panic the existing tree tests in debug
  builds; the full suite passes, so the invariant holds on every covered
  path. No new test: nothing can reach the removed line.

### EXB-04: FIXED (fits the existing `UnitProgress` events)
- **Changes:**
  - `src/plan/apply_each.rs:75-102`: the unit's `counts` closure is now
    built once for every step, so `Step::Files` gets it as `Step::Transfer`
    already did. Adopt and Forget never run a transfer, so they emit
    nothing, as before.
  - `src/plan/xfer.rs:93-96`: new `Ops::with_progress`.
  - `src/plan/apply_files.rs:155-165, 182-186, 212-230`: `counting()`
    makes the halves' counts run as one. The pull half's counts are offset
    by the push half's totals, and both are reported against the sum of
    both halves' `ChangeList::totals()`, which are known from the fresh
    decision before either half starts. This keeps the existing contract
    (`counters_run_between_a_units_start_and_end_and_end_at_its_totals`):
    counts only rise and end at the unit's totals.
- **Test:** `plan::apply::tests::files_tests::progress::a_per_file_units_counters_run_over_both_halves_and_end_at_its_totals`
  (new file `src/plan/apply_files_progress_tests.rs`). On `two_ways`, it
  asserts:
  - every `UnitProgress` is for `work` / "per file";
  - counts are monotonic and every total is `(2 files, 30 bytes)`;
  - the push half's end `(1, …)` is seen;
  - the last event is `(2, 2, 30, 30)` and `files_changed == 2`.
- **Mutants:**
  - A, the per-file step gets `Ops::new` with no counts (the pre-fix
    behavior): FAILED at `:33`, "no counters for a per-file unit".
  - B, the pull half not offset: FAILED at `:35`, "monotonic:
    [(1, 2, 17, 30), (1, 2, 13, 30)]".
  - Both restored from scratch copies, `cmp`-verified, and the copies
    deleted.

### EXA-04 (now in scope): FIXED
- **Change:**
  - New `src/cli/sync_again.rs` (56 lines), with
    `shown(first, again, answers, verbose, style)`. It prints "resolved:"
    and the units the answers take, as before. It then prints "changed
    since the plan above:" and every other unit of the re-plan whose view
    differs from its unit in the first plan, or that is new.
  - The view compared is: decision, refusals, the whole diff's change
    list, both per-file halves' change lists, and the deletion note. That
    covers everything in the digest that can change for a unit, plus
    creates and updates.
  - Units that plan alike are not printed again.
  - `src/cli/sync.rs:137-140` calls it (the module is declared at `:46-47`
    and the module doc updated at `:14-15`). The blocked branch still
    renders the whole plan, as before.
- **Why not re-render the whole plan:** the ruling prefers not re-printing
  unchanged units. Printing only the changed ones keeps the confirmation
  short and puts every change in front of the person.
- **Harness:** `src/cli/sync_tests.rs` gains `cli_with(…, before: &dyn Fn(usize))`.
  It calls the hook with each dry run's index before that plan is made;
  `cli` is now a wrapper around it.
- **Test:** `cli::sync::tests::files::a_unit_the_plan_of_the_answers_changes_is_shown_before_apply_this_plan`
  (`src/cli/sync_files_tests.rs`). Setup:
  - Repos `work/q` and `work/r`, each with a committed `extra.txt`, and a
    file conflict in `work`.
  - Home commits a change to `q`, so `q` pulls the same way in both plans.
  - Between dry run 0 and dry run 1, home `git rm`s and commits
    `r/extra.txt`.

  The answers are 1, then y. Asserts, between "resolved:" and "Apply this
  plan?":
  - `work/r` and `- extra.txt` are shown;
  - `work/q` is not shown again, though it was shown in the first plan;
  - after the sync, the leaf's `r/extra.txt` is gone.
- **Before-fix evidence:** the unfixed tree FAILED at
  `sync_files_tests.rs:273`, "r shown again". Its output shows the real
  bug: `[3/3] pull work/r … 7 files, 1 deleted` ran after a confirmation
  that never showed `work/r`.
- **Not covered, by design:** a unit present in the first plan and absent
  from the re-plan is not printed. Nothing will be done to it, so there is
  no deletion to show.

## PLAN.md (rev 25 / rev 22 text)
- "Conflicts" (rev 22, the paragraph built in rev 22):
  - A take of home's copy under an open marker that names no run (an
    interrupted per-file sync's) puts that marker again, naming the new
    run (EXB-01).
  - After the answers, the resolved units are shown, then every other unit
    whose plan changed; units that plan alike are not shown twice (EXA-04).
- Rev 25, the file-conflict paragraph: after the re-plan, every other unit
  it changes is shown too (EXA-04).
- Rev 25, "Apply": the live counters run over both halves as one (EXB-04).
- The rev 25 history line now mentions the exit review.

## Gates (final tree, after the last src edit)
`CARGO_TARGET_DIR=/Users/bsneed/work/.scratch-loose-per-file-20261203/target`, `/Users/bsneed/.cargo/bin/cargo`:

| Command | Result |
|---|---|
| `fmt --check` | exit 0 |
| `build` | exit 0 |
| `clippy --all-targets -- -D warnings` | exit 0, no warnings |
| `test --all-targets` | exit 0: lib **959 passed, 0 failed, 1 ignored** (951 + 8 new); 0-test target ok; real_binary **2 passed** |
| `grep -c tokio Cargo.toml Cargo.lock` | 0 / 0; Cargo.toml and Cargo.lock unchanged |

An intermediate full run failed only `write_set_tests::every_spawn_and_write_is_on_the_list`,
on my second `.put(` in `apply_unit.rs`. The restructure above fixed it, and
the final run is clean.

## Touched files (line counts, all ≤ 300)
| Lines | File |
|---|---|
| 45 | `src/plan/apply_files_progress_tests.rs` (new) |
| 56 | `src/cli/sync_again.rs` (new) |
| 151 | `src/decide/per_file_tree_tests.rs` |
| 154 | `src/plan/xfer.rs` |
| 168 | `src/plan/apply_files_tests.rs` |
| 170 | `src/plan/files_record_tests.rs` |
| 181 | `src/plan/apply_each.rs` |
| 204 | `src/native/transfer_compare.rs` |
| 216 | `src/decide/per_file.rs` |
| 216 | `src/plan/apply_files_report_tests.rs` |
| 230 | `src/plan/apply_files.rs` |
| 247 | `src/plan/apply_files_late_tests.rs` |
| 281 | `src/cli/sync_files_tests.rs` |
| 284 | `src/cli/sync.rs` |
| 294 | `src/plan/apply_unit.rs` |
| 300 | `src/cli/sync_tests.rs` (at the limit) |

`docs/PLAN.md` is also changed. `docs/loops/**` and `docs/reviews/**` are
untouched.

## Uncertain or worth knowing
- **EXA-04's comparison** counts creates and updates, not just what the
  digest covers. On a live tree, an autosave in another unit between the
  two dry runs re-shows that unit. I chose this on purpose: it shows more,
  never less.
- **EXB-04:** a per-file unit now emits counters for both halves. JSON
  consumers see `UnitProgress` events for "per file" units that they did
  not see before. The event shape is unchanged.
- **Commits:** the 16 files above should be split into one commit per
  concern (EXB-01, the tests, EXB-04, EXA-04, the nits). That is the
  coordinator's call.
