# F2 report: R1A-02, the same bytes on both sides (owner decision 2026-12-03)

Base: `bsneed/loose-per-file` at 9bcc871. Every change is uncommitted in the shared checkout, and I made no git writes. I did not touch `docs/loops/**` or `docs/reviews/**`. Mutants were applied in place by a scratch script that backed up each file and restored it afterwards. After the runs, `git diff` showed no mutant text and no `.bak` files were left. The scratch script dir and baseline file are deleted; the shared `target/` is kept.

## Needs the coordinator's or owner's attention: home admission changed

**The owner's decision cannot take effect at a terminal unless home's data-connection admission changes.** Before this change, home served a data connection only under a queue entry taken for a sync (`head_of(lease, host, writes = true)`). That covered pulls too, and `daemon_data_tests` asserted that a pull under a dry run's entry is refused with "writes nothing". The interactive `sync` makes its dry run (`LocalRequest::DryRun`) under a dry-run entry, so the comparison would always be refused there. Every file would still be asked about, which is exactly the noise the decision removes.

What I changed, in `src/daemon/home_data.rs`:
- A **pull** data connection is now admitted under any entry at the head of the queue, a dry run's included. This applies to both the hello check and the per-`Get` check. A pull only reads home.
- A **push** still needs a sync's entry.

This is not a wire change: no new request, frame, `WIRE_VERSION` or `DATA_VERSION`. It is a home policy change, though, and it changed an existing assertion. That assertion now checks that a pull is served under a dry run's entry (a real `Get` answered over the mTLS listener) and that a push is still refused with "writes nothing".

Compatibility with a 0.4.14 home:
- **`--yes`:** the plan runs under a sync's entry, which a 0.4.14 home serves, so the same bytes settle.
- **Interactive `sync` and `sync --dry-run`:** a 0.4.14 home refuses the comparison, so the file is asked about as before.
- **No answer/plan mismatch loop:** a file the person answered or skipped is never compared, so the sync's own plan (whose pull a 0.4.14 home does serve) cannot settle what the person was asked about. This is tested.

If this policy change is not wanted, revert those two lines and the test edit. The feature then works only with `--yes`.

## Design

**Where it runs.** `plan::diff_files::decide` (the per-file dry run, used by both plan and apply):
1. Decide with `decide_files` as before.
2. `plan::diff_same::candidates` picks the open (unanswered) file conflicts that are not in the person's skips (`LeafCtx.skip_files`, new) and are `decide::comparable`: both regular files, equal size, equal mode. It takes them in path order within `COMPARE_BYTES` = 1 GiB per unit decision. A pair past the budget is asked about; smaller ones after it still fit.
3. `Ops::same_bytes` reads home's copy and compares, returning the set of equal paths.
4. Decide again with `decide_files_with(..., &same)`. Its new row, `(true, true) if same.contains(p) && comparable(h, l)`, gives `Row::Nothing` and pushes `(home entry, leaf entry)` into the new `FileOutcome.same`.

Nothing else reads content. Unequal mode or size, links, directories, and any non-conflict row are never read. The unequal-mode test asserts that no data connection opens.

**Which existing requests it uses.** `native/transfer_compare.rs` is a submodule of `transfer`:
- It reuses `Transfer::supervised` (the abort/panic monitor) and `Transfer::connect`, both now `pub(super)`, to open **one** data connection said hello on as `Direction::Pull`.
- Over it, it sends `Get` per `workers::items` item: a batch of small files, or one large file.
- It receives home's `Batch`, or `FileStart`/`Chunk`/`FileEnd`/`FileDiscard`, acks every frame, then sends `Done`. This is exactly the existing pull conversation.

Nothing is written. A large file is compared a chunk at a time against `read_exact` from the leaf's file, so memory stays at one 1 MiB chunk. A batch arrives in its one existing frame (at most 8 MiB).

**When a pair counts as equal** (`Reading`). Every one of these must hold:
- The served entry equals home's manifest entry. This catches "home changed since its manifest"; home's own `FileDiscard`, or omitting a changed small file, means not equal.
- The leaf path's current entry equals the leaf manifest entry when opened. This includes the mode, which the fd check misses.
- After reading, the open descriptor is unchanged (`source::unchanged`), and the path's entry is still the manifest's.
- Exactly `size` bytes were read, then EOF, and every byte agrees.

Any error (refused hello, cut connection, unreadable file, abort) returns what was already proven, never `Err`. The file is then asked about and the sync does not fail.

**How apply stays consistent.**
- `PlannedFiles.same` carries the plan's compared pairs to apply. Apply's `decide` passes them as `carried` and does **not** read again.
- A candidate is held the same only if its current `(home entry, leaf entry)` equals a carried pair exactly (`was.contains(c)`). A pair that is not becomes a file conflict again.
- The decision then differs from the plan's, so `as_planned` fails and the unit stops as "changed since the plan was made", with nothing of it written. This means nothing is ever written on the strength of a stale comparison.
- The digest needs no change: the decision, which the digest covers, lists conflicts, so a pair that settled in one plan and not in another changes the digest.

