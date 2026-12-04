# Review R5: bounded re-review of fix round F5 (E2B-01..05, R4-01/02)

Loop run `loose-per-file-20261203`. Review date 2026-12-04.

**New correctness or safety issues: yes.** R5-01 (major, SAFETY), R5-02
(minor, SAFETY, pre-existing shape).

## Summary

F5 fixes E2B-01 at its root. Every leaf pull with a backup now goes
through `Backup::new(d).reused()` (`transfer_run.rs:159`). That is the only
place a leaf builds a backup, so per-file resumes, whole takes and plain
resumed pulls are all covered. A path the reused run already holds gets the
next free `<name>.~N`. Nothing already in the run is ever overwritten. Every
way a keep can fail returns an error before the rename or remove that would
replace the path.

The per-transfer ledger and the same-file check are sound:

- The ledger is shared by the clones of the one `Backup`, so all of a pull's
  workers see the same ledger.
- The lock is held for the whole placement and keep, so two workers cannot
  pick the same free name.
- Same inode means same bytes, so the same-file check can never treat
  different current bytes as already kept.

All 10 mutants I re-applied were killed.

The fix leaves one gap, which I reproduced (**R5-01**). The newer copy goes
into the old run that the marker names. The leaf sweep ages a run by the
`<when>` in its name. So when a resume happens more than 14 days after the
first attempt, the copy it just kept is deleted at the very next sync. The
person's newer edit gets minutes of retention instead of 14 days.

The home verdict is mostly favourable. Each home run belongs to exactly one
transfer. However, one narrow, pre-existing case does silently replace home
bytes that nobody else holds (**R5-02**).

## Scope and Evidence

- **Reviewed:** `3d532008bd23b3dcaf9c9e607dc9ca1781c92f9b..6bdb1b5b1f0fdb55ded924aeb5b964a874f713ad`,
  one commit, `6bdb1b5` "Per-file sync: a reused backup run keeps every
  copy". I worked in a detached worktree at `6bdb1b5` with its own target
  dir. Both were removed afterwards.
- **Uncommitted inputs:** none reviewed. The main checkout's untracked
  `docs/loops/loose-per-file-20261203/{journal,state}.md` are not part of
  the change.
- **Contract:**
  - `docs/loops/loose-per-file-20261203/brief.md`;
  - findings E2B-01..05 (`loose-per-file-exit2-b.md`) and R4-01/02
    (`loose-per-file-r4.md`);
  - the owner's ruling of 2026-12-04: keep the newer copy in the same run
    under a distinct deterministic name, never overwriting; a backup that
    cannot keep the bytes fails the unit loudly; regression tests for the
    per-file and whole-take paths and for a keep that fails; E2B-02/03/05,
    R4-01 and R4-02 fixed; E2B-04 a todo.
- **Independence:** I formed my findings from the diff, the code and the
  ruling before reading `f5-report.md`. The report's claims match what I
  reproduced (gates, mutants MA/MB, M28, M29), with two exceptions:
  - the claim that a home run's second keep is "by construction another
    connection of the same transfer" (R5-02);
  - the sweep note, which covers only the case where the marker is still
    open (R5-01).
- **Read in full:** `backup.rs`, `backup_place.rs`, `backup_copy.rs`,
  `backup_reused_tests.rs`, `apply_files_keeps_tests.rs`, `transfer_run.rs`,
  `receive.rs` (backup hooks), `receive_tree.rs`, `receive_file.rs` (commit),
  `receive_guard.rs`, `serve.rs` (`receive`), `home_data.rs` (admission,
  `push_run_dir`), `home_backup.rs` (`kept`, `open_run`, `record_run`),
  `home_apply.rs` (`begin_push`), `apply_files.rs`, `apply_unit.rs` (Pull
  arm), `apply_backup.rs`, `leaf_sweep.rs`, and the test and doc diffs.

### Commands and results

Worktree `/Users/bsneed/work/.scratch-loose-per-file-20261203/r5-wt`,
`CARGO_TARGET_DIR=…/target-r5`, `/Users/bsneed/.cargo/bin/cargo`:

| Command | Result |
|---|---|
| `cargo fmt --check` | exit 0 |
| `cargo clippy --all-targets -- -D warnings` | exit 0, no warnings |
| `cargo test --all-targets` | exit 0. lib: 977 passed, 0 failed, 1 ignored. A 0-test target. real_binary: 2 passed. |

### Mutants

Each mutant was applied with `perl`, checked as applied with
`git diff --numstat`, and run against the full `cargo test --lib`. It was
then restored with `git checkout`, and I confirmed the tree was clean.

| ID | Mutation | Result (new-code tests that failed) |
|---|---|---|
| M1 | ledger ignored (`backup_place.rs:76`, `if false && led.has(rel)`) | killed: `a_path_this_transfer_kept_is_not_kept_twice` |
| M2 | same-file check removed (`:100`) | killed: `the_very_file_the_run_holds_is_not_copied_again` |
| M3 | `.reused()` removed (`transfer_run.rs:159`) | killed: all 4 `keeps::` end-to-end tests |
| M4 | receiver swallows a failed keep (`receive.rs:174`, `.or(Ok(()))`) | killed: `keeps::a_take_whose_copy_cannot_be_kept_stops_and_leaves_the_leafs_copy`, and `serve::tests::hostile::a_link_kept_in_the_backup_is_not_written_through` |
| M4b | `keep`'s rename failure becomes "remove the path" (`backup.rs:237`) | killed: `reused_tests::a_copy_that_cannot_be_kept_fails_and_leaves_the_path`, `tests::any_other_rename_failure_keeps_nothing_and_says_why` |
| M5 | E2B-05 reverted (`apply_files.rs:202`, `backup: backup.clone()`) | killed: `backups::a_resume_that_takes_nothing_keeps_nothing` |
| M6 | E2B-02: `.expecting(&d.target)` removed | killed: `guards::a_leaf_file_edited_after_the_re_decide_is_not_pulled_over` (and the earlier case-only rename test) |
| M7 | E2B-03: baseline written before the sidecar | killed: `baseline::tests::a_sidecar_that_cannot_be_written_leaves_the_old_pair` |
| M8 | R4-01: `.is_none_or` → `.is_some_and` (`sync_again.rs:55`) | killed: `again::a_unit_new_in_the_re_plan_is_shown_before_the_question` |
| M9 | R4-01: decision-only `differs` | killed: `again::a_pull_whose_deletions_changed_is_shown_again` |

**Noise in these runs, not attributed to any mutant:**

- `limits_tests::a_push_deleting_80k_paths_completes` and
  `a_push_making_90k_directories_completes` failed in the M2–M9 runs. The
  machine's load average was about 35, because other reviewers were
  building at the same time.
- I reran both on the unmutated tree once the load had dropped: both passed
  (7/7 `limits_tests`, 136 s). They also passed in the gate run.
- `bind_real_tests::one_ready_and_one_absent_fail_once_naming_only_the_absent_one`
  failed under M1 and M3. E2B also recorded it as flaky.

### Probes (temporary, review worktree only; removed with it)

`native/backup` level, `Backup` used directly:

| Probe | Result |
|---|---|
| L1 kept by hard link, the rename never happens, then L1 edited **in place** (same inode), then a second keep | No `.~2` is made, and the run's `x` holds the current bytes (`L2 in place`). After the receiver's rename, the run still holds L2. **Sound:** same inode means the current bytes are already in the run. |
| EXDEV fallback (`keep`, and `keep_beside` with the link failing) into a run whose name is held | Copies go to `d/x.~2` and `d/x.~3`. `keep` removes the original; `keep_beside` leaves it. Pass. |
| 8 threads keeping 64 paths under `p/`, where the run holds `p` as a file | One tree `p.~2/` with all 64 entries, no `p.~3`, and the earlier `p` intact. Pass. |
| 255-byte name the run already holds | `could not back up … File name too long (os error 63)`, and the leaf file is untouched. Loud, as the ruling requires. |
| Home own run: `Replace` displaces `x` (H0), a process on home writes `x` = H1, then the push's link commits | **H1 is in no file anywhere** (R5-02). |

`plan` level, end to end:

| Probe | Result |
|---|---|
| Take home's copy, cut at `Agree`. Age the run's `<when>` 20 days, with the marker pointed at it. The leaf re-edits to L2, then the take resumes | `Done`. `both.txt.~2` = L2 and the marker is cleared. Then `leaf::sweep::sweep(now)` → **1 removed; L2 gone** (R5-01). |

### Not verified

- Linux. Everything ran on macOS/APFS.
- Real daemons. All runs were in-process.
- A whole-take resume whose keep fails, end to end. The keep failure is
  covered per file end to end, and at unit level for both `keep` and
  `keep_beside`. The whole take shares the same `transfer_run` pull and
  receiver, so I did not repeat it.

## Resolution table

| ID | Status | Evidence |
|---|---|---|
| E2B-01 | **Fixed**, with a follow-on gap (R5-01) | The only leaf backup site is now `.reused()` (`transfer_run.rs:159`; `serve.rs:63` is home-only). Per-file resume, third take, whole take and failing keep each have end-to-end tests, and M3 fails all 4. Kinds: files and links are kept beside (`directories_and_links_are_kept_beside_too`). Directories are never displaced by the receiver (`receive_tree.rs` uses `remove_dir`/`note_dir` only), so a `keep` of a directory is a unit-test case only. A parent in the way, file or link, moves the tree to `p.~N/` and never follows the link (unit test, plus my threaded probe). Silent no-ops left in reused mode: (a) `led.has(rel)`, a path this transfer already kept (a single diff visits each path once, so in practice this never drops foreign bytes); (b) same inode (bytes already in the run). Every other path keeps or errors. The loud failure is end to end: `Interrupted`, why "could not back up both.txt", leaf L2 intact, the marker still names the run, and the resume then works. |
| E2B-02 | **Fixed** | `a_leaf_file_edited_after_the_re_decide_is_not_pulled_over` kills M6. |
| E2B-03 | **Fixed** | `a_sidecar_that_cannot_be_written_leaves_the_old_pair` kills M7. |
| E2B-04 | **Todo (owner ruling)** | Not implemented. Recorded as a todo in `f5-report.md`. M21 still survives, as expected. |
| E2B-05 | **Fixed** | `Halves.backup = pull_x.backup` (`apply_files.rs:202`). The test asserts `applied[0].backup == None` and no journal ` backup:<run>`. Kills M5. |
| R4-01 | **Fixed** | Probe A and probe B are now tests. They kill M9 and M8 respectively. |
| R4-02 | **Fixed** | `apply_each.rs:89`: the announcement comment sits directly above `let r = match s`. The counters comment stands alone. |

All prior findings are resolved, except E2B-04, which is a todo by ruling.

## New findings

### R5-01: major, SAFETY: a newer copy kept in an old run is swept at the next sync

- **Where (6bdb1b5):**
  - `src/daemon/leaf_sweep.rs:44-48`: a run's age is
    `parse_compact(<when>)`, the time the run was *created*;
  - `src/plan/apply_files.rs:109-113` and `src/plan/apply_backup.rs:16-18`:
    a resume reuses the marker's run, however old it is;
  - `src/native/backup_place.rs:104-107`: the newer copy goes into that run.
- **Requirement:**
  - rev 22: what a resolved pull replaced is kept for `KEEP_DAYS` (14);
  - the question's promise, "`<leaf>`'s is kept in a backup here";
  - the ruling: every kept copy is in a run that a marker or report names.
    E2B-01 was only fixed for as long as that copy survives.
- **Scenario (reproduced: probe in the previous section):**
  1. Day 0: a per-file take of home's `x` is interrupted after the pull.
     The marker names run `resolved/<day0>/work`, which holds L1.
  2. The resume keeps failing, or is not attempted, for 14 or more days.
     For example, the leaf is away from home, or home's `Agree` keeps
     failing. The open marker spares the run from the sweep.
  3. The person edits `x` (L2).
  4. Day 20: they take home's copy again. L2 is kept as `x.~2`, the report
     says it is kept in that run, and the marker is cleared.
  5. The next `sync` starts with the sweep. The run is dated day 0, so it is
     more than 14 days old and no marker names it. It is removed, L2 with
     it. Journal: "removed 1 resolved-pull backups older than 14 days".
