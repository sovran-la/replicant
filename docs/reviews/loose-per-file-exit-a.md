# Exit-gate review, part A: per-file sync for loose units (0.4.15)

Review date: 2026-12-04. Fresh full review, part A of two: the decision
side, the person-facing side, the same-bytes comparison and its home
admission.

## Summary

The change decides a loose unit that both sides changed file by file
against a baseline sidecar. A file both sides changed into the same size and
mode is compared by its bytes during the dry run. True file conflicts are
asked at the terminal, and the unit moves in a push half and a pull half.
The decision side matches the brief's D2 and the owner ruling. The question
text, the skip and exit-2 path, `--yes` and no-terminal blocking, and the
deletion display all match D3 and D5. The same-bytes path is sound: a
carried pair is held only while both entries are exactly as compared, home
admits only a read under a dry run's entry, a failed read falls back to the
question, and the version call (0.4.15, no wire or data change) holds up.
All four gates pass. The most important finding is a test gap, not a defect:
the "changed under it" half of the tree rule (`per_file.rs:124-125`) has no
test in either direction, so a regression that turns every ordinary
directory-to-file replacement into a file conflict would pass the suite
(mutants M01 and M01b survive, with failing inputs shown below).
**New correctness or safety issues: no.**

## Scope and evidence

- **Reviewed:** the whole change, base `6ef41d0881397a4b6235f8f0996e97654ffc3265`,
  head `d5b0276705808341f06c797554865e260db8558c`, range `6ef41d0..d5b0276`
  (branch `bsneed/loose-per-file`, 137 files, +12368/−1294). Reviewed in a
  detached worktree at d5b0276. No uncommitted inputs: the main checkout's
  untracked `docs/loops/loose-per-file-20261203/{journal,state}.md` are loop
  bookkeeping and were not read as review input.
