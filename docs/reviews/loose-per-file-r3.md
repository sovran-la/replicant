# R3 code review: the same bytes on both sides (change F2)

Review date 2026-12-04. Loop run `loose-per-file-20261203`, round R3. This
review covers change F2, the owner's ruling on R1A-02.

## Summary

F2 compares the bytes of a would-be file conflict when both sides hold a
regular file of the same size and mode. It reads home's copy over the
existing pull conversation, on one data connection. It compares that copy a
chunk at a time with the leaf's copy and writes nothing. Equal bytes settle
the path: no question, no transfer, and the baseline records each side's own
entry. Apply does not read again. It carries the plan's compared pairs and
holds a pair only while both entries are exactly the ones compared. To make
this work at a terminal, home now admits a pull data connection under a dry
run's queue entry.

The implementation matches the ruling closely. I found no path where two
different files are judged equal, other than the documented
same-size-same-nanosecond blind spot. The home admission change gives a
dry-run lease no read access that the same host's sync lease lacks. There is
no wire or data-version break in either direction. All gates pass.

There are three minor findings. The most important is R3-01. The CLI's
second dry run, after the person answers, does not carry the person's skips.
So a skipped file is compared anyway, against PLAN's "a file the person
answered or skipped is never compared". When that comparison settles the
file, the sync writes nothing and ends `Changed`, the person's answers
included. I reproduced this. R3-02 is related: a comparison that fails in
the sync's own plan blocks the sync without asking. R3-03 is a test gap. The
check that a carried pair still matches this leaf's entry at apply is
untested, and it is the only guard against absorbing a leaf edit into the
baseline.

## Scope and Evidence

