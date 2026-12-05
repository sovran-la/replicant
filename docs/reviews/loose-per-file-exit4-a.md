# EXIT4-A: fresh full exit-gate review, part A (loose-per-file-20261203)

Date: 2026-12-05. Fresh full review, part A of two. Scope: the decision side,
the person-facing side, and the same-bytes comparison with home's admission
of it. Part B (apply, backups, markers on the apply path, the record) is
reviewed separately.

**New correctness or safety issues: no.**

## Summary

The change decides a loose unit per file against a sidecar holding both
sides' manifests, asks one flat question per true file conflict, and settles
would-be conflicts between same-size, same-mode files by comparing their
bytes over the existing pull protocol. I formed my view from the brief, the
owner rulings in `state.md`, PLAN rev 25 and rev 22, and the diff, before I
read any prior review. In part A's scope I found no defect. The per-path
table matches D2 row for row. The tree rules (kind changes against changes
under them) hold. The CLI asks D3's question, lets a skip sync the rest,
ends in red with exit 2, and blocks without a terminal or with `--yes`. Every
deletion of both halves is listed before "Apply this plan?", including after
the answers. The digest counts each side's deletions. Same-bytes pairs are
compared once per sync and carried after that, held only while both entries
are unchanged. Home admits only reads under a dry-run lease. All gates pass.
Of 22 targeted mutants, all were killed by tests that check the behaviour
directly, apart from one: an unreachable-input mutant, M17 (see Attacks).

The one verification limit: under the heavy load on this machine (load
average 23–36, other reviewers building at the same time), two pre-existing
timing-bounded tests in `native::transfer::limits_tests` timed out in two of
four full runs. They passed in my first full run and in isolation. This
change does not touch them. Details are under Commands.

## Scope and Evidence

- **Reviewed:** `6ef41d0881397a4b6235f8f0996e97654ffc3265..28f01678df3a63a9e0256663091640105a0afdb0`
  (14 commits) on `bsneed/loose-per-file`. Frozen head checked out detached in
  a separate worktree (`.scratch-loose-per-file-20261203/ex4a-wt`, since
  removed). The worktree had no uncommitted input; its tree was clean at the
  end of every probe.
- **Untracked files in the main checkout not reviewed as input:**
  `docs/loops/loose-per-file-20261203/{journal,state}.md` (read only for the
  owner rulings) and `docs/reviews/loose-per-file-r6.md` (read only at the
  end, for regressions).
- **Contract:** `docs/loops/loose-per-file-20261203/brief.md` (D1–D6,
  Acceptance); the owner rulings 2026-12-03 R1A-02 and 2026-12-04 #1–#3; the
  coordinator call that home admits a pull under a dry-run entry; PLAN.md
  rev 25 ("Loose units per file", "The same bytes", "Shown and confirmed",
  "Versions"), rev 22 ("Conflicts", "Skip is not neutral").
- **Independence:** `docs/reviews/*` and `docs/loops/*/f*-report.md` were
  not read until after the independent pass and the mutation run. I read the
  owner rulings in `state.md` first, as briefed.
- **Files read in full:** `src/decide.rs`, `decide/per_file.rs`,
  `decide/decision.rs`, `decide/resolve.rs` (+ diff), `decide/rollback.rs`
  (diff), `baseline_files.rs`, `baseline.rs` (diff), `record.rs` (diff),
  `marker.rs` (diff), `plan/decide_all.rs`, `plan/diff_files.rs`,
  `plan/diff_same.rs`, `plan/diff_xfer.rs`, `plan/diff.rs` (diff and the run),
  `plan/types.rs` (diff), `plan/types_files.rs`, `plan/types_digest.rs`,
  `plan/apply_gate.rs`, `plan/ctx.rs`, `plan/files_record.rs`,
  `plan/apply_step.rs` (per-file branch), `plan/apply_files.rs` (lines
  1–140: `as_planned` and the marker), `plan/dirty.rs`, `native/select.rs`,
  `native/transfer_compare.rs`, `native/diff.rs` (`same`),
  `daemon/home_data.rs`, `daemon/home_apply.rs` (`head_of`),
  `daemon/wire_local.rs` (diff), `daemon/leaf.rs` (diff),
  `daemon/leaf_status.rs` (diff), `cli/sync.rs`, `cli/sync_again.rs`,
  `cli/sync_conflicts.rs`, `cli/sync_conflicts_files.rs`,
  `cli/sync_blockers.rs`, `cli/sync_show.rs`, `cli/render.rs` (unit, plan),
  `cli/render_files.rs`, `cli/render_sync.rs` (diff). Tests read:
  `cli/sync_files_tests.rs`, `plan/apply_files_scenario_tests.rs`,
  `native/transfer_compare_tests.rs` (open-file/path test), and the test
  lists of the per-file, same-bytes, again, delete and version test files.
