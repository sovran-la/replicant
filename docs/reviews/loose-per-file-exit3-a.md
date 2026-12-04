# Exit-gate review 3, part A: per-file sync for loose units (0.4.15)

Review date 2026-12-04. Fresh full exit-gate code review, part A of two, for
loop run `loose-per-file-20261203`.

**New correctness or safety issues: no.**

## Summary

The change decides a loose unit that both sides changed file by file against
a sidecar of both sides' baseline manifests. Only files changed differently on
both sides are asked about, one at a time; would-be conflicts between two
regular files of one size and mode are settled by comparing their bytes over
an ordinary pull. Part A covers the decision side (the per-path table, the
sidecar, the D4 fallback), the person-facing side (the dry run's halves, the
questions, skips, blocking, every deletion shown before "Apply this plan?",
the digest, the re-plan after answers), the same-bytes comparison and home's
admission of it, the version decision, and acceptance coverage.

All of it holds up. I found no correctness or safety defect in that scope. The
one finding is a test gap on the 2026-12-04 owner ruling: the code shows a
per-file unit again when its halves change in the re-plan, but no test pins
that, and a mutant that drops the pull half from the comparison passes the
whole suite. A probe shows that mutant letting a deletion be confirmed without
ever being shown (E3A-01, minor, test gap; no code defect).

## Scope and Evidence

- **Reviewed:** the whole change `6ef41d0..6bdb1b5` on `bsneed/loose-per-file`.
  Base `6ef41d0`, head `6bdb1b5b1f0fdb55ded924aeb5b964a874f713ad` (12
  commits, 153 files). Reviewed in a detached worktree at `6bdb1b5`, created
  for this review and removed afterwards.
- **Uncommitted inputs:** none reviewed. The main checkout had untracked
  `docs/loops/loose-per-file-20261203/{journal,state}.md` at the start. Both
  are loop bookkeeping, not part of the candidate.