- **Contract:** `docs/loops/loose-per-file-20261203/brief.md` (D1–D6,
  Acceptance) and the owner ruling of 2026-12-03 on comparing content
  (equal-size, equal-mode regular files only; equal bytes settle the file; the
  baseline records each side's own entry; no wire change; a read that fails
  falls back to that file's question, tested). Design: `docs/PLAN.md` rev 25,
  "Loose units per file (rev 25)" and "The same bytes". There is no
  AGENTS.md or REVIEW.md.
- **Independence:** I formed my findings from the brief, PLAN.md, the diff
  and the code before reading `docs/reviews/` or the `f*-report.md` files. I
  read the prior reviews (r1a, r2, r3) only at the end, to check for
  regressions. None found in part A's scope: R3-01, R3-02 and R3-03 are
  covered by my killed mutants M06, M19 and M08; R3-04's oversized files are
  gone; R1A-03's mirror test kills M04.
- **Part A scope read in full:** `src/decide/{per_file,decision,resolve,rollback}.rs`, `src/decide.rs`;
  `src/baseline_files.rs`, `baseline.rs`, `record.rs`, `marker.rs`;
  `src/plan/{decide_all,diff_files,diff_same,diff_xfer,types,types_digest,types_files,open,unserved,apply,apply_gate,apply_files,files_record,ctx}.rs`
  (apply internals only as far as they hold the plan and the carried pairs);
  `src/native/{select,transfer_compare}.rs`, `diff.rs` (the change);
  `src/cli/{sync,sync_conflicts,sync_conflicts_files,sync_blockers,sync_show,render,render_files,render_sync}.rs`;
  `src/daemon/{home_data,home_apply (head_of),wire_local,leaf,leaf_status,leaf_subscribe}.rs`,
  `queue.rs` (entry kinds), `home_rollback.rs` (queue host). The test files
  for these were read where they carry an acceptance criterion: the AC1
  scenario, the CLI file tests, the same-bytes tests, the tree tests and
  `per_file_tests`.

### Commands and results

All commands ran in the detached worktree with
`CARGO_TARGET_DIR=/Users/bsneed/work/.scratch-loose-per-file-20261203/target-exa`.

| Command | Result |
|---|---|
| `/Users/bsneed/.cargo/bin/cargo fmt --check` | exit 0, no output |
| `cargo build --all-targets` | exit 0 |
| `cargo clippy --all-targets -- -D warnings` | exit 0, 0 warnings |
| `cargo test --all-targets` | exit 0: lib 951 passed, 1 ignored (`daemon_bench_tests`, 4 GiB, pre-existing `#[ignore]`); bin 2 passed |
| `grep tokio Cargo.toml Cargo.lock` | none |
| `wc -l` over every changed `src/*.rs` | largest is 299 (`plan/tests_more.rs`); all ≤ 300 |
| `WIRE_VERSION` / `DATA_VERSION` / `LOCAL_WIRE_VERSION` | 5 / 1 / 8 (`wire.rs` and `frame.rs` untouched by the diff) |

One inconsistency: during the M01b mutation run (a mutant in
`decide/per_file.rs` only), `daemon::remote::bind_real_tests::one_ready_and_one_absent_fail_once_naming_only_the_absent_one`
failed once. Part B's reviewer was running its own test suite on the same
machine at the time. On the clean tree it passed three runs in a row
(8/8 each), and it passed in the full gate run. The test binds real
addresses and its module is rev 24 code this diff does not touch. I put the
failure down to concurrent load, not to this change. I did not explain it
further.

### Mutation probe

I ran 27 targeted mutants with `cargo test --lib -- --skip limits_tests`
(skipping only the two 60-second push-limit tests, which none of these
mutants touch). The script checked that it was running in the isolated
worktree, and restored each file with `git checkout` after its run. At the
end the worktree was clean.

| ID | Site (d5b0276) | Mutation | Result |
|---|---|---|---|
| M01 | `decide/per_file.rs:124` | home-side "changed under": `h.is_some() && h != bh` → `h.is_some()` | **survived** (EXA-01) |
| M01b | `decide/per_file.rs:125` | leaf-side mirror: `l.is_some() && l != bl` → `l.is_some()` | **survived** (EXA-01) |
| M02 | `per_file.rs:142` | "both changed, the same now" row off | killed (7) |
| M03 | `per_file.rs:152` | the modified-vs-deleted copy goes the wrong way | killed (2) |
| M04 | `per_file.rs:166` | directory replaced on push without the changed-under check | killed (2) |
| M05 | `per_file.rs:171` | `out.kept.retain(...)` removed | survived, equivalent (EXA-03) |
| M06 | `plan/diff_same.rs:36` | skipped files compared anyway (R3-01) | killed (2) |
| M07 | `diff_same.rs:43` | no 1 GiB budget accounting | killed (1) |
| M08 | `diff_same.rs:68` | carried pair held by path, not by both entries (R3-03) | killed (3) |
| M09 | `native/transfer_compare.rs:47` | leaf file opened without the manifest check | killed (1) |
| M10 | `transfer_compare.rs:71` | bytes never compared | killed (5) |
| M11 | `transfer_compare.rs:79` | open-descriptor recheck removed | killed (2) |
| M12 | `transfer_compare.rs:85` | path recheck: any entry accepted | killed (1) |
| M13 | `transfer_compare.rs:145` | home's served entry not checked against its manifest | killed (2) |
| M14 | `daemon/home_data.rs:147` | push admitted under a dry run's entry | killed (2) |
| M15 | `home_data.rs:124` | mid-transfer recheck treats a push as a read | survived, equivalent (see §2) |
| M16 | `cli/sync_blockers.rs:32` | a skipped file still blocks | killed (2) |
| M17 | `plan/apply_gate.rs:50` | the gate ignores skips | killed (8) |
| M18 | `cli/sync.rs:152` | exit 2 after a skip dropped | killed (6) |
| M19 | `plan/diff_files.rs:177` | the confirmed sync compares again (R3-02) | killed (3) |
| M20 | `diff_files.rs:198` | `settles` ignores records that settled | killed (7) |
| M21 | `cli/sync_conflicts_files.rs:48` | mtime missing from the question | killed (1) |
| M22 | `decide.rs:170` | per-file with one side empty | killed (1) |
| M23 | `cli/render_files.rs:78` | deletions cut at the preview | killed (2) |
| M24 | `plan/types_digest.rs:50` | pull-half deletions not in the digest | killed (2) |
| M25 | `plan/files_record.rs:114` | the same-bytes record takes the current entries, not the compared ones | killed (1) |
| M26 | `plan/decide_all.rs:130` | a per-file marker does not load the sidecar | killed (1) |

## Checklist results

### 1. Panic and crash paths

No issues found. Scope: every index, cast and arithmetic operation in
`per_file.rs`, `diff_same.rs`, `transfer_compare.rs`, `files_record.rs`,
`baseline_files.rs` and `sync_conflicts_files.rs`. Notes:

- `transfer_compare.rs:157-163`: `bytes.get(at..at + n)` cannot overflow,
  because `frame::unbatch` (`frame.rs:183-193`) already refuses a batch
  whose file sizes do not sum (with `checked_add`) to its payload length.
- `diff_same.rs:40-43`: `budget -= h.size` runs only after
  `h.size > budget` was ruled out.
- `sync_conflicts_files.rs:48`: a negative mtime is clamped and the
  conversion is checked.
- `files_record.rs:95` and `baseline_files.rs:69-74`: both binary searches
  run over vectors sorted by `rel`. `same` comes out of `decide_files_with`
  in `BTreeSet` path order, and `Entry`'s derived `Ord` compares `rel`
  first.

### 2. Concurrency and thread safety

No issues found. Scope: the compare connection inside `Transfer::supervised`,
home's `head_of` checks, data slots, and the dry run's queue entry.

- The compare uses one data connection, inside the plan's own queue entry
  and watch, and closes it with `Done`. Home re-checks the head of the queue
  during the transfer through `still` (`home_data.rs:124-125`).
- M15 survives, but it is equivalent: a queue entry's kind is fixed by its
  id, and `open_session` (`:147`) already refuses a push under anything but
  a sync entry. The re-check is defense in depth.
- I considered whether the compare connection's data slot
  (`(lease, rel)`) could still be held when apply opens that unit's
  connections. Home drops the slot as soon as `Done` arrives. Apply for that
  unit only starts after the rest of the plan, the gate, and a `BeginPush`
  round trip, so I found no realistic window.

### 3. Resource management

No issues found. Scope: sidecar files (`write` goes through
`write_atomic`; `prune` and `drop_all`), the compare's buffers and
descriptors, and the budget.

- `Reading` holds one open file and one chunk-sized buffer at a time, and
  nothing is held whole.
- `put_with_files` writes the sidecar first, then the baseline, then
  prunes. A crash in between leaves either the old pair or the new one, and
  a stale sidecar is `Unusable`, never an error.
- Context, not a finding: the 1 GiB budget is per unit, as the design says.
  A dry run with several per-file units can hold home's queue head while it
  reads several GiB.

### 4. Error handling and system boundaries

No issues found. Scope: the compare's failure modes, sidecar load, and
marker version reads.

- `same_bytes` swallows the supervised result on purpose (`let _ =`,
  `transfer_compare.rs:115`). That is what the owner ruling asks for: an
  unreadable file falls back to its question and never fails the sync. It is
  tested by `bytes_that_cannot_be_read_ask_the_question_and_fail_nothing`,
  `a_refused_or_broken_connection_compares_nothing_and_fails_nothing`,
  `a_file_home_discards_partway_is_not_the_same` and
  `a_leaf_file_changed_while_it_was_read_is_not_the_same`.
- Pairs proven before a connection breaks keep their result. Each pair
  passed every check by itself, so this is sound.
- `baseline_files::load` names each reason it falls back
  (missing, unreadable, another version, another baseline), and
  `decide_all.rs` appends that reason to the whole conflict's text.

### 5. Input validation and security

No issues found. Scope: home's admission of a pull under a dry run's queue
entry, and the carried pairs over local wire 8.

- **Home admission** (`home_apply.rs:32-55`, `home_data.rs:124,147`): a pull
  is admitted under any started entry at the head of the queue whose
  `host` is the caller. The entry kinds are `DryRun`, `Sync`, `Hold` and
  `Rollback`. `Hold` and `Rollback` entries carry home's own fleet name as
  the host (`home_rollback.rs:88-94`), so in practice only the leaf's own
  dry-run or sync entry qualifies. The pull reads through the same
  `spec_of` and policy excludes as a pull under a sync entry. It reads
  nothing a sync entry would not already allow, and it writes nothing:
  `backup` is `None` for a pull (`:156-159`). The leaf's dry run already
  read home's manifest under the same entry (`unit_manifest` with
  `head_of(.., false)`).