**Baseline.** `files_record::record` takes the compared pairs. For such a path it records each side's entry **as compared**, not as read after the halves.
- Unchanged since: the record is exact, and the next plan is `unchanged`.
- Changed after the comparison: the recorded entry is not what that side holds, so R0-01's exactness fails, both hashes are `unresolved`, and the change is pushed or pulled next time. This is tested.
- `diff_files::run`'s `settled` check also sees these entries, so a unit whose only both-sides change is the same bytes still applies, writing just the baseline.

**PLAN.md (rev 25).**
- The rev line now names the comparison, the owner decision, and the 0.4.14 caveat.
- The "Same contract everywhere: metadata, not content" exception is noted.
- The Channel bullet gets the admission rule.
- The "two machines making the same edit … is a file conflict" and "Content is never read" sentences are rewritten as "read for that case only (owner decision, 2026-12-03)".
- A table row "both changed, the same bytes → nothing" is added.
- A new **The same bytes** section covers candidates, the transport, the budget, equality checks, fallback, baseline, apply carry, answered/skipped, and the 0.4.14 behaviour.
- A Versions note is added.

## Files changed (line counts after)

New:
- `src/native/transfer_compare.rs` 203
- `src/native/transfer_compare_tests.rs` 256
- `src/native/transfer_compare_home_tests.rs` 68
- `src/plan/diff_same.rs` 72
- `src/plan/diff_same_tests.rs` 75
- `src/plan/apply_files_same_tests.rs` 204
- `src/plan/apply_files_same_fallback_tests.rs` 209
- `src/decide/per_file_same_tests.rs` 75
- `src/daemon/daemon_data_version_tests.rs` 70: the last test moved out of `daemon_data_tests.rs`, which was 331 at HEAD.

Modified:
- **Decision:** `decide/per_file.rs` 213, `decide.rs` 221, `decide/per_file_tests.rs` 290
- **Native:** `native/transfer.rs` 277, `native/transfer_run.rs` 200
- **Plan:** `plan/xfer.rs` 149, `plan/ctx.rs` 35, `plan/mod.rs` 297, `plan/diff_files.rs` 246, `plan/apply_files.rs` 199, `plan/apply_files_finish.rs` 153, `plan/files_record.rs` 133, `plan/files_record_tests.rs` 138, `plan/apply.rs` 245, `plan/apply_files_tests.rs` 165
- **Daemon:** `daemon/home_data.rs` 215, `daemon/daemon_data_tests.rs` 282
- **CLI:** `cli/sync_files_tests.rs` 205
- **`skip_files: &[]` added to `LeafCtx` builders:** `cli/sync_tests.rs` 284, `daemon/leaf.rs` 305, `daemon/leaf_status.rs` 85, `daemon/home_rollback_hold_tests.rs` 255, `plan/apply_tests.rs` 200, `plan/tests.rs` 328, `plan/tests_lease_kill.rs` 96, `plan/tests_more.rs` 296, `plan/tests_unserved_edge.rs` 111
- `docs/PLAN.md`

Two files are over 300, both already over at HEAD and only one line longer here: `daemon/leaf.rs` (304 at HEAD) and `plan/tests.rs` (327 at HEAD, mostly module declarations). I did not split them.

No dependency added, no Tokio, no version change (still 0.4.15).

## Tests (new, and what each asserts)

**`decide::per_file::tests::same`:**
- added or modified on both with the same bytes settles, with `same` holding each side's own entry;
- without a comparison it is still a conflict;
- a named path that is not two comparable files (size, mode, link, directory, a one-side change) is decided as before;
- `comparable`'s truth table.

**`plan::diff_same::tests`:**
- only open, unskipped, comparable conflicts are candidates (answered, skipped, other size, other mode and directory are excluded);
- the byte budget is exact, and smaller files after a skipped one still fit.

**`native::transfer::compare::tests`:**
- the same bytes with other mtimes are found the same, small (batch) and 2 MiB+ (chunks), under a **dry run's** queue entry; a difference in the first or last byte, or other small bytes, is not;
- a side changed since its manifest is not the same (home and leaf, small and large);
- a leaf file changed while it was read, home's copy longer, shorter or other, and a file not the manifest's entry when opened, are each not the same;
- the open file and the path are both checked: a file renamed over the path, the read file changed while an exact copy took its path, and a mode-only change;
- a refused hello, a connection cut partway, and an abort already raised all give an empty set, never an error;
- nothing is written on either side.

**`…::compare::tests::home`:** a scripted home that discards the file partway is not the same, while the same script ending the file is the same.

**`plan::apply::tests::files_tests::same`:**
- The same bytes **added on both**, **modified on both**, and a **large file** each get the same checks:
  - the plan is `per_file([])` with no moves and not blocked;
  - `--yes` gives `Done`;
  - both trees are byte-, mode- and mtime-identical;
  - the sidecar records each side's own entry, with different mtimes and home's equal to home's manifest;
  - the next plan is `unchanged`;
  - then a home-only edit is a whole `Pull` and lands, and the unit is `unchanged` again.