- **Contract:** `docs/loops/loose-per-file-20261203/brief.md` (D1–D6,
  Acceptance), the owner rulings of 2026-12-03 and 2026-12-04 given in the
  brief to this review, and `docs/PLAN.md` rev 25 ("Loose units per file", "The
  same bytes", "Conflicts", "Skip is not neutral", "Versions"). The repo has no
  `AGENTS.md` or `REVIEW.md`.
- **Independence:** I formed my view from the brief, PLAN.md and the diff
  first. Only after that did I read `docs/reviews/loose-per-file-exit2-a.md`,
  `-exit2-b.md` and `-r4.md`, to check for regressions. I did not read the
  `f*-report.md` implementation reports.

### Commands and results (worktree at 6bdb1b5, `CARGO_TARGET_DIR=…/target-ex3a`)

| Command | Result |
|---|---|
| `cargo fmt --check` | exit 0 |
| `cargo build --all-targets` | exit 0 |
| `cargo clippy --all-targets -- -D warnings` | exit 0, 0 warnings |
| `cargo test --all-targets` (first run) | exit 101: 976 passed, 1 failed, 1 ignored (lib). The failure was `daemon::remote::bind_real_tests::one_ready_and_one_absent_fail_once_naming_only_the_absent_one`: `could not bind 127.0.0.1:52610: Address already in use`. Cargo stopped at that binary, so the integration target did not run. |
| `cargo test --lib bind_real_tests` | 8 passed |
| `cargo test --all-targets --no-fail-fast` (rerun) | exit 0: lib 977 passed, 1 ignored; `tests/real_binary.rs` 2 passed |

The bind failure is a port collision. Other reviewers' builds and tests were
running on the machine at the same time (load average about 40), the code is
untouched by this change, and the test passes alone and in the full rerun. It
is environmental, not a regression. Under the same load, the two
`native::transfer::limits_tests` (80k and 90k paths) timed out at 240s in
every mutant run. They passed in the clean rerun, and they fail in every run
whatever the mutation, so they are discounted below.

Other checks:
- **File sizes:** every changed `.rs` file is at most 300 lines (largest:
  `src/cli/sync_tests.rs` 300, `src/plan/tests_more.rs` 299, `src/plan/mod.rs`
  297).
- **Tokio:** none in `Cargo.toml`, `Cargo.lock` or `src`.
- **Dependencies:** the only `Cargo.lock` change is the version bump; nothing
  was added.
- **AI attribution:** none in the commit messages or added lines.

### Mutation probes (isolated worktree, each mutant reverted; tree confirmed clean afterwards)

Each mutant ran `cargo test --lib`. "Killed by" lists the failing tests other
than the environmental timeouts named above.

| ID | Mutation | Result |
|---|---|---|
| M01 | per_file: drop the "both changed, the same now" row | killed by 7, incl. `both_gone_and_both_the_same_now_are_nothing` |
| M02 | `comparable`: ignore mode | killed by `comparable_is_two_regular_files_of_one_size_and_mode`, `files_of_other_modes_are_a_conflict_and_never_read` and 2 more |
| M03 | diff_same: no 1 GiB budget | killed by `candidates_stop_at_the_byte_budget_and_smaller_ones_still_fit` |
| M04 | compare `finish`: skip the path re-check | killed by `the_open_file_and_the_path_must_both_still_be_the_entry` |
| M05 | compare `feed`: every chunk "agrees" | killed by 5, incl. `the_same_size_and_other_bytes_is_still_a_file_conflict` |
| M06 | `held`: match home's entry only | killed by `a_carried_pair_either_side_changed_since_is_not_held` and 1 more |
| **M07** | `sync_again::differs`: leave the per-file pull half out of the view | **survived** (see E3A-01) |
| M08 | home: a pull needs a sync's entry again (0.4.14 admission) | killed by 13 |
| M09 | digest: leave out the pull half's deletions | killed by `the_digest_counts_each_sides_deletions_not_edits` and 1 more |
| M10 | render: cut deletions at the preview too | killed by `every_deletion_of_both_halves_is_shown_before_apply_this_plan` and 1 more |
| M11 | `files_of`: drop "a per-file marker is open" (R0-03) | killed by `a_failed_settle_resumes_per_file_and_moves_nothing` and 1 more |
| M12 | blockers: a per-file unit never blocks without a terminal | killed by `nobody_to_ask_blocks_on_a_file_conflict` |
| M13 | `changed_under`: count deletions under a kind change | killed by `a_kind_change_over_paths_gone_on_both_goes_over` |
| M14 | `as_planned`: ignore the conflicts | killed by `a_comparison_gone_stale_before_apply_writes_nothing` |
| M15 | `Reading::open`: skip the entry check | killed by `the_open_file_and_the_path_must_both_still_be_the_entry` |
| M16 | CLI re-plan does not carry the same bytes | killed by `the_same_bytes_and_the_skips_are_carried_with_the_answers` |
| M17 | CLI sync does not carry the same bytes | killed by the same test |
| M18 | files_record: drop the compared-entry row | killed by 6 |
| M19 | candidates: compare skipped files too | killed by `a_dry_run_holds_the_skips_and_the_same_bytes_it_is_sent` and 1 more |
| M20 | `finish`: skip the length and EOF checks | killed by `a_leaf_file_changed_while_it_was_read_is_not_the_same` |
| M21 | CLI re-plan does not send skips | killed by `the_same_bytes_and_the_skips_are_carried_with_the_answers` |
| M22 | gate: a per-file answer need not match the take | survived; near-equivalent (below) |

M22 is near-equivalent. The daemon's plan takes each file's `take` from the
same `Resolution` list the gate checks, so the two can differ only when one
request carries two contradictory answers for the same path. The CLI never
sends that. Not a finding.

**Probe for M07** (temporary test, reverted). Setup: a repo conflict `work/r`
answered `1`, and loose unit `work` decided per file with no file conflict
(`a.txt` changed here, `b.txt` on home). Home deletes `work/c.txt` between the
first dry run and the dry run of the answers.

- **On `6bdb1b5`:** "changed since the plan above:" shows `work` with
  `← here: 1 changed, 1 deleted` / `- c.txt` before "Apply this plan?". The
  test passes, and `c.txt` is deleted on apply.
- **Under M07:** the section shows only `resolved:`. `- c.txt` appears nowhere
  before "Apply this plan?", and the probe fails at its "shown again"
  assertion. The rest of the suite passes.

### Attacks attempted that found nothing

- **Path ordering:** path order and subtree skipping (`whole`) with names that
  sort between a directory and its children (`a`, `a b`, `a.txt`, `a/x`).
  Descendants always follow their prefix.
- **Excludes changing between syncs:** a directory becomes a repo, so the
  union excludes it from both walks. The table sees None/None on both sides
  and moves nothing. The AC1 test exercises the real case.
- **Budget across plans:** a later plan only drops candidates (answers,
  skips), so a pair carried from the first plan is never pushed out of the
  budget. A new candidate appearing would change the conflicts, and so the
  digest.
- **0.4.14 home:** home refuses the pull under a dry run's queue entry, so
  `same_bytes` returns empty and the file is asked. A skip or an answer then
  carries `same: Some([])`, so the sync's plan never settles what the person
  was asked (`against_an_older_home_an_answer_or_a_skip_is_the_plan_applied`).
- **Malformed batches from home:** `frame::unbatch` checks the summed file
  sizes against the bytes carried with `checked_add`, so `bytes.get(at..at+n)`
  in `transfer_compare.rs:163` cannot overflow or panic.
- **Concurrent queue entries:** a dry run's pull admission relies on `head_of`
  finding the lease's entry with `started_at` set. Only position 0 is ever
  started (`queue.rs:189-193`), so a dry run cannot read home beside another
  host's sync.
- **Write paths under a dry run's lease:** `serve::answer` sends on a pull
  only (`serve_pull::send`) and never writes, so the dry-run admission can
  only read.

## Checklist Results

### 1. Panic & Crash Paths
No issues found. Scope: `per_file.rs`, `select.rs`, `baseline_files.rs`,
`transfer_compare.rs`, `diff_same.rs`, `sync_conflicts_files.rs`,
`render_files.rs`, `types_digest.rs`.
- `per_file.rs:174` has a `debug_assert` whose invariant holds: a kept path
  has one side absent, and a replaced directory needs both sides present.
- Comparison slicing is bounded by `unbatch`'s check.
- `side()` turns an mtime into seconds with `max(0)` and `try_from` falling
  back to 0.
- `hex16` takes a fixed 16 bytes of a SHA-256 digest.
- `file()` uses `unwrap_or_default` on serializing a tuple of strings and
  states, which cannot fail.

### 2. Concurrency & Thread Safety
No issues found.
- The comparison runs under the dry run's lease, inside `supervised`, which
  watches the lease. It stops on abort.
- Home's admission keeps "the head of the queue" exclusive, as above.
- TOCTOU on the leaf's copy: `Reading::open` checks the path's entry and the
  opened descriptor (`source::unchanged`), and `finish` checks both again plus
  EOF and the length.
- TOCTOU on home's copy: home's entry must equal its manifest's; a file home
  sees change while sending is discarded.
- Plans after the first carry the pairs and hold each only while both entries
  are exactly as compared (`held`). At apply, a pair no longer held is a
  conflict again, so `as_planned` fails and nothing of the unit is written.
- An edit after apply's decision lands in the record. The record is then not
  exact, and both hashes go `unresolved`.

### 3. Resource Management
No issues found.
- The comparison streams a chunk at a time (`buf` is resized to the chunk),
  opens one leaf file per entry, and closes each when it drops.
- One data connection is used, ending with `Done`.
- Sidecars: written before the baseline, others pruned after it. `remove`
  drops them with the baseline. A baseline written without a sidecar drops
  the unit's sidecars.
- A stale sidecar left by a 0.4.14 downgrade is harmless (keyed to another
  baseline) and goes at the next write.

### 4. Error Handling & System Boundaries
No issues found.
- "Unreadable → ask, never fail" holds. In `same_bytes`, every failure (leaf
  source, connect or refusal, a frame error, a `Fail` from home, abort) leaves
  the pairs not yet proven out of the set, and the result of `supervised` is
  deliberately discarded (`transfer_compare.rs:116`).
- The comparison's failures are silent to the person. The contract asks only
  that the file be asked as before, and it is. Context, not a finding.
- The sidecar distinguishes four cases, each with its own `why`: missing,
  unreadable, another version, another baseline. The plan appends
  `; decided whole: <why>` to the conflict (`decide_all.rs:54`).

### 5. Input Validation & Security
No issues found.
- **New capability:** home now serves a pull, which only reads, under a dry
  run's queue entry (`home_data.rs:124-125,147`; `home_apply.rs:32-55`). The
  requirements are the same pinned-host admission, the same host, a started
  head-of-queue entry, a unit home serves this host, and home's own policy
  excludes. A host can now read, during a dry run, exactly what it could
  already pull during a sync. Writes still need a sync's entry, and a push
  still needs its marker. Justified by the 2026-12-03 ruling.
- **Comparison input from home:** only paths that were asked, with home's
  manifest entry, are compared (`served`).
- **Paths:** per-file paths come from both sides' manifests, which are walked
  under the unit; answers and skips name paths that must match an open
  conflict in the plan, or the gate blocks.
- No new dependencies.

### 6. Semantic Correctness
No issues found. Traced against the contract:

- **D2 table** (`per_file.rs:132-210`). *Changed* compares each side with its
  own baseline entry, every field; *the same* is the transfer's comparison.
  Rows:
  - one side changed → that side's copy goes over (push or pull, including
    deletions);
  - both changed, alike → nothing;
  - modified against deleted → kept, sent to the side that deleted it;
  - otherwise → conflict.

  The tree rules behave as PLAN.md says (traced by hand):
  - a kind change against an addition or modification under it is one
    conflict at the path, and its answer takes the subtree;
  - deletions under it do not count (R0-09);
  - home deletes `d/` while the leaf adds `d/new`: `select::desired` keeps
    `d/` on both, from the source, else the target.
