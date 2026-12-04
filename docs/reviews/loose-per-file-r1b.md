# Review R1-B: applying two-direction loose units (rev 25, 0.4.15)

Run `loose-per-file-20261203`, first full code review, part B of two: the apply
side and data safety (brief D5). Part A covers the decision table, sidecar
format, CLI questions and rendering.

## Summary

The per-file apply path (`src/plan/apply_files.rs` and what it relies on) does
what the brief and the rev 25 design say on every path I traced and probed. The
push goes first and home backs it up. The pull is held to the target the plan
saw, and only the paths the person took home's copy of go to
`backup/resolved`. The leaf's v2 marker is written before anything else, and
home's marker only when the push half moves something. The baseline records
what was sent and becomes `unresolved` unless every recorded entry is what the
post-transfer manifest shows (R0-01). Settle carries only the push half
(R0-05). All gates are green, and 19 of 28 targeted mutants are caught. I found
**one major issue**: an interrupted per-file sync whose sidecar is lost, then
resolved by taking home's copy whole, leaves home's push marker behind. The
next sync then resumes a **whole push** and silently overwrites home's newer
edits with the leaf's copy, which is the 2026-12-03 incident shape. I reproduced
this with a probe. The other findings are minor: run reporting after
late errors, over-keeping in a resumed backup, and test gaps shown by surviving
mutants.

## Scope and Evidence

- **Date / description:** 2026-12-03, rev 25 "loose units per file", apply
  side (D5).
- **Commits:** base `6ef41d0` .. head `fa63bd9ece9eeaf2c98bc52da6e24f4f930d9c34`.
  Range `6ef41d0..fa63bd9`: design `8111593`, design review `29229ad`,
  implementation `fa63bd9` (0.4.15). Frozen commit reviewed. No uncommitted
  inputs. The untracked `docs/loops/.../journal.md` and `state.md` in the main
  checkout were not reviewed.
- **Contract:** `docs/loops/loose-per-file-20261203/brief.md` (D1–D6,
  Acceptance). Design: PLAN.md rev 25 "Loose units per file". Prior review:
  `docs/reviews/loose-per-file-r0-design.md`.
- **Order of reading:** I read the brief and formed expectations first (push
  backups, a held pull, marker ordering, resume at each stop point, a
  directory kept for a child, nested repos, rollback deleting pull sources,
  baseline/hash drift). I read the design text and the R0 review only after
  that.
- **Files read in full:** `plan/apply_files.rs`, `apply_files_stop.rs`,
  `files_record.rs`, `diff_files.rs`, `diff_xfer.rs`, `native/select.rs`,
  `native/transfer.rs`, `transfer_run.rs`, `transfer_done.rs`, the diffs of
  `apply.rs`, `apply_each.rs`, `apply_unit.rs`, `apply_after.rs`,
  `apply_step.rs`, `apply_gate.rs`, `xfer.rs`, `mod.rs`, `native/backup.rs`,
  `marker.rs`, `write_set_*.rs`, `baseline.rs`, `baseline_files.rs`,
  `decide.rs`, `decide/resolve.rs`, `decide/rollback.rs`,
  `plan/decide_all.rs`, `daemon/home_apply.rs`,
  `home_backup.rs` (`open_run`/`record_run`), `daemon/leaf_sweep.rs`,
  `native/receive.rs`, `receive_tree.rs`, `receive_guard.rs`, `guard.rs`
  (1/3/4/6), `plan/dirty.rs`, and the per-file test files
  (`apply_files_*_tests.rs`, `files_record_tests.rs`, `select_tests.rs`,
  `rollback_tests.rs`).

### Commands and results

All runs used a detached worktree of `fa63bd9` under the scratch root with
`CARGO_TARGET_DIR=.../target-r1b`.

