# F3 report: fix round 3 (loop loose-per-file-20261203)

Branch `bsneed/loose-per-file`. Base: HEAD `2f9aa97`. All changes are uncommitted (the coordinator owns git).
Baseline before any edit: `fmt --check` clean, 945 lib passed / 1 ignored, real_binary 2 passed.

## Resolutions

### R2-01 (minor test gap): fixed
- **Test:** `src/plan/apply_files_late_tests.rs:72-83`, in
  `plan::apply::tests::files_tests::late::a_pushed_file_not_as_sent_stops_the_unit`.
  It asserts that home has exactly one push, that `runs[0].reported` is set, that
  `runs[0].changes == ["~ pushed.txt"]`, and that home journaled a `push interrupted`
  line for `work`.
- **Mutant N10:** `apply_files_finish.rs`, `let push = h.fenced.then_some(..)` replaced
  with `None`. The test **fails** at the `reported` assertion (line 76). It passes on
  the code.
- **Process note:** I reverted this one mutant with `git checkout -- src/plan/apply_files_finish.rs`
  instead of by hand. I had not edited that file, so the content is identical to HEAD.
  Every later mutant was reverted by hand, and `git diff` was compared byte for byte
  against a snapshot.

### R3-01 (minor): fixed
**Change.** A file the person answered or skipped is never compared in any plan of the
sync. Every plan after the first now carries the first plan's comparison results
instead of reading again, which also fixes R3-02.
- `src/daemon/wire_local.rs:54-61`: `LocalRequest::DryRun` gains `skip_files: Vec<FileRef>`
  and `same: Option<Vec<SameRef>>`, both `#[serde(default)]`. The local wire stays 8:
  v8 was introduced on this unreleased branch (`fa63bd9`), so I only updated its
  comment.
- `src/cli/sync.rs:134,183-192`: the resolved re-plan sends `answers.resolve`,
  `answers.skip_files` and `same: Some(first_plan.same_bytes())`.
- `src/daemon/leaf.rs:100-118,154-176`: `planning` now takes `&SyncOpts`, and builds
  every `LeafCtx` field (accept_rollback, resolve, skip_files, same) from it. The DryRun
  arm builds a `SyncOpts` from the request. The DryRun and Sync paths therefore set up
  the context identically.

**Regression test.**
`daemon::apply_tests::same_bytes::a_skipped_file_is_not_compared_when_the_answers_are_planned_again`
(`src/daemon/daemon_same_bytes_tests.rs`, declared from `daemon_apply_tests.rs`).
- It runs end to end through the real `cli::sync::run`, the leaf daemon, and home over
  mTLS.
- Setup: the leaf's `b.txt` is mode 000 for the first dry run only. `a.txt` is a real
  conflict.
