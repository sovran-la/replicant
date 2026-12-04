# Exit-gate review EXIT3-B: applying a two-direction loose unit, and data safety

**New correctness or safety issues: yes.** E3B-01 (major, not SAFETY in the
bytes-lost sense): a resumed per-file run leaves the leaf's kept copy in a run
that no marker or report names, which goes against the 2026-12-04 ruling.

## Summary

This is part B of the third exit review of loop run `loose-per-file-20261203`
(0.4.15, per-file three-way sync for loose units). Part B covers how one loose
unit is applied in both directions, and every guard that keeps data safe
(brief D5). The apply path is in good shape. The re-decide gate, marker order
(leaf `per_file` v2 marker first, home's only when the push half moves
something or this host already holds one), push-first ordering, home's
one-run-per-transfer push backups, the leaf's reused `resolved` run with
`x.~N` names, the loud failure when a keep cannot be made, the record/exact
rule, Settle carrying only the push half, and the reporting of the push run on
every error path all hold under reading, the existing tests, and 25 of 28
targeted mutants.

One contract gap remains. When an interrupted take of home's copy has already
kept the leaf's copy in the marker's run, a resume that takes nothing more
finishes the unit, deletes the marker, and reports no backup (`backup: None`).
After that, nothing names the run that holds the person's copy. I reproduced
it. Three mutants survived, and each one shows a missing test (E3B-02, E3B-03).
All gates pass.

## Scope and Evidence

- **Date / description:** 2026-12-04, fresh full exit-gate review, part B (the
  apply side and data safety).
- **Reviewed range:** `6ef41d0e` (base) .. `6bdb1b5b1f0fdb55ded924aeb5b964a874f713ad`
  (head, "Per-file sync: a reused backup run keeps every copy"), branch
  `bsneed/loose-per-file`. Reviewed in a detached worktree at 6bdb1b5. The
  main checkout's untracked `docs/loops/loose-per-file-20261203/journal.md` and
  `state.md` were not reviewed inputs.