- **Carried pairs:** the leaf daemon trusts the `SameRef`s the CLI sends.
  A pair the daemon never compared is still held if both entries exactly
  equal the current ones (`diff_same::held`). It can settle files whose
  bytes differ only if the local client asserts it. The local socket is
  0600 inside a 0700 directory (`daemon/mod.rs:63,149`), so that client is
  the same user, who can already take either copy outright. This is no
  escalation. A carried pair can never settle a file whose entries changed:
  M08 and M25 are killed.
- **Capabilities:** home serves a read in one more situation (the dry
  run); there are no new subprocesses, environment reads or dependencies.

### 6. Semantic correctness

I traced D2 row by row in `per_file.rs:132-207`:

- One side changed goes over: lines 140-141.
- Both changed to the same now is nothing (`alike`: the transfer's
  comparison, `same()`, plus kind).
- Same bytes: only for `comparable` pairs whose entries the dry run
  checked and compared (`decide_files_with`, line 143).
- Modified against deleted keeps the modified copy and records it in
  `kept` (lines 149-157).
- Anything else is a conflict.

"Changed" compares the whole entry against that side's own baseline; a
directory's mtime is always 0 (`manifest.rs:49-52`), so a child's edit never
reads as a directory change. The two tree rules behave as PLAN.md says,
including R0-09 (paths gone on both sides do not count). The owner ruling
holds:

- Only regular files of equal size and mode are compared
  (`comparable`; `files_of_other_modes_are_a_conflict_and_never_read`).
- Equal bytes settle the file, and the baseline records each side's entry
  as compared (`files_record.rs:114`, M25 killed).
- A change after the comparison is never lost
  (`an_edit_after_the_comparison_is_never_lost`).
- No wire change: `only_requests_a_0_4_14_home_knows_are_made`.

D3 holds:

- The question reads `File conflict: <unit>/<path> (both changed since
  baseline)`, each side's size and ISO mtime, then `1) use <home>'s copy`,
  `2) use <leaf>'s copy`, `s) skip`. The answers are 1, 2, s, or a host
  name.
- Skip lets the rest of the unit sync and ends the run with the skipped
  files in red and exit 2.
- `--yes` and no-terminal runs block with exit 2, and nothing is written.

The CLI flow carries skips and same-bytes pairs through
`DryRun`/`SyncOpts.same`. Only the first plan compares
(`diff_same::confirmed`). A pair that is no longer held becomes an open
conflict again: at the CLI's second plan, `blockers` stops the run; in the
sync's own plan, the gate stops it; at apply, `as_planned` fails the unit
with nothing written.

D4 falls back to a whole-unit decision once and says why
(`decide_all.rs:52-56`). Every baseline write after that carries the
sidecar (`no_manifests_decide_whole_once_and_the_next_baseline_carries_them`).

Version 0.4.15 is correct. Baselines are only read on the leaf, and home
does not act on them: home's only baseline uses are `leaf_baselines`
storage and the unserved list. `Baseline`, `UnitState` and `Agree` are
unchanged, and `unresolved` is stored as a `Present` state. The `Marker`
type gains only `per_file`, which is skipped when false, so a 0.4.14 home
and a 0.4.15 home exchange identical markers. No `deny_unknown_fields`
touches any wire type; the only uses are in config. A 0.4.14 home refuses
the dry run's pull, so the compare falls back to asking
(`against_an_older_home_an_answer_or_a_skip_is_the_plan_applied`), and it
cannot parse a `Report` that names `per_file`. PLAN.md documents that
`Report` limitation.

EXA-02 (nit): a stale doc comment.

### 7. Architecture and design

No issues found. Scope: where each responsibility lives.

- The decision is a pure function (`decide_files_with`).
- The comparison sits in the transport layer and reuses the pull protocol.
- Carrying the pairs is plan-context plumbing (`LeafCtx.same`,
  `skip_files`).
- The tree is kept whole in one place (`select::desired`).
- The halves reuse `native::diff` unchanged.
- `apply_gate` blocks on open conflicts rather than inventing a new
  outcome.

### 8. Test quality

Acceptance coverage:

- **AC1:** `apply_files_scenario_tests` covers the dry run (no question,
  5 push deletions, 1 pull, the repo is a unit of its own) and the apply
  (backups, markers cleared, next plan unchanged). The terminal version is
  `changes_on_both_sides_to_different_files_ask_only_to_apply`.
- **D2 rows:** `per_file_tests`, `per_file_tree_tests`,
  `per_file_same_tests`, and end to end in `apply_files_rows_tests` and
  `apply_files_same_tests`.
