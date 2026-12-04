# Exit-gate review 2, part A: per-file sync for loose units (0.4.15)

Run: loose-per-file-20261203, EXIT2-A. Review date 2026-12-04.

## Summary

This is a fresh, full exit-gate review of part A: the decision side, the
person-facing side, and the same-bytes comparison with its home admission.
The change decides a loose unit that both sides changed file by file
against a sidecar of both sides' baseline manifests. Only true file
conflicts are asked about, one at a time, at a terminal. A would-be
conflict between two regular files of equal size and mode is first
compared by content over the existing pull protocol.

I traced the per-path table, the tree rules, the sidecar, the D4
fallback, the dry run, the CLI question/skip/confirm flow, the local wire,
the comparison and its admission against brief D1–D6 and the owner rulings
of 2026-12-03 and 2026-12-04. Every rule I checked matches the contract.
All four gates are green. 42 targeted mutants were run: 37 were killed, and
the 4 survivors are equivalent or have no realistic trigger (details
below).

**New correctness or safety issues: no.**

## Scope and Evidence

- **Reviewed:** the whole change `6ef41d0881397a4b6235f8f0996e97654ffc3265` .. `76de8244db517d253149f1f3595f75e53392dcbf` on
  `bsneed/loose-per-file`. Base is `6ef41d0`, head is `76de824`, range
  `6ef41d0..76de824`, 142 files, +13963/−1328.
- **Checkout:** frozen commit `76de824`, in a detached worktree
  (`.scratch-loose-per-file-20261203/ex2a-wt`). No staged, unstaged or
  untracked input from the main checkout was reviewed. The untracked
  `docs/loops/.../journal.md` and `state.md` in the main checkout are not
  part of the reviewed source.
- **Contract:** `docs/loops/loose-per-file-20261203/brief.md` (D1–D6,
  Acceptance) and the owner rulings:
  - 2026-12-03 compare-content: same bytes are settled; record each side's
    own entry; no wire change; an unreadable read falls back to the
    question, and that fallback is tested.
  - 2026-12-04: after answers, show every unit whose planned transfer or
    deletions changed in the re-plan, before "Apply this plan?".
- **Design:** `docs/PLAN.md` rev 25, "Loose units per file" and "The same
  bytes". The repo has no `AGENTS.md` and no `REVIEW.md`.
- **Independence:** I formed my findings from the brief, PLAN.md and the
  diff first. Only afterwards did I read `docs/reviews/loose-per-file-exit-a.md`,
  to check prior part-A findings for regressions (see the end of this
  report).

### Commands and results (worktree at 76de824, `CARGO_TARGET_DIR=.../target-ex2a`)

| Command | Result |
|---|---|
| `cargo fmt --check` | exit 0 |
| `cargo build` | exit 0 |
| `cargo clippy --all-targets -- -D warnings` | exit 0, no warnings |
| `cargo test --all-targets` | lib: 959 passed, 0 failed, 1 ignored (the 4 GiB bench, `#[ignore]` by design); integration: 2 passed; the rest 0 tests |
| `grep tokio Cargo.toml Cargo.lock` | none |
| Changed files over 300 lines | none. The files over 300 (`daemon/mod.rs` 305, `daemon/home.rs` 303 and others) are not touched by the range. |

### Mutation probes (isolated worktree, each reverted; tree confirmed clean afterwards)

Most mutants (M01–M37) ran against a 373-test filtered set (per_file,
files, same, sync, conflicts, data, digest, decide, baseline, resolve,
rollback, marker). The survivors of that set, plus M38–M42, were then
rerun against the full lib suite of 960 tests.