- **Same bytes (2026-12-03 ruling).**
  - Only open (unanswered, unskipped) would-be conflicts whose two sides are
    regular files of equal size and mode are compared (`candidates`,
    `comparable`).
  - Equal bytes settle with no question and no transfer.
  - `files_record.rs:114` records each side's entry as compared.
  - Exactness then decides whether the hashes stand.
- **D3.** One question per file. Header `File conflict: <unit>/<path>`; each
  side shows size and mtime (`directory`, `link → t`, `deleted` otherwise);
  `1) use <home>'s copy`, `2) use <leaf>'s copy`, `s) skip`.
  - **Skip:** the file is in neither half; the rest goes; the red list is
    printed, and exit 2 (`sync.rs:149-155`); the sidecar records it as
    unresolved, and `status` shows it in red.
  - **Without a terminal:** `blockers(.., unasked=true)` → exit 2, "blocked;
    nothing written".
  - **`--yes`:** the daemon's gate blocks open file conflicts
    (`apply_gate.rs:45-66`) → `Blocked`, exit 2.
- **D4.** `files_of` reads the sidecar only when both sides changed or a
  per-file marker is open. An unusable sidecar means the unit is decided
  whole, and says why. Every loose baseline is written with its sidecar
  (tested by `no_manifests_decide_whole_once_and_the_next_baseline_carries_them`).
  A per-file marker without a sidecar is a whole conflict the person may
  answer (`resolve.rs`, change at lines 64-78).
