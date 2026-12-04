# R1-A code review: loose units per file (rev 25), decision and person-facing side

Review date 2026-12-03. Loop run `loose-per-file-20261203`, round R1, part A
of two parallel reviewers (part B covers apply, resume, markers, backups and
the home side).

## Summary

Rev 25 decides a loose unit that both sides changed per path, against a
sidecar of both sides' baseline manifests. It moves the unit in a push half
and a pull half. It asks a person about true file conflicts one file at a
time, and it blocks with `--yes` or without a terminal. The decision table
is correct. I traced every D2 row, including directories, kind changes,
links, modes, both-gone, both-the-same-now and modified-versus-deleted, and
no row deletes or overwrites a path on a side that changed it. All twelve R0
findings are resolved in the code. All gates pass, and 21 of 26 targeted
mutants are killed.

The most important finding is performance. `native::select::desired` is
quadratic in the unit's entry count (R1A-01). It costs about 6 s per call
at 75k files in a release build, and a sync makes about six calls under
home's queue lease. That is the motivating `work` unit. Four surviving
mutants show untested guards. One of them is the home-side half of the
kind-change rule: removing it silently deletes a file only the leaf has,
with no backup, and the whole suite still passes (R1A-03). D2's "ending
identical" is implemented as "same metadata". Identical bytes added on both
sides at different times are asked about as a conflict (R1A-02). That is a
contract reading the owner should confirm.

## Scope and Evidence

- **Reviewed:** branch `bsneed/loose-per-file`, the range
  `6ef41d0881397a4b6235f8f0996e97654ffc3265..fa63bd9ece9eeaf2c98bc52da6e24f4f930d9c34`:
  - `8111593ef8c3a84fff71b4e53cbe1f10780e9120`: the PLAN rev 25 design;
  - `29229ad61b4bbb2eb45aaf88b3eeb6216751d835`: the R0 design review;
  - `fa63bd9ece9eeaf2c98bc52da6e24f4f930d9c34`: the implementation, 0.4.15.

  Every line reference below is to `fa63bd9`.
- **Uncommitted inputs:** none reviewed. The untracked
  `docs/loops/loose-per-file-20261203/{journal,state}.md` and the parallel
  reviewer's `docs/reviews/loose-per-file-r1b.md` were not read.
- **Contract:** `docs/loops/loose-per-file-20261203/brief.md` (D1-D6 and
  Acceptance, binding). Design: PLAN.md rev 25 line (:23) and "Loose units
  per file (rev 25)" (:604-800). Prior review:
  `docs/reviews/loose-per-file-r0-design.md`.
- **Focus (part A):**
  - `src/decide/{per_file,decision,resolve,rollback}.rs` and `src/decide.rs`;
  - `src/baseline_files.rs`, `baseline.rs`, `record.rs` and `marker.rs`;
  - `src/plan/{decide_all,diff_files,diff_xfer,types,types_files,types_digest,open,unserved,files_record,apply_gate}.rs`;
  - `src/native/{select,diff}.rs`;
  - `src/cli/{sync,sync_conflicts,sync_conflicts_files,sync_blockers,sync_show,render,render_files,render_sync}.rs`;
  - `src/daemon/wire_local.rs`.

  I read part B's `apply_files*.rs`, `apply_after.rs`, `apply_unit.rs` and
  `native/backup.rs` only as far as the decision side depends on them.
- **Method and its limits:** I read the brief first and wrote down my own
  list of risks before reading PLAN rev 25:
  - directory and kind-change trees;
  - link modes across operating systems;
  - "identical" versus metadata;
  - a skipped conflict's baseline;
  - keying and staleness of the sidecar;
  - the edit-after-send hash race;
  - the CLI's exit 2 and `--yes`;
  - compatibility with what home reads.

  I read `per_file.rs` before PLAN, so I saw the implementer's code comments
  before forming that view. The R0 review was read as required for the
  resolution table.