- **Pre-existing part:** a resumed rev 22 whole pull already wrote its
  first copies into an old run. F5's fix now depends on this retention for
  every newer copy, so the gap matters here.
- **Fix:** age a run by its newest keep, not by its name.
  - When a reused `Backup` keeps anything, stamp the run, for example by
    touching `<when>/.kept-at`, or by setting the `<when>` directory's
    mtime.
  - The sweep uses `max(parse_compact(name), stamp)`.
  - Turn the probe into a regression test: age the run, resume the take,
    sweep at now and assert 0 removed; then sweep at now + 15 days and
    assert 1 removed.
  - Opening a fresh run on a late resume would also fix it, but it departs
    from the ruling's "same marker-named run". If the owner prefers that,
    it is their call.

### R5-02: minor, SAFETY, pre-existing shape: home's own run silently replaces bytes a home process wrote after a kind change displaced the path

- **Where (6bdb1b5):**
  - `src/native/backup_place.rs:108`: `(false, true) => return Ok(None)`.
    In own-run mode, a held final name is treated as already kept.
  - The path into it: `receive_tree.rs:74` (`replace` displaces `x`) →
    `receive_file.rs:86` (`commit` → `keep_old`) → `backup.rs:174-176`
    (`keep_beside` returns `Ok`) → the rename.
- **Requirement:** the ruling: "'first copy wins, keep nothing' must never
  be a silent no-op. Any path where a backup is promised and the backup
  can't keep the bytes must fail that unit loudly". A push promises that
  home keeps what it replaces.
- **Home invariant: holds.**
  - `begin_push` calls `open_run` on every `BeginPush`, so a resume gets
    `run-(n+1)` (`home_backup.rs:178-188`).
  - A data connection is admitted only while its lease is at the head of
    the queue, with this host's push marker begun.
  - Its run directory is fixed at admission (`home_data.rs:155-158`,
    `:182-194`).
  - `still()` is checked before every frame.
  - No transfer retries within itself (`transfer_run.rs`).
  - So `run-n` is written only by the transfer whose `BeginPush` opened it.
  - A stale connection from an earlier lease is either refused, or writes
    into *its own* earlier run.
  - Two connections of one transfer never replace the same path: each path
    is sent once, and deletes and `Replace` go over `conns[0]`.
- **Where the claim falls short:** the fixer says the second keep is "by
  construction another connection of the same transfer". That is not
  exact. A kind-changing path is displaced by `Replace` and then written
  later by a worker. If a process on home writes the path again in between,
  `commit` finds it there. `keep_beside` sees the run holding `x` (H0),
  keeps nothing, and the rename destroys the home process's bytes.
- **Scenario (reproduced at receiver level, not end to end):**
  1. `Receiver` with `Backup::new(run-1)`: `replace("x", File)`, so the run
     holds H0.
  2. Write `x` = H1.
  3. `symlink(x → elsewhere)`.
  4. H1 is in no file under the unit or the run.