- The same size with other bytes is still a conflict, and `--yes` blocks with nothing written.
- Other modes are a conflict with **0 data connections opened**; the same mode opens exactly 1.
- **Only requests a 0.4.14 home knows** are made in a full `--yes` sync. No `BeginPush` is sent, and exactly 1 data connection is opened, which shows apply did not read again. Home admits it only as a pull, since no push began.

**`…::same::fallback`:**
- Home's read fails (connection cut) or the leaf's copy is unreadable (mode 000): the question is asked and the plan succeeds. Once readable it settles.
- A file changed after its manifest, home side and leaf side: the question is asked.
- An older home refusing the dry run's pull: the person is asked. A take answer plus a skip, re-planned as the CLI does, with the digest sent, is `Done`. The skipped file is still asked about afterwards, and is settled once home serves the comparison.
- The comparison goes stale before apply (home rewrites with other bytes of the same size): `Failed … changed since the plan was made`, the other pull is not written, no markers, and the file is asked next time.
- The leaf edits after the comparison: the baseline is `unresolved`, the next plan pushes `~ new.txt`, and home gets the edit.

**`cli::sync::tests::files::the_same_bytes_on_both_sides_are_never_asked_about`:** at a terminal, exit 0, no "File conflict", exactly one `[y/N]`, and the other file is pulled.

**`daemon::data_tests::the_head_of_the_queue_gets_a_data_connection_and_nobody_else_does`** (changed): a pull under a dry-run entry serves a real `Get` over the mTLS listener; a push under it is refused with "writes nothing".

### Mutants

Each was run against the relevant test filter.

| ID | Mutation | Result |
|---|---|---|
| M1 | no same row (`if false && same.contains…`) | killed by 11, incl. CLI, added/modified/large, older-home |
| M2 | home refuses pull under a dry lease (revert admission) | killed by 8, incl. the native dry-lease test and CLI |
| M3 | `comparable` ignores mode | killed by 4, incl. `files_of_other_modes_are_a_conflict_and_never_read` |
| M4 | `finish` drops the open-descriptor check | killed (`the_open_file_and_the_path_must_both_still_be_the_entry`) |
| M5 | served entry not checked against home's manifest | killed by 2 (home-side changed-since tests) |
| M7 | record ignores compared pairs | killed by 5 |
| M8 | record uses entries read after the halves | killed (`an_edit_after_the_comparison_is_never_lost`) |
| M9 | apply compares again instead of carrying | killed by 2 (`only_requests…` sees 2 connections) |
| M10 | carried matched by path only | killed (`a_comparison_gone_stale_before_apply_writes_nothing`) |
| M11 | skipped files compared | killed by 2 (incl. older-home convergence) |
| M12 | answered files compared | killed by 2 (incl. older-home convergence) |
| M13 | no byte budget | killed |
| M14 | leaf entry not checked at open | killed (mode-only change) |
| M15 | `finish` drops the path check | killed (file renamed over the path) |
| M16 | `feed` without its length bound | **survived**: masked by `finish`'s `read == size` (and the fd size check) |
| M17 | `finish` without `read == size` | **survived**: masked by the EOF check and `feed`'s bound |

M16 and M17 are layered defences: each guards a failure that at least one other check also catches. I left them in and did not add a contrived test.

## Gates (final tree, after the last source edit)

`CARGO_TARGET_DIR=/Users/bsneed/work/.scratch-loose-per-file-20261203/target`, `/Users/bsneed/.cargo/bin/cargo`:
- `fmt --check`: exit 0
- `build`: exit 0
- `clippy --all-targets -- -D warnings`: exit 0
- `test --all-targets`: exit 0. Lib: 945 passed, 0 failed, 1 ignored (baseline at 9bcc871 before my changes: 920 / 1 ignored, so 25 new). Bin: 0. `real_binary`: 2 passed.

The full run took 168 s against a 66 s baseline. Another agent's test binary (`target-r2`) was running at the same time (load average 13 to 18). The new tests themselves run in about 1.5 s for the 11 end-to-end ones.

## Not done, or uncertain

- **Home admission policy change:** see the attention section above. It is needed for the decision to matter at a terminal, but it is home behaviour the brief did not name explicitly.
- No real 0.4.14 binary was run. The older home is simulated by a link that answers `Refused` exactly as 0.4.14 does.
- No real daemons or cross-OS run. Admission was verified over the real mTLS listener in-process (`Daemon::start`).
- The plan output does not say "N files settled by their bytes". Such paths are simply absent from the conflicts. A unit whose only change is those paths applies its baseline only (`settles`) and shows no moves.
- The 1 GiB budget is per unit decision and is repeated per plan: the terminal's dry run, plus the sync's plan. Apply never re-reads. I did not benchmark it at scale.
- M16 and M17 survive as masked layers (above).
