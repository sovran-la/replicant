# Review R4: bounded re-review of fix round F4 (exit reviews EXIT-A, EXIT-B)

Loop run `loose-per-file-20261203`. Review date 2026-12-04.

- **Reviewed range:** `a646d63fee72b3b2b587003454cb933fe70e0c2e..76de8244db517d253149f1f3595f75e53392dcbf`
  (one commit, `76de824` "Per-file sync: fixes from the exit review").
- **Uncommitted inputs:** none reviewed. The main checkout had only the
  untracked loop files `docs/loops/loose-per-file-20261203/{journal,state}.md`,
  which are not part of the change.
- **Where:** a detached worktree at `76de824`, with its own target dir. Both
  were removed afterwards.
- **Contract:** `docs/loops/loose-per-file-20261203/brief.md`; findings
  EXA-01..04 (`docs/reviews/loose-per-file-exit-a.md`) and EXB-01..04
  (`docs/reviews/loose-per-file-exit-b.md`). The owner's ruling for this
  round (2026-12-04):
  - fix EXB-01 with a test;
  - the tests for EXB-02, EXB-03 and EXA-01 must each kill their surviving
    mutant;
  - fix EXA-02, EXA-03 and EXB-04 if they are small;
  - EXA-04 is in scope: "re-render every unit whose planned transfer or
    deletions changed in the re-plan, not only the answered ones, and test
    it with a unit whose deletions change between the plan and the
    re-plan".
- **Scope:** the fixes and the code they touch. I formed my view from the
  diff and the code before I read `f4-report.md`. The fixer's claims match
  what I reproduced (gates, the mutants they ran), except that the report
  calls EXA-04 fully tested. See R4-01.

## Resolution table

| ID | Status | Evidence |
|---|---|---|
| EXA-01 | **Fixed** | Two tests were added in `per_file_tree_tests.rs:50-74`. I re-applied **M01** (`per_file.rs:124`, `h.is_some() && h != bh` → `h.is_some()`), and `a_kind_change_over_an_unchanged_child_goes_over` FAILED at `:59`. I re-applied **M01b** (`:125`, the leaf mirror), and `homes_kind_change_over_an_unchanged_child_goes_over` FAILED at `:71`. |
| EXA-02 | **Fixed** | The comment at `transfer_compare.rs:29-32` now matches `diff_same` (one plan per sync compares; later plans carry its pairs). |
| EXA-03 | **Fixed** | `per_file.rs:171-174` now has a `debug_assert!` where the `retain` was. It cannot fire: `paths` is a set, so `p` can be in `kept` only if this iteration pushed it, and that happens only on the modified-vs-deleted row, where one side is `None`. `replaces_dir` needs both `h` and `l` present (`dir(h) && present_non_dir(l)`, or the mirror). It is compiled out of release builds. In a debug build it cannot panic on real input. |
| EXA-04 | **Fixed, test gap** (see **R4-01**) | `sync_again::shown` re-renders the answered units, then every other unit whose view differs from the first plan, or that is new. The view is decision, refusals, the whole diff's change list, both per-file halves' change lists, and the deletion note. Reverting it (`.filter(\|u\| false && differs(..))`) makes `a_unit_the_plan_of_the_answers_changes_is_shown_before_apply_this_plan` FAIL at `sync_files_tests.rs:276`. The behavior is correct (probes A and B pass on `76de824`). The test does not pin the part of the ruling about deletions changing. |
| EXB-01 | **Fixed** | `apply_unit.rs:127-147` re-puts the open marker with `backup` set (`..m`), and writes it once. Reverting the arm (`Some(m) if false && …`) makes `a_whole_take_under_a_per_file_marker_names_its_backup_run` FAIL at `apply_files_report_tests.rs:169` ("the marker names the run"). |
| EXB-02 | **Fixed (test)** | I re-applied **M11** (`apply_unit.rs:248`, `&& !replaces` dropped). `a_whole_take_whose_settle_fails_keeps_the_per_file_marker` FAILED at `apply_files_report_tests.rs:200`. |
| EXB-03 | **Fixed (test)** | I re-applied **M13** (`files_record.rs:56`, `(None, Some(_)) => true`). Two tests failed: `a_deleted_file_still_there_has_not_landed` FAILED at `files_record_tests.rs:146`, and `a_file_the_push_half_deleted_back_on_home_stops_the_unit` FAILED at `apply_files_late_tests.rs:236`. |
| EXB-04 | **Fixed** | Per-file units now emit `UnitProgress`, offset across the halves. I mutated it so the pull half is not offset (`counting(ops, (0, 0), all)`), and `a_per_file_units_counters_run_over_both_halves_and_end_at_its_totals` FAILED at `apply_files_progress_tests.rs:35` (monotonic). |

All eight prior findings are resolved. EXA-04's behavior is fixed, but
R4-01 is open against its test.