| ID | Mutation | Result |
|---|---|---|
| M01 | per_file: drop "both changed, alike → nothing" | killed (7) |
| M02 | per_file: home-deleted/leaf-modified → conflict instead of kept | killed |
| M03 | `comparable` ignores mode | killed (4) |
| M04 | replaces-dir rule off for the push row | killed |
| M05 | changed-under counts home deletions | killed |
| M06 | kinds-differ conflict no longer takes its subtree | killed |
| M07 | skipped files still compared | killed |
| M08 | no 1 GiB budget | killed |
| M09 | carried pair held on home's entry only | killed |
| M10 | carried plan compares again instead of holding | killed (5) |
| M11 | leaf file not checked against its manifest entry when opened | killed (full suite) |
| M12 | `finish` does not require EOF on the leaf fd | **survived**: equivalent, see below |
| M13 | `finish` does not recheck the path | killed (full suite) |
| M14 | home's sent entry not checked against its manifest | killed |
| M15 | bytes not compared | killed (4) |
| M16 | home admits a push under a dry-run lease | killed |
| M17 | home refuses a pull under a dry-run lease | killed (97) |
| M18 | re-plan shows only taken units (EXA-04 regression) | killed |
| M19 | dry run of the answers does not carry the same pairs | killed |
| M20 | sync does not carry the confirmed plan's same pairs | killed |
| M21 | the daemon gate lets open file conflicts through | killed (9) |
| M22 | CLI never treats an open file conflict as blocking without a terminal | killed |
| M23 | per-file decision even when a side is empty | killed |
| M24 | per-file marker no longer forces loading the sidecar (R0-03) | killed |
| M25 | digest ignores pull-half deletions | killed |
| M26 | per-file deletions cut at the preview | killed |
| M27 | guardrail 6 does not exempt files taken from home | killed |
| M28 | `is_blocking` ignores open file conflicts | killed (3) |
| M30 | sidecar accepted for another baseline of the same unit | killed |
| M31 | whole baseline write keeps old sidecars | killed |
| M32 | same-bytes result never applied | killed (14) |
| M33 | per-file marker never makes a whole conflict resolvable | killed (5) |
| M34 | rolled-back push no longer holds a per-file unit | killed (3) |
| M35 | a unit whose baseline would only record settled paths is not applied | killed (6) |
| M36 | gate accepts a file answer whose take differs from the plan's | **survived** (filtered set): no realistic trigger, see below |
| M37 | always re-plan, even with no answers | killed (7) |
| M38 | changed-under on home counts unchanged children (EXA-01) | killed (full) |
| M39 | leaf mirror of M38 (EXA-01) | killed (full) |
| M40 | question shows the leaf's side on home's line | killed (full) |
| M41 | `feed` drops its over-length guard | **survived**: equivalent, see below |
| M42 | budget `continue` → `break` | killed (full) |

**Survivors:**

- **M12 and M41 are equivalent.**
  - M12: a leaf file that grew after it was opened also fails
    `source::unchanged(&fd, entry)`, which compares size.
  - M41: home never sends more than the entry's size. Its `send::file`
    stops at `read > e.size` and discards. `finish` also requires
    `read == size` and `unchanged`.
  - Both are defence in depth. Neither changes a verdict on any input I
    could construct.
- **M36 has no realistic trigger.** `decide_files` sets each conflict's
  `take` from the first matching resolution. So a plan's take differs from
  `r.take` only when one sync carries two contradictory answers for the
  same file. The CLI never builds that: `ask_all` asks each file once. It
  is not a finding. The check stays a correct guard against a malformed
  local request.

## Checklist Results

### 1. Panic & Crash Paths

No issues found. I checked:

- `transfer_compare.rs`: batch slicing uses `bytes.get(at..at + n)`, not
  indexing. That is safer than the pull receiver's `&bytes[at..at+n]`.
- `feed` bounds its reads. Home's `size` reaches `usize` only through
  `get`.
- `per_file.rs`: the `debug_assert!` at :174 cannot fire. Kept rows have a
  side absent, and replaced dirs have both present.
- Sidecar `find` uses binary search on sorted vectors. `load` sorts and
  dedups.
- `sync_conflicts_files.rs` clamps negative mtimes before `u64::try_from`.
- No new `unwrap` or `expect` in non-test paths in scope.

### 2. Concurrency & Thread Safety

No issues found. The comparison runs on the planning thread over one data
connection. The lease heartbeat thread (`plan/lease.rs`) keeps a long
comparison alive. When the lease is lost, `still()` on home stops serving,
and the comparison yields what it proved so far. Partial results are
sound, because each inserted path was fully verified.

Home re-checks the head of the queue on every `Get`
(`serve_pull.rs:25`). It does that through `head_of(.., writes=false)`
(`home_data.rs:124`).

### 3. Resource Management

No issues found.

- The comparison streams a chunk at a time, and `buf` is chunk-sized.
- Sidecars:
  - written atomically;
  - other baselines' sidecars pruned after the baseline is written;
  - `remove` and `put_with_files(None)` drop them all (M31 killed).
- The connection is closed with `Done` on success, and dropped on error.

### 4. Error Handling & System Boundaries

No issues found.