- Answers: `1` (take home's `a.txt`), `s` (skip `b.txt`), then `y`.
- **Before the fix it failed for the reported reason.** The resolved plan dropped
  `b.txt`, and the run printed "the plan changed after it was shown; nothing written",
  failing the assert at the `!out.contains("the plan changed")` line. I ran it on HEAD
  plus only the new test file.
- After the fix: exit 2 (`b.txt` skipped), and `a.txt` holds home's copy.

**More tests.**
- `daemon::apply_tests::same_bytes::a_dry_run_holds_the_skips_and_the_same_bytes_it_is_sent`
  checks the leaf daemon's DryRun wiring directly. With nothing sent, the file is
  compared and settles. With a skip, the file stays a conflict. Carried pairs are held.
  An empty carry compares nothing.
- `cli::sync::tests::files::the_same_bytes_and_the_skips_are_carried_with_the_answers`
  (`src/cli/sync_files_tests.rs`) checks the exact requests. The re-plan's DryRun and
  the Sync both carry `skip-files:["work/skipped.txt"] same:["work/same.txt"]`.
- The CLI test fake (`src/cli/sync_tests.rs`) now maps `skip_files`/`same` into the
  context as the leaf daemon does, and records them (`sames` helper, in
  `sync_term_tests.rs`).

**Mutants (all killed; each reverted, then `git diff` compared to the snapshot):**

| Mutant | Result |
|---|---|
| `Mcli_dry_both`: the re-plan sends neither skips nor same (the pre-fix behavior, on the fixed tree) | e2e test **fails** at the "the plan changed" assert |
| `Mcli_dry_skip`: re-plan without skips | CLI test fails |
| `Mcli_dry_same`: re-plan with `same: None` | CLI test fails |
| `Mleaf_skip`: leaf DryRun drops `skip_files` | daemon DryRun test fails |
| `Mleaf_same`: leaf DryRun drops `same` | daemon DryRun test fails |
| `Mleaf_ctx_same`: `planning` sets `same: None` | daemon DryRun test fails |

The e2e test survives the single-field mutants (Mcli_dry_skip, Mcli_dry_same). That is
expected: in that scenario either the skip or the carry alone prevents the comparison.
The dedicated tests above cover each field.

### R3-02 (minor): fixed (the report's second option, the better repair)
The confirmed sync carries the pairs its plan found the same, and its own plan holds
them unread. A read failing in the sync's plan can no longer block a file the person
was never asked about. It also halves the queue time noted in R3 item 2: interactive
syncs now read once instead of twice.
- `src/plan/apply.rs:61-78`: `SyncOpts.same: Option<Vec<SameRef>>` (`#[serde(default)]`).
  `Some` means hold and read nothing. `None` (`--yes`) means compare. Also new:
  `SameRef { rel, home: Entry, leaf: Entry }`.
- `src/plan/apply.rs:200`: `sync_with` puts `opts.same` into the context.
- `src/plan/ctx.rs:26-29`: `LeafCtx.same`.
- `src/plan/types_files.rs:27-31,41-56`: `FilePlan.same`, the pairs as compared
  (`skip_serializing_if` empty), and `Plan::same_bytes()`.
- `src/plan/diff_same.rs:71-79`: `confirmed(ops, rel)` returns the carried pairs of that
  unit, or `None`.
- `src/plan/diff_files.rs:177-178`: a plan decides with
  `carried = diff_same::confirmed(..)`. Line 196 fills `FilePlan.same`.
- `src/cli/sync.rs:200-237`: `send` takes `confirmed: Option<&Plan>`, and derives both
  `expect` (digest) and `same` from it.

**Tests** (`src/plan/apply_files_same_carried_tests.rs`, new, under `same::carried`):
- `the_confirmed_sync_holds_the_same_bytes_without_reading`. The link refuses and counts
  every data connection.
  - Pairs carried under another unit's name are not held: Blocked on `same.txt`, 0 reads.
  - With nothing carried, the sync compares, cannot, and is Blocked: that is P2's
    behavior, which `--yes` keeps.
  - With the plan's pairs carried: `Done`, 0 data connections, trees unchanged, and the
    next plan is `unchanged`.
- `a_carried_pair_either_side_changed_since_is_not_held`: for each side, a touch
  (same bytes, new mtime) after the dry run gives Blocked, 0 reads, nothing written.
- Mutants:
  - `M302a`: `diff_files` ignores the carry. Both tests fail.
  - `Mrel`: `confirmed` ignores the unit. The first fails.
  - `Msync_with`: `sync_with` drops `opts.same`. Both fail, on the 0-reads assert.
  - `Mcli_sync_same`: the CLI sends `same: None` with the sync. The CLI test fails.
- `fallback::against_an_older_home_an_answer_or_a_skip_is_the_plan_applied` now models
  what the CLI sends: the re-plan carries the skip and the first plan's (empty) pairs,
  and the sync carries `same`. It still passes.

**Behavior trade-off (stated for the coordinator).** Suppose a pair is touched between
the confirmed plan and the sync (same bytes, new mtime). It is now not held, so it
blocks that run; the next sync compares it afresh. Before, the sync re-read it and
settled it. This is narrow, safe (nothing is written), and consistent with "the plan
the person confirmed". The gate still reports such a run as `Blocked`, not `Changed`,
because `apply_gate` checks open file conflicts before the digest. That ordering
predates this change and I left it alone.

### R3-03 (minor test gap): fixed
- Change: `src/plan/diff_same.rs:62-69`. The carried branch is now a pure
  `held(cands, was)`. `same()` calls it, with no behavior change.
- Test: `plan::diff_same::tests::a_carried_pair_is_held_only_while_both_entries_are_as_compared`
  (`src/plan/diff_same_tests.rs`). It covers:
  - an exact pair is held;
  - a leaf entry differing only by mtime (a same-size rewrite) is not held;
  - a home entry differing is not held;
  - a crossed pair (a's home entry with b's leaf entry) is not held;
  - of two candidates, only the exact one is held;
  - an empty carry holds nothing.
- Mutant MB (`was.iter().any(|w| w.0 == c.0)`): the test **fails**.
- I did not add the optional two-unit end-to-end test. The pure-function test pins the
  guard, and the carried-pair tests above exercise `held` through a real sync.

### R3-04 (nit): fixed
- `src/daemon/leaf.rs`: 305 → 197 lines. `subscribe`, `replace_address` and
  `replaced_addresses` moved verbatim to the new `src/daemon/leaf_subscribe.rs`
  (132 lines). The two helpers became `pub(super)` for `leaf_tests.rs`, which imports
  them, plus `Addresses`/`HomeEntry`.
- `src/plan/tests.rs`: 328 → 248 lines.
  `both_populated_without_baseline_conflicts_and_is_not_diffed` and
  `baseline_rows_pull_push_nothing_and_conflict` moved verbatim to the new
  `src/plan/tests_rows.rs` (88 lines, `mod rows`). `diverged` stays in `tests.rs`,
  because `tests_more.rs` uses it.
- No behavior change, and the test count is unchanged by the moves.

## PLAN.md (rev 25 text, only where behavior changed)
- "The same bytes", ~lines 682-686: "every plan compares again" is replaced. Now one plan
  per sync compares (the first dry run, or `--yes`'s one plan), and later plans carry
  its results.
- ~lines 702-716: the carry paragraph now says:
  - the CLI sends the pairs with the answers' dry run and with the sync;
  - each plan holds a pair only while both entries are exact, and compares nothing else;
  - a stale pair writes nothing, and the next sync compares afresh;
  - skips go with the answers' dry run (R3-01).

  The 0.4.14 and `--yes` sentences are kept.
- Versions paragraph, ~line 892: "local wire 8 (plans, answers, skips, the same bytes
  carried)". I rewrapped the paragraph tail.

## Gates (final tree; CARGO_TARGET_DIR=/Users/bsneed/work/.scratch-loose-per-file-20261203/target)

| Command | Result |
|---|---|
| `cargo fmt --check` | exit 0 (I ran `cargo fmt` once before this) |
| `cargo build` | exit 0 |
| `cargo clippy --all-targets -- -D warnings` | exit 0, no warnings |
| `cargo test --all-targets` | lib **951 passed**, 0 failed, 1 ignored; main 0; `real_binary` **2 passed** |

951 is 945 plus 6 new tests:
- `a_skipped_file_is_not_compared_when_the_answers_are_planned_again`
- `a_dry_run_holds_the_skips_and_the_same_bytes_it_is_sent`
- `the_same_bytes_and_the_skips_are_carried_with_the_answers`
- `the_confirmed_sync_holds_the_same_bytes_without_reading`
- `a_carried_pair_either_side_changed_since_is_not_held`
- `a_carried_pair_is_held_only_while_both_entries_are_as_compared`

Other checks:
- `Cargo.toml` and `Cargo.lock` are unchanged.
- No Tokio and no new dependencies.
- `WIRE_VERSION`, `DATA_VERSION` and `LOCAL_WIRE_VERSION` are unchanged.

## Line counts of touched or new source files (all ≤ 300)
```
299 src/plan/tests_more.rs           (was 296; +3 `same: None`)
288 src/cli/sync_tests.rs
283 src/daemon/daemon_tests.rs
282 src/cli/sync.rs
280 src/daemon/daemon_apply_tests.rs
262 src/plan/apply.rs
248 src/plan/tests.rs                (was 328)
248 src/plan/diff_files.rs
236 src/cli/sync_files_tests.rs
218 src/plan/apply_files_late_tests.rs
215 src/plan/apply_files_same_fallback_tests.rs
206 src/plan/apply_files_same_tests.rs
201 src/plan/apply_tests.rs
201 src/daemon/wire_local.rs
197 src/daemon/leaf.rs               (was 305)
153 src/daemon/daemon_same_bytes_tests.rs   (new)
132 src/daemon/leaf_subscribe.rs            (new)
119 src/plan/apply_files_same_carried_tests.rs (new)
112 src/plan/tests_unserved_edge.rs
101 src/daemon/leaf_tests.rs
 98 src/plan/diff_same_tests.rs
 97 src/plan/tests_lease_kill.rs
 94 src/daemon/daemon_progress_tests.rs
 91 src/plan/types_files_tests.rs
 88 src/plan/tests_rows.rs                  (new)
 88 src/plan/diff_same.rs
 86 src/daemon/leaf_status.rs
 78 src/cli/sync_term_tests.rs
 68 src/plan/types_files.rs
 39 src/plan/ctx.rs
```
Other files:
- `src/daemon/mod.rs` (305 lines) was already over the limit and is untouched.
- `docs/PLAN.md` is documentation.

## Not done, and uncertain
- **R3-03's optional two-unit end-to-end test:** not added (see above).
- **Untested environments:** I did not run a real 0.4.14 binary against this build, or
  any other OS. Everything ran on macOS, in-process and over loopback mTLS.
- **`--json` output:** `--dry-run --json` output now includes a `same` array per
  per-file unit when it is non-empty. The change is additive and local only:
  `FilePlan` is never sent to home.
- **The CLI trusts its own daemon's pairs.** The local socket is the same user's. Each
  pair is held only while both entries match the current manifests exactly, so a
  carried pair can never hold for an entry that changed.