- **Trigger and impact:** narrow. It needs a push that changes a path's
  kind (file↔link, or dir→file), and a home-local writer recreating that
  exact path in the window before the worker commits it. On a large push
  that window can be seconds to minutes. The code is the same as at
  3d53200 (old `keep_beside`: "Kept earlier in this run: that copy is the
  original"), so F5 did not introduce it. F5 did write the opposite claim
  into PLAN and the module doc.
- **Fix (simplest correct):**
  - In `commit` (and `symlink`) on home: if this transfer displaced `rel`
    and something is there again, fail loudly. The message would say the
    path "appeared on home during the push; it was left alone".
  - This needs the displacement recorded where the worker can see it. One
    option is a per-run ledger shared by home's connections of that run,
    keyed by run directory in `Home`, beside `data_slots`. Another is to
    have `Replace` and that path's file go over the same connection.
  - Do **not** suffix `.~N` on home. `home_backup::kept()` reads run names
    as unit paths, as the fixer notes.
  - Add the probe as a regression test.
  - If the owner accepts the residual instead, correct the "by
    construction" sentence in `backup_place.rs` and PLAN rev 22, and record
    the residual as a todo.

### R5-03: nit, not SAFETY: a name within 6 bytes of NAME_MAX can never get a newer copy

- **Where:** `backup_place.rs:121-129` (`free`).
- **Scenario (reproduced):**
  1. A 250–255-byte file name is taken, and the take is interrupted.
  2. The leaf edits the file again.
  3. Every later take of home's copy into that run fails with
     `File name too long`.
- **Impact:** this is the loud failure the ruling requires, and no data is
  lost. But the person can only take the leaf's copy or skip, for as long
  as the marker names that run.
- **Fix (optional):** shorten long names the way `temp_name` does, for
  example a hash-based `<prefix>.~N`. Or state the limit in PLAN. A unit
  test exists only in my probe.

## Checklist Results

1. **Panic & Crash Paths:** no issues found.
   - `comps` comes from `split('/')`, so it is never empty.
   - The ledger lock recovers from poisoning (`into_inner`).
   - There are no casts. `MOST` bounds the probing loop.
2. **Concurrency & Thread Safety:** no issues found.
   - One `Arc<Mutex<Ledger>>` per pull `Backup`, shared by its clones. The
     lock covers placement, `create_dir_all`, link/copy and `kept`.
   - The 8-thread probe gives one `p.~2` tree.
   - The lock is held during I/O: a link, or an EXDEV `copy_whole`. That
     serialises keeps across workers, which is only slow on EXDEV whole
     takes. It is a single lock with no nesting and no network inside, so
     there is no deadlock. This is context, not a finding.
3. **Resource Management:** R5-01 (retention).
   - `copy_whole` cleans up its temp on failure.
   - The ledger grows with the number of paths kept per transfer, and is
     dropped with the transfer.
4. **Error Handling & System Boundaries:** no new issues.
   - Every keep failure says "could not back up <rel> …", and
     distinguishes EXDEV and name exhaustion.
   - R5-03 is loud by design.
5. **Input Validation & Security:** no issues found.
   - A link in the run is never followed: `symlink_metadata` is checked at
     every component, and a non-directory parent moves the tree aside
     (reused) or errors (own run).
   - The hostile-peer test p08 still passes, and M4 shows it guards the
     keep path.
   - No new capabilities or dependencies. The `write_set_native`
     allow-list follows the code that moved.
6. **Semantic Correctness:** R5-01, R5-02.
   - The ledger and same-file semantics are correct, including the
     in-place edit case asked about.
   - Names: real `x.~2` files are skipped, never replaced.
   - `.~N` never appears in home runs, because `reused` is only set at
     `transfer_run.rs:159`, the leaf pull.
   - Nothing reads leaf runs by path.
7. **Architecture & Design:** no issues found.
   - Split into `backup_place`/`backup_copy` under 300 lines.
   - The two modes are documented at the type.
8. **Test Quality:** strong. Every targeted mutant was killed by the
   intended test. Gaps:
   - R5-01's sweep-after-clear case is untested;
   - R5-02 is untested;
   - NAME_MAX is untested;
   - EXDEV in reused mode has no test of its own (it passes in my probe).
9. **Code Organization:** no issues found.

## Severity Summary

- **Critical:** none.
- **Major:** R5-01 (SAFETY): `src/daemon/leaf_sweep.rs:44-48`,
  `src/plan/apply_files.rs:109-113`, `src/plan/apply_backup.rs:16-18`.
- **Minor:** R5-02 (SAFETY, pre-existing shape):
  `src/native/backup_place.rs:108`, `src/native/receive_file.rs:86`.
- **Nit:** R5-03: `src/native/backup_place.rs:121-129`.

New correctness or safety issues: yes

## What's Done Well

- The root cause was fixed in `Backup` itself, not patched at the
  per-file call site. Whole takes, per-file resumes and plain resumed pulls
  get the same guarantee from one line in `transfer_run.rs`.
- `place` checks each path component without following links, which
  replaces `real_parents` and keeps p08's refusal on home.
- The ledger is matched on the exact path only. Choosing exact-path
  matching after the ancestor version broke p08 was the right call.
- Every end-to-end test is distinguishing: M3 fails all four, and the
  failing-keep test asserts the why, the leaf bytes, the marker and a
  working resume.