- `same_bytes` never fails the sync. A refused connection, a broken
  connection or a stale entry each leaves the pair a question (owner
  ruling; tests in `apply_files_same_fallback_tests.rs` and
  `transfer_compare_tests.rs:221`).
- A sidecar that is missing, unreadable, of another version or of another
  baseline is `Loaded::Unusable`. The reason is appended to the whole
  conflict's `why` (`decide_all.rs:54`).
- A Report that a 0.4.14 home cannot parse is logged and does not fail
  the sync (`report.rs:28-35`).

### 5. Input Validation & Security

No issues found. Capability change: home now serves a **pull** (reads
only) under a dry-run queue entry (`home_apply.rs:32-41`). I verified:

- The pull is still admitted only for the host at the head of the queue,
  for a unit that host is served (`spec_of`), under home's excludes, and
  never through a link. A push still needs a `Sync` entry (M16 killed).
- No new data is exposed. It is the same content the same host could
  already pull under a sync entry.
- Of the other entry kinds, `Rollback` is enqueued under home's own name
  (`home_rollback.rs:88`), and `Hold` has no production producer. So
  `!writes` admits no other leaf reads in practice.
- Carried same-bytes pairs come over the local socket from the person's
  own CLI. That is the same trust domain, so it is not a boundary.
- No new dependencies.

### 6. Semantic Correctness

No issues found. Each requirement and where it holds:

- **D2 rows** (`decide/per_file.rs:132-210`):
  - One-sided change → that side's copy goes over.
  - Both gone, or the same now → nothing.
  - Modified against deleted → kept, sent to the side that deleted it,
    and listed in `kept`.
  - Added on both, or modified differently → conflict.
  - "Changed" compares the whole entry against that side's own baseline
    entry. "The same" is `native::diff::same`, which uses no mtime for
    directories, so a child edit never makes a directory a conflict.
  - Tree rules:
    - A kind change takes its subtree when the other side added or
      modified (not deleted) something under it (M04, M05, M38, M39
      killed).
    - `select::desired` keeps directories above every path that stays,
      so "leaf deletes `d/`, home adds `d/new`" keeps both.
  - Tests in `per_file_tests.rs`, `per_file_tree_tests.rs`,
    `decide_per_file_tests.rs` and `apply_files_rows_tests.rs`.
- **The same bytes** (`plan/diff_same.rs`, `native/transfer_compare.rs`):
  - Only unanswered, unskipped conflicts between files of equal size and
    mode are compared, in path order, within 1 GiB per unit.
  - A path settles only if all of these hold:
    - home sent exactly its manifest's entry;
    - the leaf's file matched its entry when opened, and both the fd and
      the path still match after the read;
    - every byte agrees.
  - Only one plan per sync compares. Carried pairs settle only while
    *both* entries are exactly as compared (`held`, M09 killed). A
    changed entry turns the pair back into a conflict, which changes the
    decision and therefore the digest, so nothing is written.
  - A carried pair cannot settle different bytes unless an edit keeps
    size, mode and the nanosecond mtime. That is the system-wide metadata
    contract, not something new here.
- **D3 / skip / exit 2 / `--yes`:**
  - The question shows both sides' size and ISO mtime, and the options
    `1) use <home>'s copy`, `2) use <leaf>'s copy`, `s) skip`
    (`sync_conflicts.rs:163`, `sync_conflicts_files.rs`).
  - A skip leaves the rest of the unit going (`apply_gate.rs:45-66`).
  - The run ends with `<unit>/<path>` in red and exit 2
    (`sync.rs:149-155`).
  - Without a terminal the CLI prints "blocked" and exits 2. With `--yes`
    the daemon gate blocks: "work: 1 file conflict: both.txt", exit 2
    (`sync_files_tests.rs:181`).
- **D5 deletions before "Apply this plan?":**
  - Per-file halves list every deletion even without `--verbose`
    (`render_files.rs:73`, M26 killed).
  - After answers, `sync_again::shown` shows the units taken and every
    other unit whose decision, refusals, whole changes, half changes or
    deletion note differ (2026-12-04 ruling; M18 killed).
  - The digest counts each half's deletions (M25 killed).
- **D4:**
  - A unit without a usable sidecar is decided whole, with the reason
    appended.
  - Every whole baseline write now records the sidecar
    (`apply_files_migrate_tests.rs:41`).
  - A per-file marker that has lost its sidecar is a resolvable whole
    conflict (M33 killed).