- **Commands:** run in a detached worktree `fa63bd9` under the scratch root,
  with `CARGO_TARGET_DIR=.../target-r1a`.
  - `cargo fmt --check`: exit 0.
  - `cargo build`: exit 0.
  - `cargo test --all-targets`: exit 0. 904 passed and 1 ignored in the lib,
    2 passed in `tests/real_binary.rs`.
  - `cargo clippy --all-targets -- -D warnings`: exit 0.
  - Every changed `src` file is at most 300 lines, by `wc -l` over the diff's
    files.
  - Tokio is absent from `Cargo.toml` and `Cargo.lock`.
  - `Cargo.toml` is bumped from 0.4.14 to 0.4.15.
- **Mutation probes:** 26 single mutants, each applied to the worktree and
  run against `cargo test --lib`. M01 ran the full lib; the rest used
  `--skip limits_tests` because the 80k-path limits tests made each run take
  minutes. 21 were killed and 5 survived (M10, M21, M23, M25, M26). Table
  below.
- **Probe tests,** added in the scratch worktree only, never committed:
  - kinds, links and modes end to end (passes);
  - identical bytes with different mtimes (shows R1A-02);
  - the M26 scenario end to end (passes on fa63bd9, and under the mutant
    the leaf's only copy is lost);
  - one discriminating probe for each surviving mutant except M23, which is
    equivalent. Each passes on fa63bd9 and fails under its mutant.
- **Benchmark:** a standalone copy of `select.rs:30-38`, built release:

  | Files | Time |
  |---|---|
  | 10k | 0.117 s |
  | 40k | 1.69 s |
  | 75k | 5.97 s |
- **Suite inconsistency:** during the M03 run,
  `daemon::remote::bind_real_tests::one_ready_and_one_absent_fail_once_naming_only_the_absent_one`
  failed with `AddrInUse` on re-binding its ephemeral port. Part B's tests
  were running on the same machine at that moment. It passed 3 of 3 times
  when rerun alone on clean code. The test drops a port and then re-binds
  it, which another process can take in between. It is not touched by this
  diff, so I treat it as pre-existing fragility, not a regression.
- **Not verified:**
  - Cross-OS behavior. Linux link modes were only constructed in unit
    tests; every run was on macOS.
  - A real 0.4.14 binary against 0.4.15. Compatibility was checked by
    reading the diff: `Baseline`, `UnitState` and `HomeRequest` (except
    `Report`'s `Decision`) are unchanged.
  - The daemon over the real wire.

### Mutation table

| ID | Mutation | Result |
|---|---|---|
| M01 | `files_record.rs:112` `exact = true` (R0-01) | killed by 6 tests, incl. `an_edit_after_a_file_was_sent_is_never_pulled_over` |
| M02 | modified-here vs deleted-on-home → conflict | killed |
| M03 | leaf kind change never checks home's changes under it | killed |
| M04 | R0-09: home side counts paths gone on both | killed |
| M05 | R0-03: no sidecar load on an open per-file marker | killed |
| M06 | R0-10: sidecar "common" by `same()` | killed |
| M07 | gate never blocks open file conflicts (`--yes`) | killed |
| M08 | skip does not turn exit 0 into 2 | killed |
| M09 | gate accepts a file answer naming no conflict | killed |
| M10 | gate accepts a skip naming no open conflict | **survived** (R1A-05) |
| M11 | per-file with an empty side | killed |
| M12 | digest drops the pull half's deletions | killed |
| M13 | "the same now" only when both gone | killed |
| M14 | resume per file without manifests | killed |
| M15 | kinds differing on both do not hold the subtree | killed |
| M16 | rolled-back push no longer holds a per-file unit | killed |
| M17 | whole fallback (D4) does not say why | killed |
| M18 | CLI never blocks on file conflicts unasked | killed |
| M19 | R0-02: receiver-kept directory not counted as landed | killed |
| M20 | R0-04: home marker always taken | killed |
| M21 | `settles` ignores "baseline would record something" | **survived** (R1A-04) |
| M22 | sidecar authenticity ignores `at` | killed |
| M23 | `select.rs` children-first re-insert loop disabled | **survived**, equivalent (R1A-09) |
| M24 | deleted-on-leaf vs modified-on-home → delete on home | killed |
| M25 | `record()` records home's entry on both sides when alike | **survived** (R1A-06) |
| M26 | home kind change never checks the leaf's changes under it | **survived** (R1A-03) |

## Checklist Results

### 1. Panic & Crash Paths
No issues found.
- **Scope:** `per_file.rs`, `baseline_files.rs`, `files_record.rs`,
  `select.rs`, `sync_conflicts_files.rs` and `render_files.rs`.
- **Lookups:** every lookup is a binary search returning `Option`.
- **Serialization:** `file()` serializes with `unwrap_or_default()`. That
  cannot fail for these types, and a failure would only give a name that
  fails authentication, so it is safe.
- **Time display:** `side()` clamps a negative mtime and converts with
  `try_from(...).unwrap_or(0)`.
- **Sidecar decoding:** a corrupt, missing, wrong-version or
  other-baseline sidecar is `Unusable`, never a panic. This is tested and
  mutation-checked (M22).

### 2. Concurrency & Thread Safety
R1A-01: quadratic work under home's queue lease. Otherwise no issues found.
The per-file dry run and apply run under the existing lease. The sidecar is
written new-name-first, then the baseline, then the prune. I re-checked
that a crash leaves either the old pair or the new pair, and that two
writes in one second with the same states produce an identical record.

### 3. Resource Management
No issues found.
- The sidecar stores common entries once.
- It is read only for both-changed units or an open per-file marker.
- It is pruned after each write and dropped with its baseline
  (`baseline::remove`, `put_with_files(None)`).
- No unbounded growth.

### 4. Error Handling & System Boundaries
No issues found.
- **Sidecar failures:** they degrade to the D4 whole decision with the
  reason appended to the conflict ("decided whole: …"). Tested; M17 is
  killed.
- **Stale answers:** answers and skips are re-validated by the daemon
  (`apply_gate.rs:110-160`). R1A-05 covers the untested half of that.

### 5. Input Validation & Security
No issues found.
- **File answers:** `Resolution.path` and `FileRef.path` arrive over local
  wire 8 from the same user's CLI. They are only compared against the
  conflict paths the daemon's own plan produced (`decide_files` looks
  answers up by exact path). They never form a filesystem path.
- **Capabilities and dependencies:** no new capability or dependency.
- **Wire:** `LOCAL_WIRE_VERSION` is 8.

### 6. Semantic Correctness
R1A-02, R1A-07, R1A-10.

**D2 row by row.**
- *Changed:* `per_file.rs:108` compares each side with its own baseline
  entry, whole.
- *The same now:* `:113` uses the transfer's `same`.
- *Modified versus deleted:* `:114-122` goes to the side that deleted it
  and is shown as `kept`.
- *Differently:* `:123`.
- *Directories:* a directory is decided as an entry. The two tree rules are
  at `:126-160`. `select::desired` keeps a directory for a kept child and
  makes a missing parent.

The probe ran these end to end, then the next plan was "unchanged":
- the leaf turns a directory into a file;
- home turns a file into a directory;
- a link is retargeted on home;
- a mode-only change on the leaf;
- both delete a file;
- both add the same bytes with the same mtime.

**Deletion safety.** Pull deletes only where the leaf's entry equals its
own baseline. Push deletes only where home's does. The kind-change rule
turns a replacement of a directory the other side changed under into a
conflict, in both directions. That holds at fa63bd9; M26 shows the leaf-side
half is untested.

**Other checks.**
- **`--yes` and no terminal:** both block (`apply_gate.rs:43-66`,
  `sync_blockers.rs:27-34`).
- **Skip:** the rest syncs and the run exits 2 with a red
  `<unit>/<path>` list (`sync.rs:145-151`, `sync_conflicts.rs:177-195`).
- **The question:** one flat question per file showing size and mtime
  (`sync_conflicts_files.rs`).
- **Digest:** counts each side's deletions (`types_digest.rs:40-51`).
- **Shown before "Apply this plan?":** every deletion of both halves
  (`render_files.rs:73-94`).

### 7. Architecture & Design
R1A-08, plus R1A-01 as a design-level performance problem.
- The per-file logic is confined to one table row, and the halves reuse
  `native::diff` unchanged. Ownership is right.
- The decision stays on the leaf. Home serves `Manifest` and `Rehash`
  unchanged; `Rehash` needs only the lease, so a pull-only per-file sync
  works against a 0.4.14 home.

### 8. Test Quality
R1A-03, R1A-04, R1A-05, R1A-06.

The Acceptance bullets are asserted, not just exercised:
- **AC1:** `apply_files_scenario_tests.rs` asserts the exact push lines (5
  deletes) and pull line (1), no refusals, `!p.blocked()`, and the
  repository untouched. The CLI test asserts exactly one `[y/N]` and no
  `Which?`.
- **D2 rows:** `per_file_tests.rs` and `per_file_tree_tests.rs`, and at
  apply level `apply_files_rows_tests.rs`.
- **D4:** `apply_files_migrate_tests.rs`.
- **Resume:** `apply_files_resume_tests.rs`.
- **Skip and exit 2, `--yes`:** `sync_files_tests.rs`.
- **Guardrails:** `apply_files_guard_tests.rs`.

The mutation table shows where the assertions are weaker than the code.

### 9. Code Organization
R1A-09. Every file is at most 300 lines. The large modules were split
(render, sync_show, types_digest) without behavior change. The test
assertions I compared before and after the moves are at least as strong.

## Findings

### R1A-01 — major — `select::desired` is O(files × entries); about 6 s per call at 75k files, about six calls per sync, under home's lease
- **Where:** `src/native/select.rs:30-38`. Callers: `plan/diff_files.rs:91-92`
  runs it twice per decide, and the unit is decided at the CLI's dry run
  (twice when answers re-plan), at the daemon's plan for the sync, and at
  apply step 1.
- **Violates:** Core "Safety/performance in latency-sensitive paths". The
  brief's motivating unit is `work` with about 75k files.
- **Cause:** for every non-directory entry `l`, `map.retain(...)` walks the
  whole map. With F files and N entries that is F×N `is_within` calls. It
  runs even when the take set is empty, because `desired` always starts
  from the full target manifest.
- **Evidence (reproduced):** a standalone release build of lines 30-38 on a
  synthetic manifest with 250 files per directory:

  | Files | Time |
  |---|---|
  | 10k | 0.117 s |
  | 40k | 1.69 s |
  | 75k | 5.97 s |

  At about six calls per sync, a both-changed sync of `work` spends about
  36 s of CPU in this loop alone, inside the dry run that holds the queue
  head. Every other leaf waits behind it. The cost grows quadratically: at
  150k files it is about 24 s per call. Debug builds are several times
  slower. No test runs per-file at scale; the 80k-path limits tests cover
  only whole transfers.
- **Fix:** prune in one ordered pass. The map is a `BTreeMap` sorted by
  path, so a path's descendants follow it contiguously:

  ```rust
  let mut cut: Option<String> = None;
  map.retain(|k, e| {
      if let Some(c) = &cut {
          if is_within(k, c) && k != c { return false; }
      }
      cut = (!e.is_dir()).then(|| k.clone());
      true
  });
  ```

  The retained non-directory becomes the new cut and directories clear it.
  Its descendants sort right after it, before any sibling, so the cut stays
  correct. This is O(N). Add a test that decides a unit of about 100k
  entries within a bound, as `transfer_limits_tests.rs` does for whole
  transfers.

### R1A-02 — minor — identical bytes on both sides with different mtimes are asked about as a file conflict; D2 says "ending identical → nothing"
- **Where:** `src/decide/per_file.rs:63-70, 113`. "The same" is
  `native::diff::same`: kind, then a file's size, mtime and mode. PLAN.md
  :641-650 records the choice: "two machines making the same edit … differ
  in mtime, and that is a file conflict".
- **Violates:** brief D2 says "Changed on both sides, ending identical →
  nothing" and that a conflict is "added on both with *different content*,
  or modified differently on both". PLAN is agent-written and cannot narrow
  the brief.
- **Reproduced:** probe `probe_same_bytes_different_mtime`. `new.txt` is
  written with the same bytes on both sides, with mtimes 100 s apart. The
  plan is `PerFile { conflicts: [new.txt] }`, so `--yes` blocks and a
  person is asked.
- **Impact:** no data loss. Answering either side is safe. The friction
  grows with how often both machines produce the same file on their own:
  the same download or unpacked archive, a generator or formatter run on
  both. D6 excludes "apply to all", so there is one question per file.
  R0 called this "as designed"; that is a reading of D2, not an owner
  decision.
- **Fix (owner's call):**
  - Accept metadata as "identical" and record it in the brief as an owner
    decision.
  - Or, for a candidate conflict where both entries are files with equal
    size and mode, compare content before asking. This fits in the dry run
    because candidates are few. The leaf can fetch home's bytes over the
    existing data protocol into a temporary file, so no wire change is
    needed. Equal bytes then settle as "alike", with no question.

### R1A-03 — minor (test gap on a data-loss guard) — the home-side half of the kind-change rule is untested; removing it deletes a leaf-only file and the suite stays green
- **Where:**
  - code: `src/decide/per_file.rs:96` (`false => l.is_some() && l != bl`)
    and `:132`;
  - test that exists only for the mirror case:
    `per_file_tree_tests.rs:15-24` (the leaf's kind change against home's
    addition).
- **Violates:** brief Acceptance: "Every row of D2 has tests … each
  guardrail in D5 still holding per file". Also PLAN :665-672, the tree
  rule "a path that changed kind on one side while anything under it was
  added or modified on the other is one file conflict".
- **Reproduced:** mutant M26 (`false => false`) passes all lib tests. End to
  end (probe `probe_home_kind_change_over_a_leaf_addition`): home turns
  `work/d/` into a file `work/d`, and the leaf adds `work/d/new`.
  - fa63bd9 blocks with `work: 1 file conflict: d`, which is correct.
  - Under M26, `sync` finishes `Done`. The leaf's `d/new` is deleted, it
    is in no leaf backup, and it never reached home. The only copy is lost.
- **Fix:** add the mirror of `a_kind_change_against_a_change_under_it_is_one_conflict_at_the_path`:
  base `[d/, d/x]`, home `[d (file)]`, leaf `[d/, d/x, d/new]`. It must be a
  conflict at `d` with both halves empty. Preferably also add an end-to-end
  version that asserts the leaf file survives.

### R1A-04 — minor (test gap) — a lone skip's red `status` line (R0-06) is untested
- **Where:**
  - `src/plan/diff_files.rs:158, 175`. `settled` makes a unit apply when
    only its baseline would change, which here means recording the
    skipped path;
  - tests `apply_files_rows_tests.rs:187-220` and
    `sync_files_tests.rs:104-145`. Both always have another file moving,
    so `files.moves()` alone makes the unit apply.
- **Violates:** brief D3 and R0-06 ("status shows it in red").
- **Reproduced:** mutant M21 (`settles = moves || resumed`) passes all lib
  tests. Probe `r1a_probe_a_lone_skip_still_shows_unresolved` covers the
  case: only `both.txt` changed on both sides, it is skipped, and nothing
  else moves.
  - On fa63bd9, `status` lists `unresolved: [both.txt]`.
  - Under M21 the unit is skipped at apply, the baseline is left as it
    was, and `status` shows no red line. That is the R0-06 regression.
- **Fix:** add that probe as a test. It is the minimal skip, and the most
  common one.

### R1A-05 — minor (test right for the wrong reason) — "a skip naming no open file conflict is refused" is untested
- **Where:**
  - code: `src/plan/apply_gate.rs:150-160`;
  - test: `apply_files_rows_tests.rs:235-243`, which skips `keep.txt`
    while `both.txt` is still open and unskipped.
- **Problem:** the test's `Blocked` comes from the open `both.txt`
  (`apply_gate.rs:57`), not from the stale skip.
- **Reproduced:** mutant M10 (`if !open` → `if false`) passes all lib
  tests. Probe `r1a_probe_a_stale_skip_is_refused_beside_a_valid_one`
  skips both `both.txt` (valid) and `keep.txt` (stale).
  - fa63bd9 blocks with `work/keep.txt: skipped as a file conflict, but it
    is none now`.
  - Under M10 the sync applies.
- **Impact if the guard regressed:** a person's "leave it as it is" for a
  file whose conflict dissolved since the plan would be silently ignored,
  and the file moved.
- **Fix:** skip the open conflict too, and assert the specific `why`
  string, as the answer half of the same test already does.

### R1A-06 — nit (test gap) — `record()` with links alike across OSes is untested (R0-10, record side)
- **Where:** `src/plan/files_record.rs:104`
  (`_ if alike(h, l) => (h, l)`). R0-10 is tested only on the sidecar's
  encode and decode (`baseline_files_tests.rs:64-77`).
- **Reproduced:** mutant M25 (`(h, h)`) passes all lib tests. Probe
  `r1a_probe_alike_links_keep_each_sides_mode` uses a home link with mode
  0777 and a leaf link with mode 0755, same target. On fa63bd9 each side
  keeps its own mode and `exact` holds. Under M25 the leaf is recorded as
  0777, `exact` is false, and in production a macOS leaf against a Linux
  home would be `unresolved` after every per-file sync with a link in it.
  macOS-only CI cannot produce this naturally, so a unit test is the only
  guard.
- **Fix:** add the probe as a test in `files_record_tests.rs`.

### R1A-07 — minor (pre-existing exposure, new doc claim) — whole-transfer loose baselines do not apply the R0-01 exactness rule that PLAN says every loose baseline follows
- **Where:**
  - code: `src/plan/apply_after.rs:22-41` and `:88-102` (`whole_files`).
    The pull baseline's leaf hash is the rehash taken after the transfer
    is verified. The sidecar's leaf entries are the verification's read of
    the target. Nothing checks that the two agree;
  - PLAN.md:778-779: "Every loose baseline is written this way, a whole
    transfer's and an adoption's too."
- **Scenario (by inspection, not reproduced):**
  1. A whole pull of `work` verifies.
  2. An editor autosaves `notes.md` on the leaf before the rehash.
  3. The baseline's leaf hash includes the edit, and the sidecar does not.
  4. Later only home changes `notes.md`.
  5. The leaf's hash equals its baseline, so the fast path plans a whole
     pull, which overwrites the edit with no backup.

  This window existed before rev 25 (the rehash after a pull is old), so
  it is not a regression. Rev 25's claim that the rule covers every loose
  baseline is new and wrong.
- **Fix:** either apply the same rule in `whole_files`: read the target's
  manifest again after the rehash, and record `unresolved` if it is not
  what the sidecar records. That closes the old window as well. Or narrow
  the PLAN sentence to the sidecar recording only, and note the
  whole-transfer race as known.

### R1A-08 — nit — `diff_files::run` builds every unit's transfer and rereads all baselines before filtering
- **Where:** `src/plan/diff_files.rs:128` and `:139`.
  - `crate::baseline::store(..).all()?` is read again, though
    `plan::diff::run` already has `baselines`.
  - `scope.xfer(...)` (unit excludes and globs) is built for every planned
    unit, including repos and unchanged units, before the `adoptable` and
    `PerFile` checks.
- **Impact:** wasted work on every dry run. An error building excludes for
  an unrelated, settled unit now fails the whole dry run.
- **Fix:** pass `baselines` in, and build `x` only after the unit passes
  `adoptable(..)` or matches `Decision::PerFile`.

### R1A-09 — nit — the "children first" loop in `select::desired` is dead code
- **Where:** `src/native/select.rs:39-55`, and its doc at `:13-17`.
- **Evidence:** mutant M23 disables the loop and passes every test. It is
  equivalent: the loop inserts `p` only when `p` was taken, the source has
  no `p`, the target has `p` as a directory, and something under `p`
  remains. In exactly that case the parent loop at `:56-71` reaches `p`
  from that child and inserts `source.get(p)`, which is `None`, so it falls
  back to `target.get(p)`, the same entry.
- **Fix:** drop the loop and let the parent loop's comment carry "a kept
  child keeps every directory above it". Or keep it and say it is an
  optimization. As written, a reader believes two mechanisms are needed.

### R1A-10 — nit — the rev 25 line says "Nothing new crosses to home"; a 0.4.14 home cannot read a `Report` naming `per file`
- **Where:** PLAN.md:23, against PLAN.md:809-816 and
  `daemon/wire_views.rs:88-91` (`ReportedUnit { decision: Decision }`,
  sent by `plan/report.rs:20-36`).
- **Impact:** a 0.4.15 leaf syncing against a 0.4.14 home prints "home did
  not journal it", and home's fleet view misses that report. The "Versions"
  paragraph says this, and it follows the 0.4.12 precedent. The rev line
  contradicts it.
- **Fix:** reword the rev line, for example "nothing home acts on changes".
  The version call itself is unaffected (below).

## Version call

0.4.15 holds. What crosses to home:
- `Agree`'s `Baseline`, with `unresolved` encoded as
  `Present("unresolved")`. The shape is unchanged, and the golden test
  pins it.
- `BeginPush`, `Rehash`, `Settle` and `Interrupted`, whose shapes are
  unchanged. `Rehash` needs only the lease, so it works without a push.
- `Marker` inside `Report` and `Contact`, where 0.4.14 ignores the new
  `per_file` field because no record type denies unknown fields.

The only read failure is `Report` (R1A-10), which is best effort. A
downgraded leaf fails closed on the per-file marker's record version 2.
That is documented, and `marker.rs` tests it with a version-1-only reader.
Mixed 0.4.14 and 0.4.15 can sync, so it is a compatible feature under
`0.BREAKING.FEATUREORFIX`.

## R0 resolution table

| R0 | Status | Evidence |
|---|---|---|
| R0-01 (critical) | **verified fixed** | `files_record.rs:112` exact rule. `apply_files.rs:178-206` hashes first, then reads the manifests, then records `unresolved` on both sides unless exact. Test `an_edit_after_a_file_was_sent_is_never_pulled_over` edits at `Rehash` and then home: the result is a file conflict, and the leaf's edit is kept. M01 is killed by 6 tests. |
| R0-02 | **verified fixed** | `files_record.rs:51-56` (`landed`: a kept directory counts) records the actual entry on that side. Test `a_deleted_directory_holding_excluded_content_settles_in_one_sync` covers both directions and is then `settled`. M19 is killed. |
| R0-03 | **verified fixed** | `decide_all.rs:119-132` loads the sidecar when a per-file marker of this leaf is open. `decide.rs:113-115,186-205`. Test `a_failed_settle_resumes_per_file_and_moves_nothing`. M05 is killed. |
| R0-04 | **verified fixed** (part A depth) | `apply_files.rs:123-128`: `fenced` only when the push half moves something or this host's own push marker is open. Test `a_stopped_pull_only_unit_leaves_no_marker_on_home`. M20 is killed. |
| R0-05 | **fixed by inspection** | `apply_files.rs:250-263`: `Settle.changes` is the push half only, and the pull half is named in `detail`. Test `rolling_back_a_two_way_push_leaves_the_pull_halfs_sources`. Not mutation-checked by me; part B's area. |
| R0-06 | **fixed; partly tested** | The sidecar's `u` list is shown from `decide_all.rs:106-109` in red by `render_files.rs:31-42`, and in `status` through `leaf_status → plan`. A lone skip is untested: R1A-04. The code is correct, per the probe. |
| R0-07 | **fixed by inspection** | `apply_files_stop.rs:24-49` journals the push half first. Test `a_stopped_pull_half_after_the_push_half_resumes_per_file`. Not mutation-checked; part B's area. |
| R0-08 | **verified fixed** | `baseline_files.rs:33` `UNRESOLVED = "unresolved"` as `Present`. Golden test `an_unresolved_baseline_is_the_old_wire_shape`. It parses with the current types, which are 0.4.14's: `Baseline`, `UnitState` and `Agree` are unchanged in the diff. |
| R0-09 | **verified fixed** | `per_file.rs:95-96` counts only additions and modifications under the path. Test `a_kind_change_over_paths_gone_on_both_goes_over`. M04 is killed. The mirror direction is untested: R1A-03. |
| R0-10 | **verified fixed** | `baseline_files.rs:152-164`: common means equal in every field. Round-trip test with differing link modes. M06 is killed. The record side is untested: R1A-06. |
| R0-11 | **verified fixed** | `decide.rs:108-115`: only the leaf's own `per_file` marker. Test `only_the_leafs_own_per_file_marker_resumes_per_file` (a home push marker alone resumes whole). |
| R0-12 | **verified fixed** | PLAN.md :817-823 says a downgrade fails every `status` and `sync` on that leaf until 0.4.15 is reinstalled. |

No R0 finding remains open.

## Checked and found sound
- **D2 table.** I traced it per path:
  - the leaf's and home's kind changes, both ways;
  - a deleted directory against a child changed on the other side;
  - an added directory against a deletion;
  - modes on files and directories;
  - link retargeting and link modes;
  - both gone, and both the same now;
  - modified against deleted, both ways;
  - answered subtree conflicts (the whole subtree goes to the half of the
    copy taken) and skipped ones (in neither half).

  No row writes over a side whose entry differs from its own baseline
  without a person's answer. The probe ran kinds, links and modes end to
  end and the unit settled.
- **D3.** I checked:
  - the question text (`File conflict: <unit>/<path> (both changed since
    baseline)`, size and ISO mtime per side, `directory`, `link → t`);
  - the three choices;
  - an answer is planned again and shown before "Apply this plan?";
  - skip lets the rest go, then a red list and exit 2;
  - a lone skip with nothing to apply still exits 2 (`skipped(0, t)`);
  - `--yes` and no terminal block, with nothing written;
  - answers and skips that name no open file conflict are refused by the
    daemon. The skip side is untested (R1A-05).
- **D4.** The fallback happens once, until any loose baseline is written
  with its sidecar: a whole push, pull, resume, adoption or answered whole
  conflict. The reason is shown. Corrupt, other-version and other-baseline
  sidecars are handled. A per-file marker without manifests is a resolvable
  whole conflict.
- **Sidecar.** It is keyed by the hash of `(rel, at, leaf, home)` and
  authenticated by each field. It is written before the baseline and pruned
  after. Common entries are exact. Its size is reasonable.
- **Digest.** It covers the decision (each file conflict and its answer)
  and each half's deletions per side. Tested; M12 is killed.
- **No Tokio.** All changed files are at most 300 lines. fmt, clippy and
  the tests are green.

## Severity Summary
- **Critical:** none.
- **Major:** R1A-01 (`src/native/select.rs:30-38`).
- **Minor:**
  - R1A-02 (`src/decide/per_file.rs:63-70,113`);
  - R1A-03 (`src/decide/per_file.rs:96,132`; `per_file_tree_tests.rs`);
  - R1A-04 (`src/plan/diff_files.rs:158,175`; `apply_files_rows_tests.rs:187-220`);
  - R1A-05 (`src/plan/apply_gate.rs:150-160`; `apply_files_rows_tests.rs:235-243`);
  - R1A-07 (`src/plan/apply_after.rs:22-41,88-102`; PLAN.md:778-779).
- **Nit:**
  - R1A-06 (`src/plan/files_record.rs:104`);
  - R1A-08 (`src/plan/diff_files.rs:128,139`);
  - R1A-09 (`src/native/select.rs:39-55`);
  - R1A-10 (PLAN.md:23).

## What's Done Well
- The hash stays the fast path, and per-file logic touches exactly one
  table row plus the marker-resume row. The blast radius is small.
- "Changed against your own baseline entry, the same by the transfer's
  comparison" is the right pair of comparisons. It absorbs link modes and
  mtime rounding without ever deleting a changed path.
- Each half is the target's own manifest plus a selection, run through the
  unchanged `native::diff`. Ordering, kind changes, read-only directories
  and deletions come for free.
- The R0-01 fix is precise: hash first, then read, then require exactness,
  and fall back to `unresolved`. The test that drives it injects the edit
  at exactly the right call (`Rehash`).
- The acceptance tests assert specifics: the exact change lines, exactly
  one `[y/N]`, a specific `why` string, `everything(&bed) == before`. They
  do not just exercise the paths. 21 of 26 mutants are killed, including
  every R0 fix I mutated.