| Command | Result |
|---|---|
| `cargo fmt --check` | exit 0 |
| `cargo clippy --all-targets -- -D warnings` | exit 0, no warnings |
| `cargo test --all-targets` | exit 0: lib 904 passed, 1 ignored; bin 0; integration 2 passed |
| mutation driver (28 mutants, `cargo test --lib -- plan:: decide marker baseline native::select native::backup native::receive daemon::home_rollback`, 341 tests in the filter) | unmutated control: 341 passed. 19 killed, 9 survived (table below) |
| probe tests P1–P5 (scratch file added to the worktree only) | all 5 failed as designed, each showing the gap it targets (below) |

The worktree, target dir and probe directory were removed afterwards
(`git worktree list` shows only the main checkout and part A's `r1a-wt`). The
main checkout is unchanged at `fa63bd9`.

### Mutation results

| ID | Mutation | Result |
|---|---|---|
| M01 | pull half without the leaf backup | killed (2) |
| M02 | leaf marker never written | killed (6) |
| M03 | pull half runs after a failed push half | killed |
| M04 | Settle.changes widened with the pull half (R0-05) | killed (rollback test) |
| M05 | home always fenced (R0-04) | killed |
| M05b | own push marker does not fence (R0-03 resume) | killed (3) |
| M06 | `exact` always true (R0-01) | killed (5) |
| M07 | receiver-kept directory not accepted (R0-02) | killed (2) |
| M08 | push half not reported when the pull half fails (R0-07) | killed |
| M09 | guardrail 6 dropped on the resumed pull half | killed |
| M10 | per-file marker resumes as a whole push (incident shape) | killed (8) |
| M11a | pushed path records the leaf's entry now, not as sent | killed (2) |
| M11b | pulled path records home's entry now, not as sent | **survived** |
| M12 | leaf backup keeps everything (`only` ignored) | killed |
| M13 | `as_planned` always true | killed |
| M14 | whole take does not clear the per-file marker | killed |
| M15 | `desired`: "kept child keeps its directory" loop removed | **survived** (equivalent, see R1B-07) |
| M16 | backup run in the marker not reused on resume | **survived** |
| M17 | marker `started_at` reset on resume | **survived** |
| M18 | `rec.missed` check removed | **survived** |
| M20 | lease check after the halves removed | **survived** |
| M21 | `Backup::keep` no longer removes an unkept file | **survived** |
| M22 | no sidecar written by a per-file apply | killed (6) |
| M23 | Settle always as a pull | killed (16) |
| M24 | `keep_only` empty (keep everything) | killed |
| M25 | push half not reported when the push half itself fails | **survived** |
| M26 | leaf marker not deleted at the end | killed (18) |
| M27 | abort check before the unit's first write removed | **survived** |

### Probes (scratch tests, not committed)

- **P1:** per-file, `Settle` fails, then resume. Result: run-1 (which carried
  the push half) stays `reported: false, changes: []`, and run-2 is reported
  empty. **P1b**, the same with a whole push, behaves identically, so this is
  pre-existing (R1B-03).
- **P2:** push half done, pull half cut, sidecar removed, whole take of home's
  copy. Result: reproduced R1B-01.
- **P3:** home's `Rehash` fails after both halves. Result: `Failed`, the push
  run is unreported, and no `Interrupted` is journaled (R1B-03).
- **P5:** resume whose marker names a backup run, with the answer changed from
  home to leaf. Result: the plainly pulled `pulled.txt` (leaf copy unchanged
  since the baseline) is moved into the backup (R1B-04).

## Findings

### R1B-01 — major — a whole take of home's copy after a per-file push half leaves home's push marker; the next sync resumes a whole push over home's newer edits

- **Where:** `src/plan/apply_unit.rs:228` clears only the leaf marker.
  `src/decide/resolve.rs:70-78` makes the per-file-marked unit resolvable.
  `src/decide.rs:108-133` treats the leftover home marker as a whole
  `Resume { Push }`.
- **Violates:** brief D5. The unit must resume "without being misread", and
  the stale-leaf-over-home incident must not recur. PLAN rev 25 Resume also
  says such a unit "is never resumed whole".
- **Scenario (reproduced, probe P2):**
  1. A per-file sync of `work` finishes its push half. Home now holds the
     leaf's push marker and its run.
  2. The pull half is cut (`Fault::CutAfter(1, 0)`).
  3. The sidecar is lost, so `resume_per_file` returns a resolvable whole
     conflict.
  4. The person answers "take home's copy". The whole pull runs, clears the
     leaf's per-file marker (apply_unit.rs:228), and settles as a pull, so
     home's push marker stays.
  5. Home's own user edits `quiet.txt` on home.
  6. The next sync decides `Resume { direction: Push }` from the leftover home
     marker and pushes the leaf's whole unit. Home's `quiet.txt` goes back to
     `q\n` with no question asked. The edit survives only in
     `home-cfg/backup/leaf/<push>/run-2/quiet.txt`.

  While the marker stands, it also quarantines `work` and every repo under it
  for every other leaf (R0-04's blast radius). The person explicitly chose
  home's copy, and the leftover marker reverses that choice in the other
  direction.
- **Trigger likelihood:** it needs a lost, corrupt, or other-version sidecar
  while a per-file marker is open. That is rare, but this is exactly the path
  D4/D5 send people down when it happens, and the overwrite is silent.
- **Fix:** when a whole take replaces an open per-file sync
  (`markers.get(..).is_some_and(|m| m.per_file)` at apply_unit.rs:228), also
  clear this host's push marker on home. One option is `Settle` with
  `Some(Direction::Push)` and empty changes, which `clear_push_marker` already
  handles. Better, to keep the run, send `Interrupted { Push, changes: [] }`
  first and then a settle that clears it. Alternatively, make `begin_push`
  (Take::Leaf) and the take-home pull path both drop the own push marker.
  Test it with P2: after the take, `home_markers` is empty, and a later
  home-only edit is pulled, not overwritten.

### R1B-02 — minor — the resumed per-file push is never reported when the first attempt died after its halves (pre-existing pattern, wider window here)

- **Where:** `src/plan/apply_files.rs:179-224`. `rehash_home`, `rehash_leaf`,
  `ops.manifests` and `Agree` errors propagate with `?` and become
  `Outcome::Failed` through `apply_each.rs:128`, with no `Interrupted`.
  `daemon/home_backup.rs:150-191,208-251` adds a new run on resume and
  reports only the last one.
- **Violates:** the intent of R0-07 ("rollback knows what it created").
- **Scenario (reproduced, P1 and P3):**
  1. Both halves finish, then `Rehash` fails (P3) or `Settle` fails (P1,
     R0-03's stop point).
  2. Run-1, which created the push half's files on home, stays
     `reported: false, changes: []`.
  3. The resume opens run-2, moves nothing, and reports it empty.
  4. A later `rollback` of that push says "a run never reported on may have
     added files that stay" and leaves every file the push half created on
     home.

  P1b shows that a whole push has the same behavior, so the pattern is
  pre-existing. The per-file path adds more fallible steps after the transfer
  (two rehashes and a manifest read), so it hits more often.
- **Fix:** wrap everything after the halves in one fallible block. On error,
  call `interrupted(ops, u, &e.to_string(), both.0, both.1)` instead of `?`,
  so the push half is always reported before the unit stops. For R0-03's
  stop point (Settle fails after the baseline), consider having `open_run` on
  resume carry the previous unreported run's changes, or having `Settle`
  report every unreported run. Add P1/P3 as tests.

### R1B-03 — minor — no test reports a push half that itself fails, and its journaled flag is vacuous

- **Where:** `src/plan/apply_files_stop.rs:31-48` and
  `apply_files.rs:155-158`.
- **Evidence:** mutant M25 (send `None` for the push changes when the push half
  fails) survives. `a_stopped_push_half_resumes_per_file` asserts
  `journaled: true`, but `interrupted` starts at `journaled = true` and stays
  true when no call is made, so the assertion passes even if nothing reaches
  home.
- **Fix:** in that test, assert that the push's run-1 is `reported` with the
  partial changes (or `changes: []` for `CutAfter(0,0)`) and that a "push
  interrupted" journal line exists. Make `journaled` false when nothing was
  sent, or start it at false.

### R1B-04 — minor — a resumed unit whose marker names a backup run keeps every path its pull replaces, not just the taken ones

- **Where:** `src/plan/apply_files.rs:104-108,159-163` and
  `native/backup.rs:125-132` (`only` empty means everything).
- **Violates:** PLAN rev 25 Apply step 4: "a path the table pulled on its own
  is not [kept], as a plain pull's is not".
- **Scenario (reproduced, P5):**
  1. A run takes home's copy of `both.txt` and is interrupted, so the marker
     names a backup.
  2. On resume, the person takes the leaf's copy instead, so `taken` is empty.
  3. `pull_x` gets `backup: Some(dir)` and `keep_only: []`. The plain pull of
     `pulled.txt` moves the leaf's unchanged copy into the backup.

  No data is lost, but the backup holds files the person never chose. On a
  75k-file unit, a resume could copy a large pull into `backup/resolved`.
- **Fix:** set `backup: (!taken.is_empty()).then(|| backup.clone()).flatten()`
  for the pull half. Keep the marker's run so a later answer reuses it, but
  keep nothing when nothing is taken. Alternatively, make
  `Backup::only(vec![])` mean "keep nothing" for this caller. Add P5 as a test.

### R1B-05 — minor — surviving mutants: the resume and late-stop paths lack tests

These are equivalent only by test design. I demonstrated each difference from
the code:

- **M11b (`files_record.rs:102`):** recording home's entry *now* for a pulled
  path, instead of the entry it was sent as, survives. The two differ when home
  edits a pulled file after it was sent and before the manifest read. With
  `sent`, the baseline is `unresolved` and the edit is pulled next time. With
  `h`, the record can be exact and the edit is never pulled. R0-01's test
  exercises only the push side. Add the mirror test: edit home's copy in the
  `Rehash` hook.
- **M16 (`apply_files.rs:104`):** ignoring the marker's backup run survives,
  because `a_stopped_pull_only_unit_leaves_no_marker_on_home` creates the new
  run in the same second as the old one, so
  `backup/resolved/<when>/work` is the same path. Call
  `testutil::next_second()` before the resume.
- **M17 (`apply_files.rs:115`):** resetting `started_at` on resume survives. A
  second interruption would then move guardrail 6's window past leaf writes
  made between the two runs. Test: interrupt, resume, interrupt again, then
  check the marker's `started_at`.
- **M18 (`apply_files.rs:193`):** the `missed` check has no test. Use a hook
  that edits a pushed file on home between the push and the manifest read,
  then assert `Interrupted` with both markers kept.
- **M20 (`apply_files.rs:174`):** the lease check after the halves has no test.
- **M21 (`native/backup.rs:207`):** the removal of an unkept file in a
  partial-keep backup has no test. No test pulls a deletion of a non-taken
  path while a backup is active.
- **M27 (`apply_files.rs:98`):** the abort check before the unit's first write
  has no test.

### R1B-06 — nit — the pull half can start after the abort is raised

- **Where:** `src/plan/apply_files.rs:155-166` and
  `native/transfer_run.rs:148-162`.
- **Issue:** nothing checks `watch.abort()` between the halves. If the CLI
  hangs up just after the push half finishes, the pull's first phase still
  runs on the leaf: kind-change replaces with their deletions, and mkdirs. It
  fails only once it opens data connections. Everything it does is planned,
  held to the target and covered by the marker, so nothing is lost. It does
  break the "nothing more is written once the abort is raised" shape that
  apply_each keeps between units.
- **Fix:** before the pull half, add
  `if watch.abort().raised() { return Ok(interrupted(.., both.0, None)) }`.

### R1B-07 — nit — the "children first" loop in `desired` is redundant

- **Where:** `src/native/select.rs:39-55`.
- **Issue:** mutant M15 removes that loop and survives both `select_tests` and
  the rows tests. The parent-making loop (57-71) already restores a kept
  child's parent from the source, or from the target when the source lacks
  it, which is the "deleted here, child added there" case. I found no input
  where the two orders differ. Either delete the loop or add a test showing
  the case it covers (the target's mode kept over the source's). As written,
  it is unproven extra logic in a data-safety path.

## R0 resolutions (part B area)

| ID | Status | Evidence |
|---|---|---|
| R0-01 | **fixed** | `files_record.rs:112` sets `exact` only when every recorded entry equals the post-hash manifest; otherwise both sides are `UNRESOLVED` (`apply_files.rs:202-206`). The hash is taken before the manifest read (177-181). Killed by M06/M11a (`an_edit_after_a_file_was_sent_is_never_pulled_over`). The pull-side mirror is untested (R1B-05, M11b). |
| R0-02 | **fixed** | `landed` accepts a directory kept on the target (`files_record.rs:51-56`), and that side's actual entry is recorded. Receiver deletes are `rmdir` only (`receive_tree.rs:129-160`). Killed by M07 (`a_deleted_directory_holding_excluded_content_settles_in_one_sync`). |
| R0-03 | **fixed** (with a reporting gap, R1B-02) | `decide_all.rs:119-131` loads the sidecar when a per-file marker is open. `decide.rs:113` resumes it per file, and `own_push` fences it so Settle clears home's marker. Killed by M05b/M02. Run-1's changes stay unreported (P1). |
| R0-04 | **fixed** | `apply_files.rs:123-143`: `BeginPush` only when the push half has changes or this host holds a push marker on the unit. Killed by M05 (`a_stopped_pull_only_unit_leaves_no_marker_on_home` asserts no marker and no empty push record). R1B-01 is a different path that leaves a marker behind. |
| R0-05 | **fixed** | `apply_files.rs:259-262`: Settle changes are the push half's only, and the pull half is named in the detail text. Killed by M04 (`rolling_back_a_two_way_push_leaves_the_pull_halfs_sources`). |
| R0-07 | **fixed for the stated case** | `apply_files.rs:170-172` with `apply_files_stop.rs:24-48` journals the push first, then the pull. Killed by M08. The same gap remains for errors after the halves (R1B-02), and a push-half failure's report is untested (R1B-03). |
| R0-11 | fixed (checked in passing) | Only the leaf's `per_file` marker selects the per-file resume (`decide.rs:113`). |
| R0-12 | accepted as documented | The v2 marker is refused by a version-1 reader (`marker.rs` test). Fail-closed. |

## Checklist Results

### 1. Panic & Crash Paths
No issues found. I checked `apply_files.rs`, `files_record.rs`, `select.rs`,
`backup.rs` and `baseline_files.rs`. There are no unwraps outside tests. The
`unwrap_or_default` on sidecar key serialization (baseline_files.rs:108) is
infallible for those types. Slicing in `select.rs` is range-based on owned
strings, and `rsplit_once('/')` is safe.

### 2. Concurrency & Thread Safety
No new issues found. The unit runs under the home queue lease. The halves are
sequential. The receiver's `touched` mutex is pre-existing. Live edits during
the sync are handled by the hash-then-manifest order (R0-01) and by the pull
receiver's `guard::still`. Home-side edits during the push half are kept in
the push backup, as for any push. R1B-06 (abort between the halves) is
ordering, not a race.

### 3. Resource Management
- R1B-04: the backup over-keeps.
- A new backup dir is created before the marker names it, so a crash in
  between leaves an empty run that `leaf_sweep` removes after 14 days. That is
  fine.
- Sidecars are pruned after the baseline write, and `baseline::remove` drops
  them. I checked that every leaf baseline write and removal goes through
  `put_with_files` and `remove`: the only `baseline::store(..)` writers left
  are reads, and `write_set_allowed.rs` pins those counts.

### 4. Error Handling & System Boundaries
R1B-02 (errors after the halves become `Failed` without reporting the push
run), R1B-03 (vacuous `journaled`).

### 5. Input Validation & Security
No issues found. Every path the push half writes on home goes through home's
receiver (`check_rel`, policy excludes, real-dir checks) and `record_run`'s
`check_rel` on the changes. The leaf receiver checks the same way. No new
network, subprocess or environment capabilities. No dependency changes
(Cargo.lock changes only the crate's own version).

### 6. Semantic Correctness
- R1B-01: a leftover home marker reverses the person's choice.
- R1B-04.

I traced the following and found them sound:

- Push first, then pull.
- Pull held to the plan's target (`expecting(&d.target)`), so a leaf file
  changed since the decision fails the unit.
- `as_planned` re-decides before any write.
- Directories are never removed recursively by either half (`rmdir`), so
  excluded content and nested repos survive.
- `Backup::keep` removes only non-directories, because its callers check.
- Guardrail 1: loose units have no dirty guard, and repos inside them are
  excluded by the union in both walks (`diff_xfer.rs:41,75-78`).
  `the_repos_inside_a_per_file_unit_are_left_to_themselves` passes.
- Guardrail 6 applies per file to the resumed pull half, excluding taken
  paths, and the marker's `started_at` is kept (M09 killed; M17 survives).
- Guardrails 4/5 apply per half.
- F5: `Remove` still goes through the whole path, with excludes from the
  unserved spec, and drops the sidecar
  (`removing_an_unsubscribed_per_file_unit_drops_its_manifests_and_spares_its_repos`).
- A rolled-back push holds `PerFile` as a non-resolvable conflict until
  `--accept-rollback` (`rollback.rs:81-88`).
- Crash points:
  - Sidecar written before the baseline: the sidecar is keyed by the
    baseline's identity, so a crash leaves the old pair usable.
  - Crash after `Agree` and before the leaf baseline: the resume reads the old
    baseline and the moved paths are "same now".
  - Crash after Settle and before the leaf marker delete: the resume is
    unfenced, moves nothing, and settles as a pull.

### 7. Architecture & Design
No issues found beyond the nit in R1B-07. The two halves reuse
`native::diff`, the receivers, backups and markers, rather than adding a
second transfer engine. That is the right call. `files_record` is a small pure
function. Files stay under about 300 lines (`apply_files.rs` is 268).

### 8. Test Quality
- Strong: real stop points (`Faulty` cuts per data connection, `on_call`
  hooks at `Settle`/`Rehash`/`Manifest`), the 2026-12-03 scenario end to end,
  rollback of a two-way push, and a live edit during the sync.
- Gaps: R1B-03, R1B-05 (seven surviving mutants), and no test for the R1B-01
  path.

### 9. Code Organization
R1B-07. No other issues found: no dead code or stale TODOs in scope, and the
write-set allowances match the new call sites (`apply_files.rs` `.put(` 1 and
`.delete(` 1, `.apply_half(` 2).

## Severity Summary

- **Critical:** none.
- **Major:** R1B-01 (`src/plan/apply_unit.rs:228`, `src/decide.rs:108-133`).
- **Minor:**
  - R1B-02 (`src/plan/apply_files.rs:179-224`)
  - R1B-03 (`src/plan/apply_files_stop.rs:31-48`)
  - R1B-04 (`src/plan/apply_files.rs:159-163`)
  - R1B-05 (test gaps; see the mutation table)
- **Nit:**
  - R1B-06 (`src/plan/apply_files.rs:155-166`)
  - R1B-07 (`src/native/select.rs:39-55`)

## What's Done Well

- Push-first ordering is argued from "home is the backup" and implemented
  exactly that way.
- The leaf marker comes first, carries the backup run, and is reused on resume.
- The R0-01 rule is implemented as one simple invariant (`exact`), not
  special cases.
- The hash is taken before the manifest read, so a live edit can only make the
  record less trusted, never more.
- Each half is carried out by the existing change list and receivers
  (`select::desired` + `half`), so ordering, kind changes, read-only
  directories and receiver-kept directories come for free.
- The fault-injection tests stop the sync at real points, not mocked ones.
  19 of 28 mutants are caught, including every one aimed at R0-01/02/03/04/05/07.