## New findings

### R4-01: minor (test gap on the owner's ruling): the EXA-04 test does not pin "deletions changed", or units new in the re-plan

- **Where:**
  - `src/cli/sync_again.rs:39-56` (`differs`), especially `:47` (the change
    list) and `:55` (`is_none_or`);
  - the test at `src/cli/sync_files_tests.rs:244-281`.
- **Requirement:** the owner's ruling asks for every unit whose "planned
  transfer or deletions changed" to be re-rendered, tested "with a unit
  whose deletions change between the plan and the re-plan".
- **Why the test falls short:** in the test, repo `r` is unchanged in the
  first plan and a pull in the re-plan, so its *decision* changes. Any
  `differs` that compares only the decision still passes.
- **Reproduced:** two non-equivalent mutants survive the whole `cli::` suite
  (83 passed):
  1. **Decision-only**: `.is_none_or(|w| w.decision != u.decision)` at
     `:55`, so the change lists and deletions are ignored. Probe A is
     distinguishing:
     - Setup: `r` already pulls in the first plan (home edited `README`).
       Home then `git rm`s `extra.txt` between dry run 0 and dry run 1.
     - On `76de824`: `r` is shown under "changed since the plan above:"
       with "12 files changed, 1 deleted" before "Apply this plan?". Probe
       A passes.
     - Under the mutant: `r` is not shown again, and its deletion is
       applied without being shown. Probe A FAILS.
  2. **New units dropped**: `.is_none_or(` → `.is_some_and(` at `:55`.
     Probe B is distinguishing: home creates repo `work/s` between the dry
     runs. On `76de824`, `work/s` is shown before the question. Under the
     mutant it is not, and it is pulled unseen.
- **Impact:** none today; the code is right. A later change that narrows
  `differs` to decisions, or that drops new units, would bring back the bug
  EXA-04 fixed, and no test would catch it.
- **Fix:**
  - Change the existing test, or add one, so that `r` pulls in both plans:
    commit a home change to `r` before the run, then delete `extra.txt`
    between the dry runs.
  - Add a unit created on home between the dry runs (probe B).
  - Assert each is shown between "resolved:" and "Apply this plan?".
  - For `r`, assert `1 deleted`, not `- extra.txt`. With a real commit, git
    object churn pushes the deletion line past the 12-line preview
    (`DIFF_PREVIEW`), as probe A's output showed.

  Probe sources (both ~25 lines, modelled on the existing test):
  - Probe A: as the existing test, but with `r`'s `README` edited and
    committed on home before the second sync, and the assertion
    `again.contains("work/r") && again.contains("1 deleted")`.
  - Probe B: `between(1)` does `testutil::repo(work/s)`, writes `new.txt`,
    then adds and commits it; the assertion is that `work/s` is in
    `out[resolved..confirm]` and not before `resolved`.

### R4-02: nit: two comments run together at `src/plan/apply_each.rs:72-75`