- **Not applicable / out of part A:** the apply halves, backups, journal
  lines, sweep, and home's receiver (part B).

### Commands and results

All commands ran in the worktree with
`CARGO_TARGET_DIR=/Users/bsneed/work/.scratch-loose-per-file-20261203/target-ex4a`
and `/Users/bsneed/.cargo/bin/cargo`.

| Command | Result |
|---|---|
| `cargo fmt --check` | exit 0 |
| `cargo build` | exit 0 |
| `cargo clippy --all-targets -- -D warnings` | exit 0, 0 warnings |
| `cargo test --all-targets` (run 1) | exit 0; lib 987 passed, 0 failed, 1 ignored (`bench_pull_over_mtls_loopback`, a 4 GiB bench ignored on purpose); 2 passed in the other target |
| `cargo test --lib` (runs 2–4; two of them carried an unrelated mutant, one on the unmodified tree) | 2 failures each time: `native::transfer::limits_tests::a_push_deleting_80k_paths_completes`, `…a_push_making_90k_directories_completes`, panicking in `tests_fixture.rs:181` "still not done after …" (the `bounded` timeout) |
| `cargo test --lib -- limits_tests::a_push` (unmodified tree) | 2 passed, 155.9 s, with load average around 30 |

**Suite inconsistency, explained:** the two failures are wall-clock bounds
in pre-existing tests (`limits_tests` is not in the diff;
`tests_fixture.rs` gained two unrelated lines). They pass alone and passed
in run 1. They failed only while the machine's load average was 23–36 from
concurrent reviewer builds. I attribute them to load, not to this change.
They did not affect any mutant verdict below, because each kill names its
own tests.

### Targeted mutants

Each mutant was applied to the worktree, tested, and reverted with a byte
compare and `git diff --quiet`. The tree was verified clean at the end.