- **Reviewed:** commit `3f24dbe58f33c3822cbe8238a95c4494f72496ea`
  ("Per-file sync: the same bytes on both sides are not a conflict"). That
  is the range `9bcc871..3f24dbe` (base `9bcc871`, "Per-file sync: fixes
  from the first code review"). It has 38 files, +1651/−108. Every line
  reference is to `3f24dbe`.
- **Where:** a detached worktree at `3f24dbe` under the scratch root, built
  with its own `CARGO_TARGET_DIR` (`target-r3`). The worktree's
  `git status` was clean before the final gate run.
- **Uncommitted inputs:** none reviewed. The main checkout has untracked
  `docs/loops/loose-per-file-20261203/{journal,state}.md`, which I did not
  read.
- **Contract:**
  - `docs/loops/loose-per-file-20261203/brief.md` (D1-D6, Acceptance);
  - the owner ruling on R1A-02 (Brandon, 2026-12-03), quoted in the review
    request;
  - PLAN.md rev 25: the rev line, the Channel bullet, the "metadata, not
    content" exception, the table row, and the new **The same bytes**
    section.
- **Method:**
  - I read the brief, the ruling and the R1A-02 finding first.
  - I then read the code diff and formed my findings: R3-01 and R3-02 from
    tracing `skip_files` and the digest, and the R3-03 mutant.
  - Only after that did I read the implementer's
    `docs/loops/loose-per-file-20261203/f2-report.md`.
  - I saw the PLAN.md diff before the code, so the design text was not a
    blind input.

### Commands and results (worktree at `3f24dbe`, clean)

| Command | Result |
|---|---|
| `cargo fmt --check` | exit 0 |
| `cargo clippy --all-targets -- -D warnings` | exit 0 |
| `cargo test --all-targets` | exit 0. Lib: 945 passed, 0 failed, 1 ignored. `real_binary`: 2 passed. |

Two other checks:
- Tokio is absent from `Cargo.toml` and `Cargo.lock`. `Cargo.toml` is
  unchanged by F2 (still 0.4.15).
- `WIRE_VERSION` is still 5 (`src/daemon/wire.rs:23`), `DATA_VERSION` 1
  (`src/native/frame.rs:18`), and `LOCAL_WIRE_VERSION` 8.

### Probes and mutants (scratch worktree only, reverted before the final run)

| ID | What | Result |
|---|---|---|
| P1 | The first dry run cannot compare `b.txt` (cut connection). The person takes home's `a.txt` and skips `b.txt`. The CLI re-plans with `resolve` only, as `cli/sync.rs:180` does. Then `sync` runs with the skip and the digest. | The re-plan compares `b.txt` and settles it, so it is gone from the decision. The sync's own plan does not compare it (skipped), so it is a conflict again. Outcome `Changed`, and `a.txt` is not written. **R3-01 reproduced.** |
| P2 | The dry run settles `b.txt`. The sync's own plan runs over a link that cuts the data connection. | Outcome `Blocked { why: ["work: 1 file conflict: b.txt"] }`, nothing written, no question. **R3-02 reproduced.** |
| P3 | The order of requests in a one-unit sync. | Plan `Manifest` (0 data connections), then the comparison (1), then apply's `Manifest`, `Rehash` and so on. No request falls between the plan's comparison and apply's leaf walk, which is why R3-03 has no cheap end-to-end hook. |
| MB | `diff_same.rs:57`: carried pairs matched by home's entry only (`was.iter().any(\|w\| w.0 == c.0)`). | **Survived** the full lib suite. The only failure was `bind_real_tests::one_ready_and_one_absent_fail_once_naming_only_the_absent_one` (`AddrInUse`), the port race R1A already noted. It passed alone on clean code. **R3-03.** |
| MC | `transfer_compare.rs:165-167`: the batch path drops `r.finish()`. | Survived the full lib suite. A masked layer: a change during the read alters the leaf's entry, which apply's exact-entry check refuses (but see R3-03). Not a finding. |

### Not verified

- A real 0.4.14 binary against 0.4.15, in either direction. I reasoned it
  from the code instead (item 2).
- Real daemons over the network, and other operating systems. Every run was
  on macOS.
- How long a 1 GiB comparison holds home's queue at scale. No benchmark.

## Verdicts on the requested items

### 1. Does it implement the ruling exactly?

Yes, with one exception (R3-01).
- **Candidates are only true-conflict candidates, both regular files of
  equal size and mode.** `decide/per_file.rs:80-86` (`comparable`) and
  `plan/diff_same.rs:23-44` take only `out.conflicts` that are unanswered,
  unskipped and `comparable`. Tests:
  - `files_of_other_modes_are_a_conflict_and_never_read` (0 data
    connections);
  - `only_open_unskipped_conflicts_between_comparable_files_are_candidates`;
  - `a_named_path_that_is_not_two_comparable_files_is_decided_as_before`.
- **Nothing else reads content.** True in the code paths. The exception is
  R3-01: a skipped file is read in the CLI's second dry run.
- **Equal bytes mean no question and no transfer.** `per_file.rs:143-148`.
  `settles_by_its_bytes` asserts no moves and trees that are byte-, mode- and
  mtime-identical, at a terminal too
  (`the_same_bytes_on_both_sides_are_never_asked_about`).
- **The baseline records each side's own entry.** `files_record.rs:95-114`.
  The test asserts that the recorded mtimes differ and that home's entry is
  home's manifest. A later one-side change goes over normally, and the test
  shows that too.
- **A read problem falls back to asking.** `transfer_compare.rs:96-131`
  never fails. Tests cover a cut connection, a leaf file at mode 000, a
  change after the manifest on either side, a refused hello, and an older
  home. Two gaps: the fallback is not honored when the read problem happens
  in the sync's own plan (R3-02), and a skip is not carried into the
  resolved dry run (R3-01).
- **The existing data protocol is kept.** No new request, frame or version.
  `only_requests_a_0_4_14_home_knows_are_made` checks the requests.

### 2. Home admission change (`src/daemon/home_data.rs:124-125,147`)

Acceptable. No security finding.
- **No new read access.** The admitted host, unit, root and policy are
  computed exactly as for a sync's pull: `admit_data`, `spec_of`,
  `units::excludes(&spec, …)`, and `Source::path` checks on every requested
  path (`check_rel`, policy excludes, no traversal through non-directories,
  `O_NOFOLLOW`). A dry-run lease is taken by the same authenticated host,
  who could take a sync lease and pull the same bytes. Paths outside the
  host's subscriptions or carve-outs, and excluded paths, stay refused.
  Home keeps no per-leaf quarantine that a pull bypasses: unserved paths
  are a leaf-side decision.
- **Get paths are still bounded per request.** `still()` (now
  `head_of(.., writes=false)` for a pull) runs before every `Get`
  (`serve_pull.rs:25`). Each path goes through `Source::path`.
- **"A dry run writes nothing" still holds.** A pull session has
  `backup: None` and never reaches `push_run_dir`. `serve_pull` only reads,
  and the leaf's comparison opens nothing for writing.
  `nothing_is_written_on_either_side` checks both trees. A push under a dry
  run's entry is still refused with "writes nothing"
  (`daemon_data_tests.rs:86-87`).
- **Queue fairness and lease expiry.** No change to the mechanism. Lease
  expiry mid-comparison fails home's next `still()`, the leaf swallows the
  error, and the files are asked about.

  The practical change is duration. A dry run used to be metadata only. It
  can now hold the head of home's queue while it streams up to 1 GiB per
  unit, and an interactive sync does that twice: the terminal's dry run,
  then the sync's own plan. PLAN states the budget, so this is context, not
  a finding. It is also an argument for R3-02's suggested fix, which reads
  once.
- **Breadth of `writes=false`.** It admits a pull under any entry kind, not
  only `DryRun`: also `Rollback` and the unused `Hold`. A `Rollback` entry's
  host is home's own fleet name (`home_rollback.rs:88-94`), which no pinned
  leaf certificate carries, so no leaf gets anything from it. Context only.
- **A 0.4.14 leaf with a 0.4.15 home:** unchanged. A 0.4.14 leaf never opens
  a data connection under a dry-run entry. Home only accepts more.
- **A 0.4.15 leaf with a 0.4.14 home:** the hello is refused, and the leaf
  treats the refusal as "not compared". The file is asked about at the
  terminal, and `--yes` (a sync's entry) settles it.
- **Not a protocol break in either direction.** `Hello`, the frames and all
  three version constants are unchanged.

### 3. Comparison correctness

No path judges two different files equal, beyond the documented blind spot.
- **Home's side.** The served entry must equal home's manifest entry, or
  `served` returns `None` (`transfer_compare.rs:143-146`). Home omits a small
  file that changed while it was read (`source.rs:107`). It discards a large
  one (`FileDiscard`), and the leaf then drops the open reading (`:192`).
  The scripted-home test covers a discard partway.
- **The leaf's side.**
  - `Reading::open` checks the path's entry (mode included) and then the
    descriptor's size and mtime (`:45-58`).
  - `finish` requires that exactly `size` bytes were read, that the file is
    at EOF, that the descriptor is unchanged, and that the path's entry is
    unchanged (`:75-86`).
  - Tests cover a rename over the path and a changed descriptor with an
    exact copy at the path.
- **Partial reads and EOF.** `feed` bounds reads at `entry.size` and uses
  `read_exact`. A short home copy fails `read == size` and the EOF check. A
  long one fails the bound.
- **Batch versus chunk.**
  - The batch path slices with `bytes.get(at..at+n)`, which is safer than
    the pull receiver's indexing.
  - In the chunk path, a failed `feed` drops the reading, and `FileEnd`
    requires `finish`.
  - Unexpected frames, `Refused` and `Fail` end the comparison with an
    error, which `same_bytes` swallows, keeping only pairs already proven.
- **Abort and cut.** `supervised` shuts the connection on an abort, and a
  panic is caught. Tests cover a refused hello, a cut partway, and an abort
  already raised.
- **Budget.** `COMPARE_BYTES` = 1 GiB per unit decision, in path order, with
  smaller pairs still fitting after one that did not. There is no overflow:
  `budget -= h.size` runs only when `h.size <= budget`.
- **Memory.** One chunk (≤ 1 MiB) or one batch frame (≤ 8 MiB) at a time,
  plus a set of paths.
- **The blind spot.** A same-size rewrite that restores the mtime to the
  nanosecond is invisible, as everywhere else in the design (PLAN "metadata,
  not content").

### 4. Apply consistency

Sound in the code, with one untested guard (R3-03).
- Apply's decide uses `carried` and never reads again. A candidate is held
  the same only if both entries equal a carried pair (`diff_same.rs:56-58`).
  A stale pair becomes a conflict, `as_planned` fails, and the unit is
  `changed since the plan was made`, with nothing of it written. The home
  side is tested
  (`a_comparison_gone_stale_before_apply_writes_nothing`). The leaf side is
  not (R3-03).
- R0-01 exactness holds. `record` records the compared entries, so a side
  that changed after the comparison is not exact, and both hashes become
  `unresolved` (`an_edit_after_the_comparison_is_never_lost`).
- A later one-side change is decided normally (`settles_by_its_bytes`, last
  block).
- The digest needs no change. `Decision::PerFile.conflicts` is in it, so a
  pair settled in one plan and not in the other changes the digest. That
  is correct, and it is also the mechanism behind R3-01 and R3-02.

### 5. The M16/M17 rebuttal

Accepted. I re-derived both:
- **M17** (no `read == size` in `finish`). If the leaf's file still has
  `size` bytes (the descriptor check), then `read < size` means the next
  read returns a byte, so the EOF check fails. `read > size` is impossible
  under `feed`'s bound.
- **M16** (no bound in `feed`). Reading past `size` succeeds only if the
  leaf's file grew, and then the descriptor check fails. Otherwise
  `read == size` fails.

Each mutant is equivalent on its own, so neither is a test gap. My MC (the
batch path without `finish`) is the same kind of layer. It is masked
downstream by apply's exact-entry check, but that check's leaf half is
itself untested (R3-03).

### 6. Tests and file sizes

The ruling's bullets each have a test, including the fallback: a cut
connection, an unreadable leaf file, a change after the manifest on either
side, and a refused hello against an older home. Two gaps:
- The resolved-dry-run path. The older-home test re-plans as the CLI does,
  but over a home that refuses every comparison, so it cannot see that skips
  are not carried (R3-01). The f2 report's claim "a file the person answered
  or skipped is never compared … This is tested" overstates what that test
  shows.
- The leaf half of the carried-pair check (R3-03).

File sizes: every new or changed file is at most 300 lines, except
`src/daemon/leaf.rs` (305) and `src/plan/tests.rs` (328). Both were over at
HEAD (304 and 327) and grew by one line (R3-04).

## Checklist Results

### 1. Panic & Crash Paths
No issues found.
- **Scope:** `transfer_compare.rs`, `diff_same.rs`, `per_file.rs`'s new row,
  `files_record.rs`'s new arm.
- **Checked:**
  - batch slicing uses `.get`;
  - `e.size as usize` from home sits inside a `catch_unwind`'d body (and
    mirrors the existing receiver);
  - `budget -= h.size` is guarded;
  - `binary_search_by` over `same` relies on path order, which
    `decide_files_with` produces (BTreeSet iteration).

### 2. Concurrency & Thread Safety
No issues found.
- **Lease checks:** one connection, run under `supervised`, and home
  re-checks the lease per `Get`.
- **Slots:** keyed by (lease, rel), and released by `Slot`'s `Drop` on every
  path.
- **TOCTOU** on both sides is covered in item 3. Across plan and apply, see
  R3-03.

### 3. Resource Management
No issues found.
- **Memory:** bounded per chunk or batch.
- **Files:** leaf files are opened read-only, once per pair, and dropped at
  `finish` or on replacement.
- **Connection:** closed by scope exit. On error the watch closers shut it.

### 4. Error Handling & System Boundaries
R3-02. Otherwise, errors are swallowed by design (`let _ =` at
`transfer_compare.rs:115`): the ruling makes a failed comparison "not
compared". That is the correct fallback, and the swallowed error is never
mistaken for "same".

### 5. Input Validation & Security
No issues found. See item 2: every path goes through `Source::path`, and the
policy is unchanged. No new capabilities: no subprocess, environment read or
new filesystem write. No new dependencies.

### 6. Semantic Correctness
R3-01 and R3-02. The new table row, the record arm and the carried check
assert true things. A path is "same" only when both entries match the bytes
compared.

### 7. Architecture & Design
No issues found.
- Placing the comparison in `native::transfer` and reusing `connect` and
  `supervised` is the right owner.
- `diff_same` keeps the candidate policy out of `per_file`.
- `decide_files_with` keeps `decide_files`'s signature for existing callers.

A tradeoff, as context: running `decide_files` twice when anything compares
equal costs a second pass over the unit's paths, which is cheap next to the
manifest walk.

### 8. Test Quality
R3-03. The tests are otherwise strong and specific:
- the same bytes added, modified and large;
- other sizes, modes, links and directories never read (counted
  connections);
- the stale comparison at apply;
- the R0-01 exactness edit;
- an older home, at the request level.

R3-01 went undetected because the older-home test cannot observe it.

### 9. Code Organization
R3-04 (nit). New files are small and focused. The `daemon_data_tests.rs`
split moves one test out verbatim.

## Findings

### R3-01: minor. A skipped file is compared in the CLI's resolved dry run, and a settle there turns the sync into `Changed`

- **Where:**
  - `src/cli/sync.rs:180-184` (`LocalRequest::DryRun` carries `resolve`,
    not the skips);
  - `src/daemon/leaf.rs:163` (`skip_files: &[]` for every dry run);
  - `src/plan/diff_same.rs:64-68` reads the skips from the context.
- **Contract:** PLAN rev 25, The same bytes: "A file the person answered or
  skipped is never compared, so the plan a sync makes again is the one the
  person answered." The ruling: a read problem asks "rather than failing the
  sync".
- **Scenario (reproduced, P1):**
  1. The terminal's first dry run cannot compare `b.txt`: a transient read
     error, a cut connection, or a pair past the 1 GiB budget.
  2. It is asked about. The person takes a copy of another file and skips
     `b.txt`.
  3. Because something was taken, the CLI plans again with `resolve` only,
     so `b.txt` is compared now. Its bytes are equal, so it settles and
     drops out of the confirmed plan's conflicts and digest.
  4. The sync's own plan has `skip_files = [b.txt]`, so it does not compare
     `b.txt`, and `b.txt` is an open conflict again. The digest differs.
  5. Outcome `Changed`: nothing is written, including the person's take of
     the other file. The run lists `b.txt` as skipped.

  The budget variant needs no I/O fault. Taking a compared conflict frees
  budget, so the resolved dry run compares a pair the first one passed over.
  The rerun is self-healing (the next first dry run compares it), but the
  person's answers for this run are lost and they are asked again.
- **Fix:**
  - Add the skips to `LocalRequest::DryRun`, as an additive field with
    `#[serde(default)]`. The local wire is one install, so this needs no
    version bump.
  - Pass `answers.skip_files` from `cli/sync.rs:180`, and set
    `skip_files` from the request in `daemon/leaf.rs`.
  - Test it at the CLI or plan level: a first dry run that cannot compare,
    a take plus a skip, then a resolved re-plan over a home that does
    compare. The sync must be `Done`, with the take applied and the skip
    still open.

### R3-02: minor. A comparison that fails in the sync's own plan blocks the sync without asking

- **Where:** `src/plan/diff_files.rs:177`, via `diff_same::same(.., None)`
  on every plan. `src/plan/apply_gate.rs` blocks on open file conflicts
  before it checks the digest.
- **Contract:** the ruling: "If the bytes can't be read during the dry run
  …, fall back to asking that file's question rather than failing the sync."
  PLAN: "the sync never fails for it".
- **Scenario (reproduced, P2):**
  1. The terminal's dry run settles `b.txt`. The person confirms the plan,
     without being asked about `b.txt`.
  2. The sync's own plan compares again (PLAN: "every plan compares again").
     This time the read fails: a transient network cut, an I/O error, or the
     lease or connection limit.
  3. `b.txt` is now an unanswered file conflict, so the whole sync is
     `Blocked { "work: 1 file conflict: b.txt" }`. Nothing is written and no
     question is asked.

  The trigger is narrow: a failure within seconds of a successful
  comparison. The impact is a failed run that heals on rerun, with no data
  risk.
- **Fix:** the simplest is to state in PLAN's **The same bytes** that a
  comparison failing in the sync's own plan blocks that run (rerun asks), so
  the documented contract matches. A better one, which also halves the
  queue time in item 2:
  - Let the CLI send the confirmed dry run's settled pairs with the sync,
    on the local wire.
  - Let the sync's own plan hold a pair settled when both entries are still
    exactly those, as apply already does with `carried`, instead of reading
    again.

  Either is the owner's call. The second widens the local request.

### R3-03: minor (a test gap on a data-loss guard). The leaf half of the carried-pair check is untested

- **Where:** `src/plan/diff_same.rs:54-59`, `was.contains(c)`, which compares
  both entries of the pair.
- **Contract:** PLAN, The same bytes: "apply holds a pair the same only while
  both entries are exactly the ones compared". The brief's D5 requires that
  every guarantee holds per file and be tested.
- **Scenario (mutant MB, not reproduced end to end):**
  - Replace the check with a home-entry-only match, and the full suite
    passes.
  - Under that mutant, suppose this leaf rewrites the file between the
    sync's plan and its apply, to other bytes of the same size: an editor
    saving while earlier units transfer. The pair is still held the same,
    and `record` records the leaf's new entry as compared. The record is
    exact, so the baseline calls the leaf's edit synced.
  - That edit is never pushed, and home's next change to the file pulls
    over it: data loss.

  The code is correct today. Nothing pins it.
  `a_comparison_gone_stale_before_apply_writes_nothing` changes only home's
  copy. `an_edit_after_the_comparison_is_never_lost` edits the leaf after
  apply's leaf walk (P3 shows no hook point in between), so it exercises
  R0-01, not this check.
- **Fix:** split the carried branch into a pure function, for example
  `held(cands, was) -> BTreeSet<String>`, and unit-test it:
  - a pair whose leaf entry differs (mtime only, and size-preserving
    content) is not held;
  - one whose home entry differs is not held;
  - an exact pair is held.

  Optionally add an end-to-end test with two units, where a hook on the
  first unit's transfer edits `work`'s leaf file before `work` applies. It
  should end `changed since the plan was made`, with the edit intact.

### R3-04: nit. Two files over the ~300-line limit grew

- **Where:** `src/daemon/leaf.rs` (305, was 304) and `src/plan/tests.rs`
  (328, was 327). Each gained one `skip_files: &[]` line.
- **Contract:** the brief, Acceptance: "Files stay under about 300 lines;
  split them where needed."
- **Impact:** both were already over at `9bcc871`. F2 adds one line each.
- **Fix:** split each in a follow-up. `leaf.rs`'s request dispatch and
  `plan/tests.rs`'s module declarations are the obvious seams. If R3-01's fix
  touches `leaf.rs`, split it then.

## Severity Summary

- **Critical:** none.
- **Major:** none.
- **Minor:**
  - R3-01: `src/cli/sync.rs:180`, `src/daemon/leaf.rs:163`,
    `src/plan/diff_same.rs:64`;
  - R3-02: `src/plan/diff_files.rs:177`, `src/plan/apply_gate.rs`;
  - R3-03: `src/plan/diff_same.rs:54-59`.
- **Nit:**
  - R3-04: `src/daemon/leaf.rs`, `src/plan/tests.rs`.

## What's Done Well

- **Fails safe everywhere.** A comparison only ever adds "same". Every error
  leaves the pair a conflict, and `same_bytes` cannot return `Err`. The
  pattern is simple and hard to get wrong.
- **Checks on both sides.** The leaf's file is checked by path and by
  descriptor, at open and after the read. That closes the rename-over and
  swap-back races, and both have tests that build those exact races.
- **No new protocol.** The comparison reuses the existing pull. There is a
  test that asserts the request names a 0.4.14 home knows, and the connection
  count proves apply does not read again.
- **Never writes on a stale comparison.** Apply carries the compared pairs
  instead of reading again, and refuses the unit when a pair goes stale.
- **Honest report.** The implementer flagged the home admission change for
  the coordinator instead of slipping it in, and documented it in PLAN's
  Channel bullet and in the Versions note.