- **Contract:** `docs/loops/loose-per-file-20261203/brief.md` (D1–D6) and the
  owner rulings of 2026-12-03 (same bytes) and 2026-12-04 (re-plan shown
  before "Apply this plan?"; "every kept copy is in a run a marker or report
  names"; "a backup that can't keep the bytes must fail that unit loudly").
  Design: `docs/PLAN.md` rev 25 "Loose units per file" and rev 22
  "Conflicts". There is no AGENTS.md or REVIEW.md.
- **Independence:** I formed my findings from the brief, the PLAN and the
  diff. I read `docs/reviews/loose-per-file-exit2-b.md` only afterwards, for
  the regression check below. I read no `f*-report.md`.
- **Files read in full:** `src/plan/apply_files.rs`, `apply_files_finish.rs`,
  `apply_files_stop.rs`, `files_record.rs`, `apply_unit.rs`, `apply_after.rs`,
  `apply_backup.rs`, `apply_gate.rs`, `apply_step.rs` (diff), `apply_each.rs`
  (diff), `xfer.rs`, `diff_files.rs`, `diff_xfer.rs`; `src/native/transfer.rs`,
  `transfer_run.rs`, `transfer_done.rs`, `backup.rs`, `backup_place.rs`,
  `backup_copy.rs`, `select.rs`, `receive.rs`, `receive_file.rs`,
  `receive_tree.rs`, `receive_guard.rs`; `src/daemon/home_apply.rs` (BeginPush,
  Agree, Settle, Interrupted, `head_of`), `home_data.rs`, `home_backup.rs`
  (`open_run`, `record_run`), `leaf_sweep.rs`; `src/marker.rs`; `src/decide.rs`,
  `src/decide/per_file.rs`, `rollback.rs`/`resolve.rs` (diff);
  `src/baseline.rs` (diff), `src/baseline_files.rs`; `src/plan/decide_all.rs`
  (diff). Tests read: `apply_files_tests.rs`, `apply_files_keeps_tests.rs`,
  `apply_files_backup_tests.rs`, and `apply_files_guard_tests.rs` (part); the
  rest by name.

### Commands and results (worktree at 6bdb1b5, `CARGO_TARGET_DIR=…/target-ex3b`)

| Gate | Result |
|---|---|
| `cargo fmt --check` | exit 0 |
| `cargo build` | exit 0 |
| `cargo clippy --all-targets -- -D warnings` | exit 0, no warnings |
| `cargo test --all-targets` | exit 0: lib 977 passed, 0 failed, 1 ignored; integration 2 passed |

Other checks: every changed `src` file is at most 300 lines, and the tree
uses no Tokio (or any async runtime).

### Probes (isolated copy `ex3b-probe`, own target dir; removed afterwards)

1. **E3B-01 reproduced.** `both_changed()`, then `take_cut_at_agree` (take
   home's `both.txt`, cut at `Agree`): the run `dir` holds `both.txt` = "L1: the
   leaf's". The next run is a plain `sync_with(SyncOpts::default())`. It
   finished `Done`, and the probe printed `report backup = None`,
   `markers = []`, `journal names run = false`, `kept copy still there = true`.
   The test asserting "some marker or report names the run" failed.
2. **M15 shown to differ:** `probe_m15_marker_keeps_naming_the_run` (take
   home's copy, cut at Agree; resume taking nothing, cut at Agree again; the
   marker must still name `dir`). It passes on 6bdb1b5 and fails under M15.
3. **M17 shown to differ:** `probe_m17_taken_file_moved_since_the_plan` (take
   home's `both.txt`; the leaf's copy is edited after the sync's plan read it,
   before apply decides again). On 6bdb1b5 the result is `Failed` ("changed
   since the plan … nothing of it was written"). Under M17 the result is
   `Done`.
4. **M18 shown to differ:** `probe_m18_home_file_moved_since_the_plan` (take
   the leaf's copy; home's copy is edited after the plan). On 6bdb1b5 the
   result is `Failed` ("changed since the plan"). Under M18 the result is
   `Done`.

### Mutations (isolated copy `ex3b-mut`; each reverted, and the tree was diffed clean against the worktree afterwards)

Kill check: `cargo test --lib -q` (M04 onwards: `-- --skip limits_tests`,
see the observation below).

| ID | Mutation | Result (killing tests, abridged) |
|---|---|---|
| M01 | own push marker no longer fences (`fenced = !push.is_empty()`) | killed (report/resume tests) |
| M02 | pull half keeps every replaced path in the run | killed (`a_resume_that_takes_nothing_keeps_nothing`) |
| M03 | `keep_only` empty (keep all) | killed (`a_pulled_deletion_beside_a_taken_file_is_not_kept`, rows) |
| M04 | reused run: first copy wins, newer copy not kept | killed (`backup::reused_tests` ×6, keeps tests) |
| M05 | pull backup not `.reused()` | killed (keeps tests ×4) |
| M06 | record always `exact` | killed (8 tests) |
| M07 | `landed` always true | killed (`a_pushed_file_not_as_sent_stops_the_unit`) |
| M08 | Settle carries the pull half's changes | killed (`rolling_back_a_two_way_push_leaves_the_pull_halfs_sources`) |
| M09a | pull-half failure drops the push report | killed |
| M09b | error after both halves drops the push report | killed |
| M10a | guardrail 6 removed on per-file resume | killed (`guardrail_6_holds_the_resumed_pull_half`) |
| M10b | guardrail 6 also refuses taken paths | killed (keeps tests) |
| M11 | marker `started_at` reset each attempt | killed (`a_second_interruption_keeps_the_first_start`) |
| M13 | pull half begins after the abort | killed (`a_pull_begun_after_the_abort_writes_nothing`) |
| **M15** | per-file marker drops its backup run when nothing is taken | **survived** → E3B-02 |
| M16 | a resumed unit that moves nothing is not applied | killed (`a_failed_settle_resumes_per_file_and_moves_nothing`) |
| **M17** | `as_planned` ignores the pull target having moved | **survived** → E3B-03 |
| **M18** | `as_planned` ignores the push target having moved | **survived** → E3B-03 |
| M19 | a whole take never replaces the per-file marker | killed |
| M20 | whole transfer `exact()` always keeps the hash | killed (`a_home_edit_after_a_whole_push_was_verified_is_never_pushed_over`) |
| M23 | per-file Settle never as a push | killed |
| M24 | `keep_beside` copy failure swallowed | killed |
| M25 | a failed rename into the backup deletes the path | killed |
| M26 | no free `.~N` name left: overwrite the first | killed (`no_free_name_left_fails_and_leaves_the_path`) |
| M27 | a taken file with no run named | killed |
| M32 | per-file leaf marker resumed whole (the 2026-12-03 incident shape) | killed |
| M33 | `rec.missed` ignored | killed |
| M34 | leaf marker cleared before Settle | killed |

Result: 25 of 28 killed, 3 survived. I demonstrated each survivor against a
concrete input above. None of the three is an equivalent mutant.

**Observation (not a finding):** two tests failed under heavy machine load
(three reviewers' suites at once) in mutant runs whose mutation does not touch
them: `native::transfer::limits_tests::a_push_deleting_80k_paths_completes` and
`a_push_making_90k_directories_completes` (in M02 and M03), and
`daemon::queue_wire_tests::a_leaf_that_hangs_up_while_waiting_is_expired_and_never_reaches_the_head`
(in M23 and M26). All of them pass in the gate run. They look time-sensitive;
I did not investigate further, and I did not count them as kills.

### Not verified

- I ran no real two-machine sync. Everything was exercised in-process
  (`Bed`, `Faulty`).
- E2B-04 (`finish`'s lease check is untested, a nit from exit2-b): I did not
  mutate `watch.check()` in `finish`, and grep finds no test naming it. Its
  status is unverified.
- Linux home with a macOS leaf (case-folding, mtime granularity): not
  exercised. The record/verify rules assume nanosecond mtimes on both sides,
  as whole transfers already do.

## Findings

### E3B-01 — major — not SAFETY (no bytes are lost; the copy becomes undiscoverable) — after a resume, the run holding the leaf's kept copy is named by no marker or report

- **Where:** `src/plan/apply_files.rs:177-181` (`pull_x.backup` only when this
  attempt took something), `:199-203` (`Halves.backup = pull_x.backup`),
  `:205-207` (marker deleted on success); `src/plan/apply_files_finish.rs:123`,
  `:134-136` (report and journal detail). The behavior is pinned by
  `src/plan/apply_files_backup_tests.rs:55-56`.
- **Contract:** owner ruling 2026-12-04: "…so every kept copy is in a run a
  marker or report names." PLAN rev 25, apply step 4 (E2B-05): "A run that
  takes nothing keeps nothing … and the unit's report names no backup."
- **Scenario (reproduced, probe 1):**
  1. `both.txt` changed on both sides. The person takes home's copy. The pull
     half renames the leaf's copy ("L1") into `backup/resolved/<when>/work/`
     (the marker names it). The unit is then cut at `Agree`, or at `Rehash`,
     `Settle`, a lost lease, or a crash. The outcome is `Interrupted`, and
     neither the CLI nor home's journal names the run.
  2. The next `sync` resumes per file. `both.txt` is now "the same now", so
     nothing is taken, `taken` is empty, and `pull_x.backup` is `None`. The
     unit finishes `Done` with `AppliedUnit.backup = None` and no ` backup:`
     in the journal detail. Then the per-file marker is deleted.
  3. "L1" is still in the run, but no marker, report or journal line names it.
     The sweep removes it after 14 days. The person was never told where it
     went. Before rev 25, a whole resolved pull's resume always reported the
     marker's run (`apply_unit.rs:126`, `applied.backup = backup`).
  The same thing happens when the person takes the leaf's copy on the resume
  (`a_resume_that_takes_nothing_keeps_nothing`'s shape), whenever the earlier
  attempt had already kept something in the run.
- **Why E2B-05 led here:** E2B-05 removed the report of a run that holds
  nothing. Its fix keys on "this attempt took something" when it should key
  on "the run holds something".
- **Fix:** report the marker's run whenever it holds any kept copy, from this
  attempt or an earlier one, and otherwise none. For example, `backup:
  backup.filter(|d| !taken.is_empty() || holds_anything(d))` for
  `Halves.backup` and the journal detail, where `holds_anything` is a
  non-empty `read_dir` that ignores unfinished temporaries
  (`backup::is_unfinished`). This keeps E2B-05: a run an earlier attempt left
  empty is still not reported. Add a test: take home's copy, cut at `Agree`,
  then resume with no answer. Assert `r.applied[0].backup == Some(dir)` and
  that home's journal detail contains ` backup:<dir>`. Probe 1 is that test.

### E3B-02 — minor — not SAFETY in the code (a test gap on a data-safety guard) — nothing tests that the marker keeps naming its run on a resume that takes nothing

- **Where:** `src/plan/apply_files.rs:109-113`, `:122` (`mine.backup =
  open.backup` even when `taken` is empty).
- **Contract:** PLAN rev 25 step 4 / review R1B-04: "the marker keeps naming
  it for a later answer". Brief part-B focus: the run must be "named by the
  marker on every path … never swept while named". Leaf sweep:
  `daemon/leaf_sweep.rs` spares only runs that an open marker names.
- **Scenario (mutant M15 survived; I demonstrated the difference with probe
  2):** suppose `mine.backup` were `backup.filter(|_| !taken.is_empty())`. A
  resume that takes nothing and is interrupted again would rewrite the marker
  without the run. The run, which still holds the first attempt's copy, then
  becomes sweepable while the per-file sync is still open. The whole suite
  passes with that mutation. `a_resume_that_takes_nothing_keeps_nothing`
  finishes the resume, so it never looks at the marker in between.
- **Fix:** add probe 2 as a test
  (`probe_m15_marker_keeps_naming_the_run`: take home's copy, cut at Agree;
  resume with no answer, cut at Agree again; assert the marker still names
  the run). If you like, also run the sweep at `now + 365 days` and assert the
  run's copy is still there.

### E3B-03 — minor — not SAFETY (a test gap; the re-decide and backups cover the data) — apply's "no listed path moved since" check is untested for both halves

- **Where:** `src/plan/apply_files.rs:80-81` (`!target_moved(&f.push.target,
  &d.push)` and `!target_moved(&f.pull.target, &d.pull)`).
- **Contract:** PLAN rev 25 "Apply" step 1: "Both halves are diffed again and
  held to the plan as any unit is (the same change lists, no listed path
  moved since); otherwise nothing of the unit is written."
- **Scenario (mutants M17 and M18 survived; I demonstrated the difference
  with probes 3 and 4):** the person takes home's copy of `both.txt` and then
  edits the leaf's copy between the sync's plan and apply (or takes the
  leaf's copy, and home's copy is edited directly on home, which is also a
  workstation). The change lists stay identical. On 6bdb1b5 the unit stops
  with "it changed since the plan … nothing of it was written". With either
  check removed, the unit applies. The edit is kept (in the leaf's resolved
  run or home's push run), so no bytes are lost. But a plan the person did
  not see is carried out, and no test notices.
- **Fix:** add probes 3 and 4 as tests (`probe_m17_…`, `probe_m18_…`; each
  asserts `Outcome::Failed` "changed since the plan" and that the edited
  file is untouched).

## Checked and sound

- **Re-decide gate:** before any write, `as_planned` checks both halves'
  change lists, the conflicts with their answers, and both targets. A stale
  carried same-bytes pair becomes a conflict again, so nothing is written.
  The abort is checked before the marker.
- **Marker order and contents:** the leaf `per_file` v2 marker is written
  first (`apply_files.rs:114-127`). It keeps `started_at` across attempts
  (M11), keeps its run (but see E3B-02), and is cleared only after `Settle`
  (M34). Home's `BeginPush` is sent only when the push half moves something
  or `p.snap.markers` holds this host's push marker for exactly the unit
  (M01). 0.4.14 refuses a v2 marker (`marker.rs` tests).
- **Home's push backup, own run per transfer:** `begin_push` → `open_run`
  always appends a fresh `run-<n>`, also when resuming its own marker
  (`home_backup.rs:178-190`). Data connections write only into the latest
  run, and only with this host's push marker (`home_data.rs:180-195`). A
  per-file sync calls `BeginPush` at most once per attempt, and
  `replaced_push` opens an empty run with no data. So no home run is ever
  written by two transfers, and the non-reused "first copy stands" branch
  (`backup_place.rs:108`) only skips a copy this same transfer made. Across
  connections that rests on what is on disk, not on the per-connection
  ledger, which holds.
- **Leaf backup for take-home answers:** the run is created before the marker
  names it, is reused by every resume (`Backup::reused`, M05), keeps every
  copy under the first free `x.~N` (M04, M26), and refuses to write through a
  non-directory. A keep that cannot be made fails before the rename or
  removal (M24, M25, `a_take_whose_copy_cannot_be_kept_stops_…`). Only taken
  paths and their subtrees are kept (M02, M03). Every other path of the pull
  half is held to the target (`receive_guard::still` before every overwrite
  or delete). Guardrail 6 exempts exactly the taken subtrees (M10a/M10b).
- **Sweep:** `leaf_sweep::sweep` spares any run an open marker's `backup`
  lies under, and the per-file v2 marker is read (`accepts`). A same-second
  collision of `resolved/<when>/<rel>` lands in reused mode, so nothing is
  overwritten.
- **Push first, then pull; pull not begun after the abort** (M13). Every
  error path after `BeginPush` reports the push run: push-half failure, pull
  failure (M09a), `rec.missed`, any error in `finish` including `Settle`
  (M09b). `Interrupted` for a push records the run (`record_run`).
- **Settle:** carries only the push half's changes as a push when fenced,
  otherwise a pull with none (M08, M23). Rollback of a two-way push leaves the
  pull half's sources (test).
- **Baseline record:** a side's hash is kept only if every recorded entry
  equals the manifest read after the hashes (`files_record.rs:123`, M06). A
  path a half wrote must have landed (M07, M33). A receiver-kept directory
  counts as landed and is recorded as it is. Directory mtimes are 0 in
  entries, so a push into a directory cannot wedge `exact`. For whole
  transfers, `exact()` re-reads the target after the hash (M20). I found no
  wedge: whenever `exact` is false, some path reads as changed next time, so
  the next sync moves or settles it.
- **Crash points:** sidecar → baseline → prune (old pair or new pair; the
  sidecar key covers every Baseline field but `version`/`kind`, so a
  same-second rewrite with the same hashes is the same pair). `Agree` comes
  before the leaf baseline, and `Settle` before the marker. A crash after the
  baseline resumes per file, moves nothing, and clears both markers (M16).
- **Resume is never misread, never pushes stale over newer:** a per-file
  marker always decides per file (M32). What moved reads "the same now". A
  home path changed since reads as home-changed (pulled or asked), never
  pushed over. Taking home's copy, then a stop, a re-edit, a resume and a
  second take keeps both copies (`a_resumed_take_keeps_the_newer_edit_…`,
  `a_third_take_…`).
- **Guardrail 1 / nested repos:** both halves are diffed from manifests
  walked through the unit's excludes, including the plan's repos and
  worktrees (`diff_xfer.rs`). A repo created after the plan changes the
  change list, so nothing is written. Tests:
  `the_repos_inside_a_per_file_unit_are_left_to_themselves`,
  `neither_half_touches_a_path_carved_out_of_the_unit`.
- **Guardrails 4/5** run on each non-empty half. **F5:** `Remove` keeps the
  unit's excludes from home's report and `baseline::remove` drops the sidecars
  (test). **Rolled-back push** holds `PerFile` (resumed too) as a conflict
  until `--accept-rollback`.
- **Dry-run pulls on home** (`head_of(…, writes=false)`): a pull session only
  answers `Get`/`Done` (`serve_pull.rs`). Write frames are handled only by
  the push receiver, which still needs a sync entry and a push marker.
- **Tree rules** (`select::desired`, `per_file.rs`): a skipped subtree
  conflict leaves its whole subtree alone, and directories that a kept child
  needs are rebuilt from the source or the target.
- **Progress counters** run over both halves and only rise (EXB-04 test).

## Checklist Results

1. **Panic & Crash Paths:** no issues found in scope. No new
   `unwrap`/`expect` on runtime paths besides `Incoming`'s "open until
   finished" (an invariant). Casts are widening (`i128`).
2. **Concurrency & Thread Safety:** no issues found. The backup ledger is
   behind a `Mutex` shared by one receiver's workers; home's per-connection
   backups rely on disk state (sound, see above). The queue serializes home.
   I did not probe the guard-then-rename window in `commit` (it predates this
   change).
3. **Resource Management:** no issues found. Empty `resolved/<when>/` runs
   from a failed `markers.put` are swept after 14 days. A sidecar is pruned
   on every baseline write and dropped on removal.
4. **Error Handling & System Boundaries:** E3B-01 (what the person is told).
   Backup failures carry the path and the cause, and fail the unit.
5. **Input Validation & Security:** no issues found. `record_run` validates
   the leaf-supplied change paths, and data paths are checked by `checked`.
   The dry-run pull allowance reads only. No new dependencies, subprocesses
   or network capabilities.
6. **Semantic Correctness:** E3B-01. The rest of the D5 guarantees hold (see
   "Checked and sound").
7. **Architecture & Design:** no issues found. The halves reuse
   `native::diff`, the receiver and the transfer, and the split into
   apply_files/finish/stop/files_record is clear.
8. **Test Quality:** E3B-02, E3B-03. The suite is otherwise strong: 25 of 28
   mutants were killed, mostly by end-to-end fault-injected tests. Some
   tests are time-sensitive under load (see the observation above).
9. **Code Organization:** no issues found. Every file is at most 300 lines,
   and the `too_many_arguments` allowances follow the existing `transfer`.

## Severity Summary

- **Critical:** none.
- **Major:** E3B-01, `src/plan/apply_files.rs:177-181`, `:199-207`;
  `src/plan/apply_files_finish.rs:123`, `:134-136`.
- **Minor:** E3B-02, `src/plan/apply_files.rs:109-113`, `:122`. E3B-03,
  `src/plan/apply_files.rs:80-81`.
- **Nit:** none.

## Earlier findings (regression check only, read after the independent pass)

`docs/reviews/loose-per-file-exit2-b.md`:

- **E2B-01** (a resumed take overwrote the newer edit unkept): fixed by the
  reused run and `x.~N`; tests kill M04, M05 and M26.
- **E2B-02** (pull half refusing a leaf edit after the re-decide): tested
  (`a_leaf_file_edited_after_the_re_decide_is_not_pulled_over`). E3B-03 is the
  untested neighbor: an edit before the re-decide.
- **E2B-03** (sidecar written before the baseline): tested (`baseline.rs`).
- **E2B-04** (finish's lease check untested): not verified here.
- **E2B-05** (a resume that kept nothing reported a backup): fixed, but the
  fix overshoots into E3B-01. A resume whose earlier attempt *did* keep
  something now reports nothing either.

## What's Done Well

- The data-loss guards fail loudly and early. A backup that cannot keep a
  path refuses before the rename or removal, at every layer (`place`, `keep`,
  `keep_beside`, EXDEV copy). Mutating any of them breaks named tests.
- Each half's change list comes from the ordinary `native::diff` over a
  `desired` target, instead of a bespoke per-file writer. Order, parents,
  read-only directories and kind changes come for free.
- Home's push runs are one per transfer by construction (`open_run`), so the
  "first copy stands" rule that rollback needs is a structural property, not
  a convention.
- The end-to-end fault-injection tests (`Faulty` cutting at `Agree`,
  `Rehash`, `BeginPush`, or mid-transfer) pin the hardest invariants: the
  resume shape, the push run reported on every error path, and keeping both
  copies across take, stop, edit and resume.