| ID | Mutation | Verdict |
|---|---|---|
| M1 | per_file: "both changed, the same now" no longer nothing | Killed (5 per_file tests) |
| M2 | modified-against-deleted → conflict instead of keep | Killed (`modified_against_deleted_keeps_the_modified_copy_both_ways`) |
| M3 | drop the replaced-directory conflict rule | Killed (3 tree tests) |
| M4 | `comparable` ignores mode | Killed (4, incl. `files_of_other_modes_are_a_conflict_and_never_read`) |
| M5 | candidates include skipped conflicts | Killed (`a_dry_run_holds_the_skips_and_the_same_bytes_it_is_sent`, candidates test) |
| M6 | carried pairs held whatever the entries are now | Killed (3 tests, incl. `a_comparison_gone_stale_before_apply_writes_nothing`) |
| M7 | compare: drop the open-descriptor check at finish | Killed (`the_open_file_and_the_path_must_both_still_be_the_entry`; the first run used a filter that missed it) |
| M8 | compare: any bytes agree | Killed (4) |
| M9 | after answers, never show units whose plan changed | Killed (5, incl. both per-file half tests) |
| M10 | per-file view cuts deletions at the preview | Killed (render test and `every_deletion_of_both_halves_is_shown_before_apply_this_plan`) |
| M11 | digest omits the pull half's deletions | Killed (`the_digest_counts_each_sides_deletions_not_edits`) |
| M12 | home admits a push under a dry-run lease | Killed (`the_head_of_the_queue_gets_a_data_connection_and_nobody_else_does`) |
| M13 | daemon gate lets open file conflicts through | Killed (3, incl. `nobody_to_ask_blocks_on_a_file_conflict`) |
| M14 | CLI blockers ignore open file conflicts without a terminal | Killed (`nobody_to_ask_blocks_on_a_file_conflict`) |
| M15 | a skip no longer turns exit 0 into 2 | Killed (4) |
| M16 | a per-file marker no longer forces reading the sidecar (R0-03) | Killed on the full lib run (`a_failed_settle_resumes_per_file_and_moves_nothing`, `a_whole_take_whose_settle_fails_keeps_the_per_file_marker`) |
| M17 | gate accepts a file answer whose take differs from the plan's | Survived on its own tests (the full-run failures were only the load-bound `limits_tests`) — equivalent for reachable input, see Attacks |
| M18 | ignore the 1 GiB budget | Killed (`candidates_stop_at_the_byte_budget_and_smaller_ones_still_fit`) |
| M19 | the answers' dry run compares again instead of carrying | Killed (`the_same_bytes_and_the_skips_are_carried_with_the_answers`) |
| M20 | guardrail 6 no longer spares paths taken from home | Killed (2) |
| M21 | answers `1`/`2` swapped | Killed (9) |
| M22 | *changed* uses the transfer's comparison instead of the whole entry | Killed (`changed_uses_the_whole_entry_and_the_same_the_transfers_fields`) |

### Attacks attempted that found nothing

- **D2 table by hand:** each row, plus tree cases. A leaf deletes `d/` while
  home adds `d/new`: `d` is pushed as a delete and `d/new` pulled; `desired`
  restores `d` on both. Home deletes `d/` while the leaf modifies `d/f`:
  kept, and `d` restored. A kind change (directory→file) on one side with an
  addition under it on the other is one conflict whose answer takes the
  subtree. A kind change over an unchanged child goes over. Directory entries
  carry no mtime (`manifest.rs:49-52`), so adding a child does not read as a
  change of the directory.
- **AC1 scenario** (`apply_files_scenario_tests.rs`): asserts no question,
  push `- a.sh … - stignore` (5) and pull `~ slab-adb.sh` (1), and that the
  new repo is its own unit, untouched by either half. Applied, both sides
  match, a push backup was made, and no leaf backup was made.