- **D4:** `apply_files_migrate_tests`.
- **Skip and exit 2:** `a_skipped_file_lets_the_rest_go_and_ends_the_run_with_exit_2`.
- **`--yes` and no terminal:** `nobody_to_ask_blocks_on_a_file_conflict`.
- **Deletions before "Apply this plan?":**
  `every_deletion_of_both_halves_is_shown_before_apply_this_plan`.
- **Fallback:** `apply_files_same_fallback_tests`.

Mutation results: 22 of 27 mutants killed; M05 and M15 are equivalent;
M01 and M01b survive.

#### EXA-01 (minor, test gap): the "changed under it" condition of the tree rule is untested in both directions

- **Location:** `src/decide/per_file.rs:117-128`, specifically `:124` and
  `:125`.
- **Contract:** PLAN.md rev 25, "Two tree rules": a kind change is a file
  conflict "while anything under it was added or modified on the other"
  side. This is the review rule R0-09 / R1A-03. Brief D2 makes a change on
  one side only "No question".
- **Reproduced:** M01 (`h.is_some() && h != bh` → `h.is_some()`) and M01b
  (the leaf-side mirror) both pass the entire suite. The other test failure
  in the M01b run is the unrelated bind test noted under Scope and
  evidence. Each mutant makes the rule count any child present on the other
  side, changed or not. Inputs that tell the mutants apart, run as probe
  tests in the isolated worktree and then removed:
  - Base `d/`, `d/x`, `y`. The leaf makes `d` a file; home leaves `d/x`
    as it was and edits `y`. At d5b0276: no conflict, push `{d, d/x}`,
    pull `{y}`. Under M01: `conflicts: [d]`, push `{}`.
  - The mirror: home makes `d` a file; the leaf leaves `d/x` and edits
    `y`. At d5b0276: no conflict, pull `{d, d/x}`. Under M01b:
    `conflicts: [d]`.
- **Impact if it regresses:** every ordinary replacement of a directory by
  a file or link on one side becomes a question. That breaks D2's "one
  side only, no question", and `--yes` syncs block on it. The existing
  tests (`a_kind_change_against_a_change_under_it_is_one_conflict_at_the_path`,
  `homes_kind_change_against_a_leaf_addition_under_it_is_one_conflict`,
  `a_kind_change_over_paths_gone_on_both_goes_over`) cover the
  "changed" side, and children gone on both sides. None leaves an
  unchanged child on the other side.
- **Fix:** add the two cases above to `per_file_tree_tests.rs`. Each is
  about 10 lines, and the probes as written pass at d5b0276 and fail under
  their mutant.

### 9. Code organization

Scope: file sizes (all ≤ 300), dead code, stale comments, and consistent
patterns.

#### EXA-02 (nit): a stale doc comment on `COMPARE_BYTES` contradicts the compare-once design

- **Location:** `src/native/transfer_compare.rs:29-31`.
- **Contract:** PLAN.md "The same bytes": "One plan per sync compares … a
  read is never made twice" (review R3-02), which `diff_same::confirmed`
  implements and M19 confirms.
- **Problem:** the comment says "Each plan compares again (the CLI's dry
  run, the sync's own plan), under home's queue lease." The sync's own plan
  never compares when it carries a confirmed plan's pairs. A reader tuning
  the budget would double-count the reads.
- **Fix:** "Only one plan per sync compares (the terminal's first dry run,
  or `--yes`'s one plan); the plans after it carry what it found
  (`plan::diff_same`)."

#### EXA-03 (nit): `out.kept.retain(|k| k != p)` can never remove anything

- **Location:** `src/decide/per_file.rs:171`.
- **Reasoning:** a path enters `kept` only on the modified-against-deleted
  row, where one side's entry is `None` (`:150`, `:154`).
  `replaces_dir` needs both sides present: `dir(h) && present_non_dir(l)`
  or the mirror (`:166-167`). The `retain` therefore never runs with `p`
  in `kept`. M05 (the line removed) passes the whole suite, and it is
  equivalent, not a test gap.
- **Fix:** delete the line, or keep it as a
  `debug_assert!(!out.kept.contains(...))` if the invariant is worth
  stating.

#### EXA-04 (minor, pre-existing, rev 22): after answers, only the resolved units of the re-planned dry run are shown before "Apply this plan?"