- **Deletions before "Apply this plan?".**
  - *First plan:* both halves list every deletion without `--verbose`
    (`render_files.rs:73-94`).
  - *After answers (2026-12-04 ruling):* the answered units and every unit
    whose decision, refusals, whole diff, per-file halves or deletion note
    differ are shown (`sync_again.rs:39-56`); the probe confirms it for a
    per-file pull half.
  - *Without a re-plan* (skips only): the sync is held to the first plan's
    digest. The digest counts each half's deletions per side
    (`types_digest.rs:34-59`).
- **Plan compare at apply.** Both halves are decided again, holding the
  carried pairs, and must equal the plan's change lists and conflicts, with
  no listed path moved since (`apply_files.rs` `as_planned`).
- **Context, not a finding:** a *whole* unit's diff, including a rev-22
  resolved take shown again after answers, is still cut at `DIFF_PREVIEW`
  (12 lines) with "N deleted" and "… more (--verbose)". The probe output shows
  this for `work/r`. It is rev-22 behaviour this change does not touch;
  PLAN.md rev 25 lists every deletion for per-file halves only ("the other
  lines are cut at the preview as a unit's are"). If the 2026-12-04 ruling is
  meant to cover every deletion of a whole unit too, that is a separate
  decision for the owner.

### 7. Architecture & Design
No issues found.
- The decision is the leaf's; home's only change is the read-only admission.
- Each half is the existing change list between its target and the target
  `desired` makes it, so ordering, parents, kind changes and deletions are
  `native::diff`'s and not duplicated.
- The sidecar keeps `Baseline` unchanged (it is read on every plan and copied
  to home by `Agree`).
- The comparison reuses the pull protocol (`Get`, batch or start and chunks,
  `Done`) with no new frame.
- The CLI re-plan, the sync, and apply each carry a single
  `Option<Vec<SameRef>>`: `None` compares, `Some` holds. This keeps
  "compare once per sync" in one place (`diff_same::confirmed`).

### 8. Test Quality
One finding, E3A-01.

**E3A-01 — minor — not SAFETY in code (test gap on the 2026-12-04 owner
ruling).**
- **Location:** `src/cli/sync_again.rs:47` (the view's per-file halves) at
  `6bdb1b5`; tests in `src/cli/sync_again_tests.rs` and
  `src/cli/sync_files_tests.rs`.
- **Contract:** the owner ruling of 2026-12-04: "after answers, every unit
  whose planned transfer or deletions changed in the re-plan is shown before
  'Apply this plan?'"; brief D5 ("the plan showing deletions before 'Apply
  this plan?'").
- **What:** the code is right. `differs` compares both per-file halves' change
  lists. No test pins the per-file part:
  - `a_pull_whose_deletions_changed_is_shown_again` exercises a whole repo
    pull;
  - `a_unit_new_in_the_re_plan_is_shown_before_the_question` exercises a new
    unit;
  - `a_unit_the_plan_of_the_answers_changes_is_shown_before_apply_this_plan`
    exercises a whole unit too.

  Mutant M07, which drops the pull half from the view, passes the whole suite.
- **Scenario (reproduced with the probe above):**
  1. A repo conflict is answered `1`.
  2. Loose unit `work`, decided per file with no file conflict of its own,
     gains a pull-half deletion (`- c.txt`, home deleted it) between the two
     dry runs.
  3. Under M07, `work` is not shown again, and nothing lists `- c.txt` before
     "Apply this plan?". Its decision (`per file`, no conflicts) and its
     whole-diff view are unchanged, and the sync is held to the re-plan's
     digest, which includes the deletion.
  4. The person's `y` deletes `c.txt` here unseen.

  On `6bdb1b5` the deletion is shown. A regression of this one line would go
  unnoticed and would confirm a deletion nobody saw.
- **Fix:** add the probe as a test. Assert that `- c.txt` appears between
  `resolved:` and `Apply this plan?`, and not in the first plan. Add a twin
  for the push half (the leaf deletes a file during answering → `→ home: …
  deleted`, `- <path>`), since dropping `f.push.changes` from the view is
  pinned only incidentally, if at all.

**Acceptance coverage** (verified by reading the tests and by the kills
above):
- **AC1:** `it_is_five_push_deletes_and_one_pull_with_no_question` and
  `it_applies_both_halves_and_the_next_plan_is_unchanged`. Exact push half
  (5 deletes), pull half (`~ personal/slab-adb.sh`), no question, the new repo
  untouched by the halves, push backups kept on home, and the next plan
  unchanged. The CLI twin is
  `changes_on_both_sides_to_different_files_ask_only_to_apply`.
- **Every D2 row:** `per_file_tests.rs` (neither changed, each side's change
  each way, both gone, alike, the same edit twice, modified against deleted
  both ways, added on both alike or differently, modes, the whole entry versus
  the transfer's fields, excluded paths); `per_file_tree_tests.rs` (kind
  changes); `apply_files_rows_tests.rs` end to end.
- **D4:** `apply_files_migrate_tests.rs`.
- **Skip and exit 2:**
  `a_skipped_file_lets_the_rest_go_and_ends_the_run_with_exit_2` and
  `a_skipped_file_conflict_leaves_the_file_and_the_rest_goes`.
- **`--yes` and no terminal blocking:**
  `nobody_to_ask_blocks_on_a_file_conflict` and
  `an_open_file_conflict_blocks_and_nothing_is_written`.
- **Same bytes:** the `apply_files_same*` tests, `transfer_compare_tests`,
  and `daemon_same_bytes_tests` (home admission, killed by M08).

### 9. Code Organization
No issues found.
- Files are at most 300 lines, and `src/daemon/mod.rs` is untouched.
- The `render.rs` and `leaf.rs` splits (`render_subscribe.rs`,
  `leaf_subscribe.rs`) move code unchanged.
- Comments carry the review IDs they answer, consistent with the codebase.
- R4-02 (two comments run together at `apply_each.rs:72-75`) is fixed at
  `6bdb1b5`.

## Version 0.4.15

Sound.
- `WIRE_VERSION` stays 5 and `DATA_VERSION` stays 1. `wire.rs` is unchanged,
  and the `Baseline`, `UnitState` and `Agree` shapes are unchanged.
- The new fields on structs home reads (`AppliedUnit.pulled`,
  `PlannedUnit.files` and `unresolved`) are `serde(default)`, and nothing on
  the home side uses `deny_unknown_fields`.
- A 0.4.14 home fails to parse a `Report` naming `per file`. PLAN.md documents
  this, as with 0.4.12's `resolved`.
- 0.4.14 refuses a pull under a dry run's entry, and the fallback asks
  instead. A 0.4.14 leaf never makes such a request of a 0.4.15 home.
- The per-file marker is record version 2, local to the leaf. 0.4.14 refuses
  it (fail-closed), which is tested.
- Local wire goes from 7 to 8: one machine, one install.

A mixed 0.4.14/0.4.15 pair still syncs, so this is a compatible feature:
0.4.15 is the right number.

## Severity Summary

- **Critical:** none.
- **Major:** none.
- **Minor:** E3A-01 (test gap) — `src/cli/sync_again.rs:47`;
  `src/cli/sync_again_tests.rs`.
- **Nit:** none.

New correctness or safety issues: no

## Prior Finding Resolutions (regression check; prior reports read after the independent pass)

This is not a follow-up in this review series. I checked earlier reviews only
for regressions in part A's scope.

- **R4-01** (the EXA-04 test did not pin "deletions changed", or units new in
  the re-plan): fixed for whole units by `sync_again_tests.rs`, both tests
  present and passing. The per-file half of the same ruling remains unpinned;
  that is E3A-01, a new ID, since R4-01's scenario was the whole-unit one.
- **R4-02:** fixed (see section 9).
- **EXA-04** (re-plan shows changed units): behaviour still correct at
  `6bdb1b5`; probes pass.
- **exit2-a:** reported no new issues; nothing in part A's scope regressed.
- **E2B-01** (resumed take of home's copy keeping every copy) and the E2B
  test gaps are in part B's scope (backup and apply). I did not re-verify
  them.

## What's Done Well

- **The comparison is fail-closed.** Every proof obligation (home's entry,
  the leaf's entry at open, the descriptor, the path after reading, EOF and
  length, every byte) has its own mutant killed by a named test. Failure only
  ever asks the question.
- **"Compare once per sync" is enforced by construction.** `None` compares and
  `Some` holds; the CLI re-plan, the sync and apply all carry the pairs. A
  pair that drifted becomes a conflict the confirmed plan did not show, so
  nothing of the unit is written. R3-02's failure mode cannot recur.
- **Each half is the existing diff between a target and its desired self.**
  No second implementation of order, parents, kind changes or deletion; the
  tree rules live in two small functions (`desired`, the `whole` and
  `replaces_dir` logic) with focused tests.
- **The digest counts each side's deletions separately.** Rendering lists
  every deletion of both halves regardless of `--verbose`, and each of those
  is pinned by a test that a mutant breaks.
- **The version reasoning is explicit and checked against what home actually
  parses,** including the fail-closed per-file marker under 0.4.14.

## Cleanup

- Worktree `…/.scratch-loose-per-file-20261203/ex3a-wt` removed
  (`git worktree list` shows only the main checkout).
- `target-ex3a` and the probe directory deleted.
- The main checkout's tracked files were never touched; this report is the
  only file written.