- **What:** the comment about the `UnitStarted` announcement blocking ("…
  stops this unit before any of it is written.") now runs straight into
  "The unit's live counters, as its start line's fields." That comment
  belongs to the new closure. The first comment now sits above the closure
  and `Ops` rather than the `match` whose abort arm it explains.
- **Fix:** separate them with a blank line, or move the announcement
  comment back down to sit directly above `let r = match s {`.

New correctness or safety issues: no

## Areas checked (no finding)

### `apply_unit.rs` Pull arm (EXB-01)

- **Which marker it can rewrite:** it reads `markers.get(&u.rel)` from the
  leaf's own store, so it can never touch another unit's marker or another
  host's. Leaf markers are this host's, and are always `Direction::Pull`.
- **Fields kept:** `..m` keeps `version`, `direction`, `host`,
  `source_state`, `started_at` and `per_file`. Only `backup` changes.
- **When the new arm can fire:** it needs `backup.is_some()` with
  `m.backup.is_none()`. That means `leaf_backup` made a new run, which
  happens only under `Resolved { take: Home }`. Resolvability
  (`decide/resolve.rs:74-75`) refuses any non-per-file marker on the unit,
  so in practice the arm fires only under a per-file marker.
- **Ordering:** unchanged. The run directory is created first, then the
  marker is written, then the transfer runs, as in the no-marker case. A
  crash between the two leaves an empty, unnamed run, as before.
- **Write-set rule:** still one `.put(` site (`write_set_tests` passes).
- **After `Agree`:** if `Agree` succeeds and `BeginPush` or `Settle` fails,
  the per-file marker, now naming the run, stays. The resume
  (`apply_files.rs:109-127`) reuses that run, and on success deletes the
  marker.

### `sync_again.rs` (EXA-04)

- **Units new in the re-plan:** shown (`is_none_or`).
- **Changed per-file halves:** compared.
- **Changed deletions:** compared. That covers the whole diff, the halves
  and the deletion note. A `DeletedOn` unit new in the re-plan is shown and
  then asked about by the pending-deletions loop.
- **Units only in the first plan:** not shown. Nothing is applied to them,
  so nothing is lost.
- **Blocked branch:** prints the re-rendered units, then the whole plan, then
  "blocked". Some units appear twice; nothing is applied.
- **Re-plan trigger:** only when `answers.resolve` is non-empty, as before.
  A skip-only run confirms the first plan, which was shown in full.
- **Context, not a finding:** the digest also covers `Plan::refused`, which
  the view does not show again. A subscription newly refused in the
  re-plan moves nothing.

### EXB-04 progress offsets

- **Overflow and panics:** none. The offsets are `u64` additions of
  `ChangeList::totals()` (file counts, and sums of file sizes), with no
  division and no casts.
- **Totals match the counts:** the half's monitor counts against the same
  `d.changes.totals()` (`transfer_run.rs:84`, `:173`), so the offsets line
  up.
- **No stray events:**
  - `same_bytes` runs its monitor on `Shared::default()`, which nothing
    increments, so it emits nothing.
  - Adopt and Forget run no transfer.
  - Dry runs, `manifests` and `target_manifest` never call `progress`.
- **JSON and wire:** the `UnitProgress` shape is unchanged (local wire 6+);
  per-file units now emit it, with `action: "per file"`. The terminal
  renderer showed `[1/2] per file  work … 1/1 files  10 B/10 B` in the
  probes.

### EXA-03 `debug_assert`

Unreachable by construction; see the resolution table.

### File sizes and Tokio

- Every touched file is ≤ 300 lines; `sync_tests.rs` is exactly 300.
- No Tokio. `Cargo.toml` and `Cargo.lock` are unchanged.

## Observation (pre-existing, out of scope, not counted)

A whole unit's render (`render.rs:119-133`) cuts its change list at 12 lines
unless `--verbose` is set, and deletion lines are not prioritised. In probe
A, `- extra.txt` was hidden behind "… 5 more (--verbose)", and only
"1 deleted" showed which deletion was coming. That is the same in the first
plan and predates rev 25. The per-file renderer lists every deletion
(`render_files.rs`). If brief D5's "deletions shown" is meant to name each
path for whole units too, it is a separate todo.

## Commands and results

Worktree `/Users/bsneed/work/.scratch-loose-per-file-20261203/r4-wt`
(detached at `76de824`), `CARGO_TARGET_DIR=…/target-r4`,
`/Users/bsneed/.cargo/bin/cargo`:

| Command | Result |
|---|---|
| `cargo fmt --check` | exit 0 |
| `cargo clippy --all-targets -- -D warnings` | exit 0, no warnings |
| `cargo test --all-targets` | exit 0. lib: 959 passed, 0 failed, 1 ignored. A 0-test target. real_binary: 2 passed. |

Mutants: each was applied by an exact-string `perl` substitution, checked
by `git diff --numstat` (one line changed), run with `cargo test --lib --
<filter>`, then restored with `git checkout`, with `git status` checked
clean.

| Mutant | Filter | Result |
|---|---|---|
| M01 | `decide::per_file` | killed (1 failed: `…over_an_unchanged_child_goes_over`) |
| M01b | `decide::per_file` | killed (1 failed: `homes_kind_change_over_an_unchanged_child…`) |
| M11 | `files_tests::report` | killed (`…settle_fails_keeps_the_per_file_marker`) |
| M13 | `files_record`, `files_tests::late` | killed by both new tests |
| EXB-01 revert | `files_tests::report` | killed (`…names_its_backup_run`) |
| EXA-04 revert | `cli::sync::tests` | killed (`a_unit_the_plan_of_the_answers_changes…`) |
| EXA-04 decision-only | `cli::` | **survived** (83 passed); probe A kills it (R4-01) |
| EXA-04 `is_some_and` | `cli::` | **survived** (83 passed); probe B kills it (R4-01) |
| EXB-04 no offset | `files_tests::progress` | killed (monotonic) |

Probes A and B were scratch tests appended to `sync_files_tests.rs` in the
worktree, and removed afterwards. Both pass on `76de824`.

Probe A's first version asserted `- extra.txt`. That assertion failed on
the original tree as well, because of the preview cap (see Observation);
the probe was corrected to assert `1 deleted`.

Not verified:
- a real two-host run;
- the leaf sweep's sparing of the now-named run (asserted by reading
  `leaf_sweep` only in earlier reviews; not re-tested here).

## What's done well

- EXB-01 was fixed in one `markers.put`, so the write-set rule holds; no
  exception list was widened.
- Every test written to kill a mutant was shown to kill it.
- `counting()` keeps the existing progress contract (counts only rise and
  end at the totals), and it is the only change to the event stream.
- `sync_again` shows more rather than less. That is the safe direction for
  a confirmation.