- **Location:** `src/cli/sync.rs:131-146`.
- **Contract:** brief D5 ("the plan showing deletions before 'Apply this
  plan?'"), and `Plan::digest`'s own reasoning ("what would be lost is what
  the person agreed to lose").
- **Problem:** when the person takes a copy, the CLI makes a second plan
  `p2`, prints only the units the answers name (`answers.takes`), and then
  confirms `p2`'s digest. Any other unit whose deletion set changed between
  the first plan and `p2` is confirmed without being shown. For example, a
  pull of another unit gains deletions because a second leaf synced into
  home while this person was answering questions. Found by reading; not
  reproduced.
- **Why pre-existing:** this flow is rev 22's, unchanged in structure by
  this diff. Rev 25 only makes it run more often (every answered file
  conflict). It is not counted as a new issue.
- **Fix:** when `p2.digest() != p.digest()` for units other than the
  answered ones, render the whole of `p2` (as the blocked branch already
  does) before asking.

## Severity summary

- **Critical:** none.
- **Major:** none.
- **Minor:**
  - EXA-01: `src/decide/per_file.rs:124-125` (test gap).
  - EXA-04 (pre-existing, rev 22): `src/cli/sync.rs:131-146`.
- **Nit:**
  - EXA-02: `src/native/transfer_compare.rs:29-31`.
  - EXA-03: `src/decide/per_file.rs:171`.

**New correctness or safety issues: no.** EXA-01 is a missing test for
behavior that is correct at d5b0276. EXA-04 predates this change.

## Checked and sound

- D2's table and both tree rules, including R0-09.
- Per-side "changed" against each side's own baseline entry.
- Directory mtimes of 0 keep a child's edit from reading as a directory
  change.
- The same-bytes row fires only for `comparable` pairs.
- A carried pair is held only while both entries are exactly as compared,
  through the CLI's second plan, the sync's plan and apply. Same-bytes
  pairs are recorded as compared and come out `unresolved` if either side
  changed since.
- Skipped and answered files are never compared, and the 1 GiB budget is
  in path order with smaller pairs still fitting.
- The leaf's file is checked by manifest entry, open descriptor and path;
  home's served entry must equal its manifest entry; a discard, a refusal
  or a broken connection compares nothing and fails nothing.
- Home admits only a read under a dry run's entry, for the caller's own
  host, through the same policy. Nothing is written.
- Sidecar keying, versioning, write order and pruning; the D4 fallback and
  its reason text.
- Marker record version 2 is accepted by 0.4.15 and refused by a reader
  that knows only version 1.
- `resume per file` comes ahead of the whole-marker rows, after
  quarantine. A rolled-back push holds a per-file unit as a conflict.
- On the CLI side:
  - The question text and options; answers 1, 2, s and host names.
  - End of input sends nothing.
  - Skip sends `skip_files`, the rest of the unit goes, and the run ends
    with the red `<unit>/<path>` list and exit 2.
  - `status` shows unresolved files in red.
  - `--yes` and no terminal block with exit 2, and nothing is written.
  - Every deletion of both halves is listed before "Apply this plan?" even
    without `--verbose`.
  - The digest counts each half's deletions per side.
  - The summary counts each half on its direction's line.
- Local wire 8 carries `skip_files` and `same`, and `status` passes empty
  values.
- Version 0.4.15: `WIRE_VERSION` 5 and `DATA_VERSION` 1 are unchanged;
  `Baseline`, `UnitState` and `Agree` are unchanged; home does not act on
  any changed shape. Mixed 0.4.14/0.4.15 pairs sync, as tested and
  documented.
- No Tokio. Every changed source file is 300 lines or fewer.

## What's done well

- The decision is a pure function over three manifests, and its tests read
  like the table they cover.
- The comparison reuses the pull protocol exactly, so a 0.4.15 leaf needs
  nothing new from home, and a 0.4.14 home degrades to asking instead of
  failing.
- The compare-once, carry-after design (R3-02) means a read that fails
  late cannot change a plan the person already confirmed.
- Carried pairs are held by both full entries, not by path, so a stale
  "same" can never hide a later edit.
- Every fallback has a test aimed at the specific failure: an unreadable
  file, a file changed mid-read, a home-side discard, an older home.
- Splitting files to stay under 300 lines kept each concern in its own
  file (`diff_same`, `transfer_compare`, `select`, `files_record`).