- **Excludes:** a path the baseline holds that a new repo now covers is
  absent from both walks (both use the union of both sides' repos and both
  sides' ignored paths), so it reads "both gone" and is never deleted.
- **D3:** `sync_conflicts_files.rs` shows size and an ISO mtime per side, a
  directory as `directory`, a link by its target, a deleted side as
  `deleted`. The three choices match D3's wording. A skip goes in
  `skip_files`, is sent with the answers' dry run (never compared) and with
  the sync, and the run ends with `<unit>/<path>` in red and exit 2. The
  first skip writes the sidecar's `unresolved`: `settles` becomes true
  because the recorded `Sides.unresolved` differs from the old baseline's
  (`diff_files.rs:179-180`). So `status` shows the file in red. I first
  suspected a skip-only unit would not be recorded; tracing `record()`
  disproved it.
- **`--yes` and no terminal:** `--yes` sends `same: None`, compares under a
  sync's lease, and the gate blocks on any open file conflict with exit 2.
  With no terminal, the CLI blocks on the first plan. Both are tested in one
  test, and M13 and M14 are each killed by it.
- **Re-plan after answers:** a new would-be conflict in the answers' plan is
  not compared (the carried set doesn't hold it), so it is open, and the CLI
  blocks before "Apply this plan?". An answered file that is no longer a
  conflict is refused by the gate (`apply_gate.rs:111-123`) with nothing
  written. A whole-unit answer to a per-file unit cannot become `Resolved`
  (`resolvable` requires a table conflict) and is refused by the gate.
- **Digest:** decision (which carries each file conflict and its take), both
  halves' deletions, refusals. A pair no longer held becomes a conflict, so
  the decision differs and the sync is `Changed`. Creates and updates are
  left out as rev 11 intends. `as_planned` holds apply to the sync's own
  change lists.
- **Same bytes, TOCTOU:** home's entry must equal the manifest's (`served`).
  The leaf file must be the manifest entry at open, and at finish both by
  descriptor and by path. A `FileDiscard` drops the pair. Extra or missing
  bytes fail. A broken or refused connection returns what was proven so far
  and fails nothing. M7 and M8 are killed.
- **Home admission:** `head_of(lease, host, writes)` still requires that
  host's lease at the head, started; only reads are admitted under a non-sync
  entry, and a push still needs `BeginPush`'s marker. Hold and Rollback
  entries belong to home's own work, so a leaf cannot present one as its
  own lease.
- **Budget:** 1 GiB per unit. A pair over the remainder is asked about, and
  a later, smaller pair may still fit. That is intentional and tested
  (`candidates_stop_at_the_byte_budget_and_smaller_ones_still_fit`), and
  consistent with PLAN's "a pair past that is asked about".
- **D4:** the sidecar is used only when both sides changed or a per-file
  marker is open, and only for a directory loose unit. When it is
  unusable, the unit is decided whole and the plan says why
  (`decide_all.rs:54-56`). Every baseline write goes through
  `put_with_files` or `baseline::remove`. No other path writes a loose
  baseline (`git grep` of `baseline::store` outside reads).
- **Sidecar integrity:** the name is keyed to (rel, at, leaf, home). It is
  checked again on load, and a version mismatch makes it unusable, not an
  error. The sidecar is written before the baseline, and the unit's other
  sidecars are pruned after. `Sides` is sorted by the derived `Ord`, whose
  first field is `rel`, so it agrees with the `binary_search` by `rel`.
- **Versions:** `Cargo.toml` is 0.4.15; `WIRE_VERSION` stays 5,
  `DATA_VERSION` 1, and `LOCAL_WIRE_VERSION` goes to 8. `Baseline`,
  `UnitState` and `Agree` are unchanged. A per-file marker is record version
  2, which 0.4.14 refuses rather than resume whole (tested in `marker.rs`
  with a version-1-only reader). A 0.4.14 home refuses the dry-run pull, so
  the comparison yields nothing and the file is asked about; a 0.4.14 home
  is covered by
  `against_an_older_home_an_answer_or_a_skip_is_the_plan_applied`.
- **M17:** the plan's take on a file conflict is set from the first answer
  naming that path, so the gate's `c.take == Some(r.take)` differs only
  when two contradictory answers name one path. The CLI never sends that,
  and only the local CLI speaks local wire. This is not a test defect.
- **Guardrails:** guardrail 1 (`dirty_target`) applies to repo targets only,
  so neither loose half needs it. 3 and 4 run per half, 5 bounds both
  halves, and 6 runs on a resumed unit's pull half, sparing taken paths
  (M20 killed).
- **Files ≤ ~300 lines:** the largest changed files are
  `cli/sync_tests.rs` (300), `plan/tests_more.rs` (299), `plan/mod.rs` (297)
  and `plan/apply_files_rows_tests.rs` (293). **No Tokio:** none in
  `Cargo.toml`, `Cargo.lock` or `src`.

## Checklist Results

### 1. Panic & Crash Paths
No issues found. Checked: `per_file.rs` (all lookups use `get`; the
`debug_assert` there is unreachable, since the kept row has one side
absent), `baseline_files.rs` (`unwrap_or_default` on serializing a tuple of
strings and states), `transfer_compare.rs`, `sync_conflicts_files.rs`
(mtime cast clamped with `max(0)` and `try_from`). One theoretical case:
the batch slice offset `at + n` (`transfer_compare.rs:164-165`) uses sizes
from home's frames. Home is the authenticated peer, so this has no
realistic trigger.

### 2. Concurrency & Thread Safety
No issues found in scope. The comparison runs under the plan's lease, and
home checks the head again as it serves (`still`). The carried pairs make a
later plan independent of a second read (R3-02).

### 3. Resource Management
No issues found. A comparison streams one chunk at a time and holds only
the current chunk. Sidecars are pruned after each baseline write and
dropped with the baseline.

### 4. Error Handling & System Boundaries
No issues found. A comparison that fails degrades to asking, which is the
intended behaviour. An unusable sidecar degrades to a whole decision and
says why. Stale answers and skips are refused with messages that name the
path.

### 5. Input Validation & Security
No issues found. The only new capability is home serving reads under a
dry-run lease, which is scoped to the lease holder and the units it is
subscribed to. A push is still refused (M12 killed). No dependencies were
added.

### 6. Semantic Correctness
No issues found. D2 is implemented per row (table in `per_file.rs:5-14`;
each row has a test). D3, skip, red output, exit 2, `--yes`, no terminal,
deletions before the question (also after answers), the plan-compare digest,
same bytes (owner ruling R1A-02), and ruling #1 (EXA-04) were all traced to
code and checks.

### 7. Architecture & Design
No issues found. The decision stays on the leaf. Each half reuses
`native::diff` through `select::desired` and `half`, so ordering, parents
and deletions come from the existing transfer code. The comparison reuses
the pull protocol unchanged.

### 8. Test Quality
No issues found. The acceptance scenario, every D2 row, D4
(`apply_files_migrate_tests`), resume, skip and exit 2, `--yes` and no
terminal, and mixed-version fallback each have tests that assert outcomes on
disk and on the terminal. 21 of 22 mutants were killed by the tests named
above; the survivor is an equivalent mutant for reachable input. The two
load-bound `limits_tests` failures are recorded under Commands.

### 9. Code Organization
No issues found. Files are at or under ~300 lines. The subscribe code moved
out of `daemon/leaf.rs` and `cli/render.rs` into their own files; the pieces
I compared moved unchanged. I saw no dead code or stale TODOs in scope.

## Severity Summary

- Critical: none.
- Major: none.
- Minor: none.
- Nit: none.

## Prior Finding Resolutions (regression check)

This is a fresh review, not a follow-up. I read the prior reports only after
the independent pass, to check for regressions in part A's scope.

- **E3A-01** (exit3-a, minor test gap: the per-file halves of "deletions
  changed after answers" were not pinned): fixed.
  `a_per_file_pull_half_whose_deletions_changed_is_shown_again` and
  `a_per_file_push_half_whose_deletions_changed_is_shown_again` exist and
  kill M9.
- **R4-01 / EXA-04** (show every changed unit after answers): still correct
  at `28f0167` (M9 killed by 5 tests).
- **R3-01 / R3-02** (skips not compared; same bytes carried, not re-read):
  still correct (M5 and M19 killed).
- **R0-03** (a per-file marker forces the sidecar): still correct (M16
  killed).
- R5 and R6 findings (backup runs, journal, home's displaced path, R6-01
  whole-take reporting) are part B's scope and were not re-verified here.

New correctness or safety issues: no

## What's Done Well

- The per-path table is small and literal (`per_file.rs`), and its two tree
  rules are expressed once. The halves then go through the ordinary diff, so
  the per-file feature added no second transfer planner.
- The same-bytes comparison is fail-closed at every step and reuses the
  pull protocol unchanged, so a 0.4.14 home degrades to a question, not to a
  failure.
- Carrying the compared pairs through the answers' dry run and the sync,
  held by exact entry equality, makes the confirmed plan the plan that is
  applied.
- The tests pin behaviour rather than shape: on-disk results, the exact
  requests the CLI sent, and question ordering relative to "Apply this
  plan?".
