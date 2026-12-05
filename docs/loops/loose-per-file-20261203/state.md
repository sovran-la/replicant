# Loop loose-per-file-20261203 — state

Status: COMPLETED (local branch only; not pushed, no PR, not installed, per authorization). Finished under Brandon's finish rule: the last exit review (EXIT4) found only non-safety minors/nits, recorded in todos.md.
Objective: per-file three-way sync for loose units (Brandon's brief, 2026-12-03; see brief.md).
Base: bsneed/bind-retry @ 6ef41d0 (unmerged 0.4.14). Branch: bsneed/loose-per-file. Final source: 28f0167 (0.4.15); docs commit on top.
Scratch: /Users/bsneed/work/.scratch-loose-per-file-20261203/ removed (9.0 GiB freed). All fixer reports copied into this directory first.

## Acceptance evidence (on 28f0167)
- AC1: plan::apply::tests::files_tests::scenario (it_is_five_push_deletes_and_one_pull_with_no_question; it_applies_both_halves_and_the_next_plan_is_unchanged).
- AC2: per-file table rows (decide::per_file tests incl. tree/same), D4 (apply_files_migrate_tests), resume (apply_files_resume_tests, late, report, keeps), skip/exit 2 and --yes/no-terminal blocking (cli sync_files_tests, apply_files_rows_tests), D5 guarantees (apply_files_guard_tests, backup tests, rollback, unserved). Mutation-checked by every review round.
- AC3: coordinator gates on 28f0167: fmt --check 0, build 0, clippy --all-targets -D warnings 0, test --all-targets 987 lib passed / 1 ignored (pre-existing bench), real_binary 2 passed. Base 6ef41d0: 811 / 1 / 2.
- AC4: no Tokio, no new deps; touched files ≤ 300 lines (daemon/mod.rs 305 pre-existing, untouched).
- AC5: 0.4.15 — WIRE_VERSION 5 and DATA_VERSION 1 unchanged, Baseline/UnitState/Agree unchanged; mixed 0.4.14/0.4.15 sync (0.4.14 home only misses a per-file Report; a downgraded leaf refuses a v2 per-file marker). Confirmed by R1-A, R3 and every EXIT-A. Cargo.toml/lock + PLAN rev 25 line in fa63bd9.

## Owner decisions during the run
- 2026-12-03 R1A-02: content compare for would-be conflicts of equal-size, equal-mode regular files (3f24dbe).
- 2026-12-04 #1: EXB-01 etc. + EXA-04 (show every unit whose plan changed after answers) (76de824).
- 2026-12-04 #2: .~N keeps + fail-loudly (6bdb1b5), superseded by #3.
- 2026-12-04 #3: fresh backup run per attempt, journaled at first keep; R5-02 on home (28f0167).
- Coordinator call (in todos.md for confirmation): home admits a pull data connection under a dry-run queue entry.

## Commits
8111593 design; 29229ad R0; fa63bd9 0.4.15 impl; fae185d R1; 9bcc871 F1; 3f24dbe F2; 2f9aa97 R2/R3; d5b0276 F3; a646d63 EXIT1; 76de824 F4; 3d53200 R4/EXIT2; 6bdb1b5 F5; cf91b00 R5/EXIT3; 28f0167 F6; then the R6/EXIT4 + record commit.

## Findings
All R0, R1A/B, R2, R3, EXA/EXB, R4, E2A/E2B, R5, E3A/E3B findings fixed and verified in later rounds, or rebutted and accepted (R1A-01's suggested algorithm, R1B-05/M20, F2's M16/M17), or superseded by ruling #3. Open: todos.md (E4B-01, E4B-02, R6-01, R6-02/E4B-03, E2B-04).

## Agents
All terminal: 7d02e600 W1; 6bab2aeb R0; 1d1aa051 W2; 71958a44, f107377c R1; fef90b1a F1; 7c708929 F2; 58d265db R2; 398ca46a R3; 3a2c9dc8 F3; fa379098, 57c4e11c EXIT1; b330b54f F4; c87a4764 R4; b268c5ad, 2db5a1ae EXIT2; 0c144159 F5; a2e478fd R5; 56769b0d, 36baadbc EXIT3; 7ae38e53 F6; d2771856 R6; 10f46cd6, d4a735fb EXIT4.

## Next action (Brandon)
Decide on todos.md (E4B-01 matters only for a macOS home); confirm the dry-run read admission; then push/PR/merge per your workflow.