- **Version:**
  - `WIRE_VERSION` 5 and `DATA_VERSION` 1 are unchanged. `wire.rs`,
    `Baseline`, `UnitState` and `Agree` are untouched.
  - The local wire moves 7 → 8, which only affects the CLI and its own
    daemon.
  - `only_requests_a_0_4_14_home_knows_are_made` pins the request set.
    The per-file marker is record version 2, which 0.4.14 refuses
    (fail-closed).
  - So 0.4.15, a compatible feature, is the correct number.
  - The leaf's reported markers reach home inside `Contact` records,
    whose own version is the one checked. The embedded marker's version
    is display only, on either home.

**Context, not a finding:** a unit whose last baseline predates 0.4.15
gets a sidecar only when a sync next writes its baseline. Manifests are
deliberately not backfilled. So the first post-upgrade sync of a unit
that both sides already changed (the 2026-12-03 situation itself) is
still a whole conflict once, as D4 specifies.

### 7. Architecture & Design

No issues found.

- The decision is a pure function over (sidecar, home manifest, leaf
  manifest, answers, same). That is easy to test, and it is.
- Halves reuse `native::diff` through `select::desired`. This puts no new
  transfer logic on the decision side.
- The comparison reuses the pull protocol unchanged.
- The `Scope::xfer` extraction removes the duplicated exclude/ignore
  construction between whole and per-file dry runs.
- `leaf.rs` subscribe was moved to `leaf_subscribe.rs`. I diffed it: it is
  verbatim apart from `pub(super)`.
- Small efficiency note, not a finding: `diff_files::run` reads the
  sidecar again after `decide_all` read it. That is two JSON parses per
  per-file unit per plan. It is bounded and correct.

### 8. Test Quality

No issues found.

- Acceptance coverage is present and meaningful:
  - AC1: `apply_files_scenario_tests.rs` checks no question, 5 push
    deletes, 1 pull, the repo left to its own unit, the backups, and the
    next plan unchanged.
  - Every D2 row; D4; skip and exit 2; `--yes` blocking.
  - Same-bytes fallback: refused connection, broken connection, stale
    entry, older home.
  - Carried pairs and EXA-04.
- 37 of 42 mutants were killed. Of the 5 survivors, M12 and M41 are
  equivalent, and M36 has no realistic trigger. M11 and M13 survived only
  the first, filtered run; their tests sit under `native::transfer::compare`,
  outside that filter, and the full suite kills both.
- Assertion changes in the diff are moves. The deletion tests moved from
  `sync_tests.rs` to `sync_delete_tests.rs` under the same names, and
  `unresolved` now takes `Answers`. None were weakened.

### 9. Code Organization

No issues found. No changed file is over 300 lines. No dead code or stale
TODOs in scope. The prior nits (EXA-02's stale `COMPARE_BYTES` doc and
EXA-03's no-op `retain`) are gone.

## Severity Summary

- Critical: none
- Major: none
- Minor: none
- Nit: none

New correctness or safety issues: **no**.

## Prior Finding Resolutions (regression check against `loose-per-file-exit-a.md`)

- **EXA-01: fixed.** `a_kind_change_over_an_unchanged_child_goes_over`
  and `homes_kind_change_over_an_unchanged_child_goes_over` now kill the
  former survivors (M38 and M39 here).
- **EXA-02: fixed.** The `COMPARE_BYTES` doc now states the
  compare-once design (`transfer_compare.rs:29-33`).
- **EXA-03: fixed.** The `retain` was replaced by a `debug_assert!`
  documenting the invariant (`per_file.rs:171-174`).
- **EXA-04: fixed.** `sync_again.rs` shows every changed unit, per the
  2026-12-04 ruling. M18 is killed by
  `a_unit_the_plan_of_the_answers_changes_is_shown_before_apply_this_plan`.

None remain unresolved.

## What's Done Well

- The per-path table is a small pure function whose comments, PLAN.md
  table and tests line up row for row.
- The same-bytes check is fail-closed at every step. It proves equality
  from both manifests, the fd and the path, and otherwise falls back to
  the question.
- Comparing once per sync and carrying the result, held on exact entries,
  closes the "read fails later and changes the confirmed plan" hole
  cleanly.
- The mixed-version story is pinned by a test that enumerates the exact
  request names a 0.4.14 home knows.
- The per-file marker's record version 2 makes a downgrade refuse rather
  than resume whole. That is a deliberate fail-closed choice.
