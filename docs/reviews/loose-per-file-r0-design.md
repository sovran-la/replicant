# R0 design review: loose units per file (rev 25)

Review date 2026-12-03. Loop run `loose-per-file-20261203`, round R0 (design,
before implementation).

## Summary

The design moves a loose unit that both sides changed from one whole-unit
conflict to a per-path three-way decision. It moves the unit in two halves
(push, then pull) under both markers and records both manifests in a sidecar
keyed to the baseline. The core table is right. It implements D2, and no row
deletes a path whose side changed it, because a deletion only ever goes onto
a side whose entry still equals its own baseline entry. Sidecar ordering, the
D4 fallback and the version call (0.4.15) hold up. The design has one
critical problem in how the new baseline is put together. Its hashes come
from step 5's rehash, but the sidecar records each sent path "as it was
sent". When a source edits a sent path before the rehash, the hash hides that
edit from the fast path, and a later whole pull silently overwrites it
(R0-01). There are also five major issues. The receiver's kept directories
are unhandled (R0-02). An outline gap turns a resume into a conflict (R0-03).
The always-taken home marker fences nested repos and clutters rollback
(R0-04). `Settle.changes` is ambiguous in a way that can make a rollback
delete pull sources on home (R0-05). And `status` loses "skip is not neutral"
(R0-06).

## Scope and Evidence

- **Source state:** branch `bsneed/loose-per-file` at
  `6ef41d0881397a4b6235f8f0996e97654ffc3265`. This is a snapshot design review,
  not a code diff. Inputs reviewed:
  - the uncommitted `git diff docs/PLAN.md`: the rev 25 line, "Loose units per
    file (rev 25)" (PLAN.md:605-789 in the working copy), and the touched
    paragraphs at 205-210, 258-262, 274-279, 558-603, 823-828, 873-877 and
    942-948;
  - the untracked `docs/loops/loose-per-file-20261203/`: `brief.md` (the
    contract) and `w1-design-notes.md` (the outline). `state.md` and
    `journal.md` were listed but not relied on.
- **Method:** I read the brief and the existing code first and wrote down my
  own list of hard problems before reading the design. That list covered:
  - consistency between the sidecar and the hash;
  - when the baseline is written across two directions;
  - the baseline entries of a skipped path;
  - backfill of D4 sidecars;
  - directory and kind-change hierarchy;
  - `status` without manifests;
  - wire shapes of the new Decision and Marker types.

  I then compared the design against that list.
- **Code read:** `decide.rs`, `decide/{resolve,rollback}.rs`, `baseline.rs`,
  `record.rs`, `marker.rs`, `state.rs`, `repos.rs`, `units.rs`,
  `units/snapshot.rs`, `exclude.rs` (BUILTIN), `plan/{mod,types,decide_all,diff,
  dirty,xfer,report,open}.rs`, `plan/apply{,_unit,_each,_after,_step,_gate}.rs`,
  `native.rs`, `native/{manifest,diff,transfer,transfer_run,receive_guard}.rs`,
  `daemon/{home_apply,home_backup,home_rollback,home_rollback_undo,wire,
  wire_local,wire_views,fleet}.rs`, and `cli/sync_conflicts.rs`.
- **Commands:** `git rev-parse`, `git status`, `git diff docs/PLAN.md`, and
  greps for `deny_unknown_fields`, `leaf_baselines(`, BUILTIN excludes and
  temp handling. I did not build or test anything. No code exists yet, and
  every finding comes from inspecting the code and the design, not from
  reproducing a failure.
- **Not applicable:** test quality (no tests yet). I judged the test outline
  only against the findings.

## Checklist Results

### 1. Panic and crash paths
Not applicable: there is no code yet. Note for the build: when the sidecar
is decoded, anything other than "usable" must not panic. The design already
says a missing, unreadable, other-version or other-baseline sidecar is a
whole-unit fallback, never an error.

### 2. Concurrency and thread safety
No issues. The queue lease still serializes home, and apply stays
sequential per unit. R0-04 covers the change in how markers fence other
leaves.

### 3. Resource management
No issues. The sidecar is about 75k entries, stored as common entries plus
each side's own. It is read only for both-changed units and pruned after
each write. A dropped baseline takes its sidecar with it.

### 4. Error handling and system boundaries
R0-05, R0-07.

### 5. Input validation and security
No new trust boundary. The halves are built from the target's own manifest,
plus a selection of the source's entries. `record_run` already refuses
change paths outside the unit (home_backup.rs:218-226). No new capabilities
or dependencies.

### 6. Semantic correctness
R0-01, R0-02, R0-03, R0-06, R0-08, R0-09, R0-10, R0-11.

### 7. Architecture and design
R0-04, R0-12.

### 8. Test quality
Not applicable yet. The AC map in w1-design-notes.md is thorough, but it is
missing tests for R0-01, R0-02, R0-03, R0-05 and R0-07. The fix for each
finding below names the test it needs.

### 9. Code organization
No issues. The planned splits keep files under about 300 lines.

## Findings

### R0-01 — critical — baseline hash and sidecar entries disagree for a path edited after it was sent; a later whole pull overwrites the edit
- **Hinges on:** PLAN.md:742-748 ("where a half sent the path, the entry it
  was sent as… Its hashes are the ones step 5 took, unless a path was left
  that way") and step 5 at PLAN.md:728. Also the fast path at
  decide.rs:256-271: a side whose hash equals its baseline is "same", and
  `(true,false)` is a whole Pull.
- **Failure scenario:**
  1. A per-file sync's push half sends `work/notes.md` (v1).
  2. Before step 5, the editor autosaves v2 on the leaf. Step 5's leaf hash
     includes v2, and the sidecar records v1 as sent.
  3. Verify passes, because home holds what was sent, and the baseline
     stores the post-edit hash.
  4. Later, only home changes `notes.md` (an agent on home, or another
     leaf's push).
  5. The leaf's next sync sees leaf hash equal to its baseline ("same") and
     home changed, so it runs a whole `Pull`. That overwrites v2 on the leaf
     with no backup, because a plain pull keeps none.

  The design's claim (and open point 2 in the notes) that such a path
  "reads as changed and goes over next time" is true only on the per-file
  path, which the fast path never reaches here. The same thing happens on a
  pull half's target if it is edited between landing and the rehash. Today's
  whole push avoids this by keeping the source's plan-time hash
  (apply_after.rs:42/56, "a change since is then still a change").
- **Fix:** a side's baseline hash may be the step-5 hash only if every entry
  recorded for that side equals what step 5's manifest of that side shows.
  Otherwise that side is `unresolved`, and in practice both sides are, as
  for a skipped conflict. This covers "sent then changed" and every other
  divergence with one rule. Recomputing the hash from the recorded entries
  is an alternative, but only if it is shown to match `state::loose` over
  discovery exactly (seconds from the nanosecond mtime, link modes, the
  excluded temps). The rule above is simpler.
- **Test:** edit a pushed file between its send and step 5, using the faulty
  fixture's hook. Then change that file on home only. The next sync must
  decide it as a file conflict, not pull over it.

### R0-02 — major — receiver-kept directories are not handled; a unit wedges or churns forever
- **Hinges on:** transfers already tolerate a directory the receiver keeps
  because it still holds content the unit excludes (`ChangeList::only_kept_dirs`
  at diff.rs:58-63, `verify` at transfer.rs:196-210, `kept` at
  transfer_run.rs:124-131). Step 5 at PLAN.md:728-731 says "every path a half
  wrote must now be what it sent, or the unit fails", and the tree rule at
  PLAN.md:657 deletes a directory when nothing in the *manifests* stays
  under it.
- **Failure scenario:**
  1. The leaf runs `rm -rf work/foo/`. Home's `work/foo/` also holds an
     excluded `node_modules/`, `target/` or `.DS_Store`, or a nested repo,
     which the union keeps out of the loose walk.
  2. Home also changed something else in `work`, so the unit goes per file.
  3. The push half deletes `work/foo/*`. The receiver keeps `work/foo/`.
  4. Step 5 re-decides against the old baseline. The leaf deleted `work/foo/`
     and home's copy is unchanged, so the step says "delete again" and does
     not match what was sent. The unit fails with both markers kept.
  5. The resume plans the same thing, so it fails on every sync.

  If step 5 tolerated the directory instead, the recorded "sent as" (absent)
  would never match home and the unit would stay `unresolved` forever. With
  a nested repo under the directory, the same sync's repo deletion never
  runs either, because the loose unit sorts first and stops the sync.
- **Fix:** carry the receiver's `kept` list out of each half. Count a kept
  directory as done. Record that side's actual entry for it (present on
  home, absent on the leaf), so the next sync reads both sides as "same".
  Apply the same rule to the pull half on the leaf.
- **Test:** a deleted directory that holds an excluded file on the other
  side, in both directions, settles in one sync, and the next plan is
  "unchanged".

### R0-03 — major — a per-file resume whose hashes already equal the new baseline is misread as a whole conflict
- **Hinges on:** w1-design-notes.md:92 ("load sidecars only for loose units
  whose hashes both changed") together with the row at notes:74-77 ("per-file
  marker without a usable sidecar → resolvable whole conflict"). Brief D5:
  "an interrupted sync must resume without being misread as a conflict."
- **Failure scenario:**
  1. Step 6 writes the sidecar and the leaf's baseline.
  2. `Settle` fails: home becomes unreachable or the lease is lost. That is
     `Outcome::Failed` with both markers kept.
  3. On the next plan, both hashes equal the new baseline, so the sidecar is
     never loaded. The per-file marker therefore has no "usable sidecar",
     and the unit becomes a whole conflict.
  4. A person is asked to take one side whole of a unit that is in fact
     settled, and `--yes` (agent hooks) blocks with exit 2 until a human
     answers.
- **Fix:** also load the sidecar whenever a per-file marker of this host is
  open on the unit.
- **Test:** fail `Settle` after the baseline is written. The next sync must
  plan `resume per file`, move nothing, and clear both markers.

### R0-04 — major — "BeginPush always" fences every nested repo for other leaves, and empty pushes clutter rollback
- **Hinges on:** PLAN.md:718-721 (BeginPush "always, even with nothing to
  push"), notes open point 1. `Marker::covers` matches ancestors and
  descendants (marker.rs:68-70). Another host's covering marker quarantines
  every unit under it (decide_all.rs:35-39), and `begin_push` refuses
  likewise (home_apply.rs:199-206). Rollback refuses an earlier push while a
  later push of the same unit is not rolled back (home_rollback.rs, the
  "later" check).
- **Failure scenario:**
  - **Fencing.** A laptop's per-file sync of `work` dies during a pull-only
    half. Today an interrupted pull is private to the leaf. Under rev 25,
    home's marker over `work` quarantines every repo unit under `~/work`
    for every other leaf and agent, both pulls and pushes, until the laptop
    comes back. The notes weigh only the narrow "a resume asks about a file
    another leaf pushed" case, not this blast radius.
  - **Rollback.** Each pull-only per-file sync leaves an empty `Push` record.
    To roll back an earlier real push of `work`, each of those empty pushes
    must be rolled back first, and each rollback then holds the unit for
    that host until `--accept-rollback`.
- **Fix:** take home's marker and run only when the push half is non-empty,
  or when this host already has a push marker there. Without the fence a
  resume stays safe: per-file re-decision against the baseline reads a path
  another leaf changed meanwhile as "home changed". At worst that path is
  pulled, asked about, or (pulled earlier, then deleted on home) brought
  back by the modified-versus-deleted row. All of that is shown in the plan.
  If the owner prefers the fence, PLAN must say that it quarantines nested
  repos, and rollback's "later push" check must ignore pushes with no
  changes.

### R0-05 — major — `Settle.changes` must carry only the push half, or a rollback deletes pull sources on home
- **Hinges on:** PLAN.md:733-734 ("Settle (home records the push run…
  and journals both halves)"). `record_run` stores `changes` as the run's
  changes (home_backup.rs:241). Rollback treats every `+ path` in a run's
  changes as created by the push and deletes it (home_rollback_undo.rs:60-63).
- **Failure scenario:** in the 2026-12-03 case, the pull half's
  `+ personal/slab-adb.sh` lands in the push run's changes. `replicant
  rollback <that push>` then deletes `slab-adb.sh` from home, a file the push
  never wrote. It is recoverable only by hand from `<push>/rollback/`.
- **Fix:** `changes` is the push half's change list only. The pull half goes
  in `detail` text alone.
- **Test:** roll back a two-direction push. The pull half's sources on home
  must be untouched.

### R0-06 — major — `status` can no longer show a skipped file conflict in red ("Skip is not neutral")
- **Hinges on:** PLAN.md:816-821 ("`status` shows it in red"), brief D3 ("as
  in rev 22, 'Skip is not neutral'"), PLAN.md:611 (`status` shows `per
  file`), and `unresolved` at PLAN.md:746-748, which is also set for live
  edits.
- **Failure scenario:**
  1. A file conflict is skipped.
  2. Before rev 25, `status` showed the whole unit as a red conflict.
  3. Now it shows a neutral `per file`, because `status` takes no queue
     entry and cannot fetch home's manifest. `unresolved` cannot tell a
     skip apart from an edit that happened during the sync, so it cannot be
     made red without false alarms either.

  The skip stays visible only at the end of the run that skipped it.
- **Fix:** record the skipped paths in the sidecar, which is leaf-local and
  readable by `status` without home. `status` shows "N files unresolved" in
  red for them, and leaves `per file` neutral otherwise.

### R0-07 — minor — a failed pull half leaves the completed push run unreported
- **Hinges on:** PLAN.md:738-739 (`Interrupted` journals "the half that
  failed"). `Interrupted` records the run only for `Push` (home_apply.rs:162-166).
  Rollback lists unreported runs and cannot delete what they created
  (home_rollback_undo.rs:79-81).
- **Failure scenario:** the push half finishes and the pull half fails. The
  push's run 1 is never reported. Its replaced files are restorable, but
  rollback leaves every file the push half created on home.
- **Fix:** when the pull half fails, first send `Interrupted { direction:
  Push, changes: <push half> }`, which records the run as unfinished, and
  then the pull's `Interrupted`. No wire change is needed.

### R0-08 — minor — `unresolved` must be encoded as `Present("unresolved")`
- **Hinges on:** "the `Baseline` record does not change". `Agree` carries
  the `Baseline` (wire.rs:112-119), and `UnitState` is a plain enum
  (state.rs:46-53).
- **Failure scenario:** if `unresolved` becomes a new `UnitState` variant, a
  0.4.14 home fails to deserialize `Agree`, so a per-file sync fails at its
  last step against an old home. A downgraded leaf's `Store::all` also
  fails on every plan, not only that unit.
- **Fix:** specify `UnitState::Present("unresolved")`. It cannot collide
  with a 64-hex hash or `notrepo-…`.
- **Test:** add a golden test that an `Agree` carrying it parses with the
  0.4.14 types.

### R0-09 — minor — the kind-change tree rule asks about cases D2 settles
- **Hinges on:** PLAN.md:660-662 ("a path that changed kind on one side
  while anything under it changed on the other is one file conflict"),
  against brief D2 (only true conflicts are asked).
- **Failure scenario:** the leaf turns directory `d/` into file `d`, which
  removes all of `d/*`. Home deleted `d/x` and nothing else under `d`. Per
  path, `d/x` is gone on both sides, so nothing to do, and `d` is changed
  on the leaf only, so it goes over. The rule still asks a question.
- **Fix:** do not count paths gone on both sides as "changed under it".
  Only additions or modifications on the other side make it a conflict.

### R0-10 — nit — the sidecar's "common" entries must mean exactly equal
- **Hinges on:** PLAN.md:618 ("the entries both sides agree on once"), and
  "changed" compares the whole entry (PLAN.md:642-645).
- **Failure scenario:** if "agree" uses the transfer's `same`, which ignores
  a link's mode, macOS and Linux symlinks are stored once. Decoding then
  gives one side the other side's link mode, and every symlink reads as
  changed on that side.
- **Fix:** common means all fields equal.
- **Test:** an encode/decode round-trip test with differing link modes.

### R0-11 — nit — key the per-file resume on the leaf's `per_file` marker
- **Hinges on:** PLAN.md:754-755 ("this host's marker on it, here or on
  home, makes it `resume per file`") against notes:74-75.
- **Fix:** say that only the leaf's `per_file` marker starts a per-file
  resume. A home push marker on its own (a whole push, including one left by
  0.4.14 before the upgrade) resumes whole, as today.

### R0-12 — nit — a 0.4.14 refusal of a v2 marker stops the whole leaf
- **Hinges on:** PLAN.md:786-788. `plan::run` reads
  `marker::store(..).all()?` (plan/mod.rs:211), and the record version check
  is in record.rs:86-92.
- **Fix:** state that on a downgrade every `status` and `sync` on that leaf
  fails until 0.4.15 is reinstalled and the unit resumed. That is fine as
  fail-closed behavior, but it is not specific to the one unit.

## Checked and found sound
- **D2 table.** Every row matches D2: one side changed goes over; both
  deleted, or both ending identical, is nothing; modified versus deleted
  keeps the modified copy; added or changed differently on both is a
  conflict. A deletion or overwrite only ever lands on a side whose entry
  equals its own baseline entry, so no row destroys a change. That is
  subject to the metadata blind spot the hash already has (a same-size
  rewrite with an identical timestamp, or `cp -p`). Rows for directories
  deleted under a kept child, and for absent baseline entries, are
  consistent.
- **"Same" across sides.** Own-side comparison against its own entry
  absorbs filesystems that round mtimes and link modes an OS does not keep.
  Cross-side `same` assumes nanosecond mtimes are carried, which `verify`
  already assumes. Both machines making the same edit independently
  differing in mtime is a conflict, never a silent pick, as designed. The
  fast path is gated on both hashes changed and the two hashes differing;
  an empty side stays a whole conflict (F4).
- **Sidecar crash safety.** The order is new name, then baseline, then
  prune. The sidecar is authenticated by rel, `at` and both states, so a
  crash at any point leaves the old pair or the new pair. The `Agree` then
  leaf-baseline order is safe under resume. Same-second, same-state
  rewrites produce identical baseline records, so they cannot mismatch. D4
  falls back only until a baseline is written, and every loose baseline
  writer records a sidecar.
- **Halves.** The desired target is the target's own manifest plus the
  selection, so nothing outside the selection is deleted. Paths excluded by
  both walks (nested repos, root excludes) are never listed, which keeps
  guardrail 1 and F5 intact. Guardrails 4, 5 and 6 apply per half. The
  digest includes per-side deletes. Deletions are shown before "Apply this
  plan?". Both halves are re-diffed before any write. A push half with
  nothing to do opens no data connection (transfer_run.rs:77).
- **Backups.** Leaving automatic pulls without a backup matches the plain
  pull rule: the leaf's entry equals its baseline. Take-home paths alone go
  to `backup/resolved`, and the push half uses home's normal push backup.
- **Resume.** Temporary-file-then-rename keeps target files whole, and
  temporaries are excluded from both walks (`.replicant-tmp-*` in BUILTIN).
  A path that already moved reads as "both changed, the same now". A path
  deleted on one side only is either still pending or gone on both. An
  empty side becomes a conflict. Rolled-back pushes hold the unit. The
  unserved rows are unchanged.
- **Version 0.4.15.** No `deny_unknown_fields` on wire or record types, so
  0.4.14 ignores `Marker.per_file`. Data frames take lists of any length.
  `Report` failures are best effort (plan/report.rs prints and goes on),
  with the same precedent as 0.4.12. A leaf's v2 marker embedded in home's
  `Contact` record is not version-checked. Local wire 8 is
  same-machine. Mixed home and leaf versions sync, given R0-08.
- **Scope (D6).** Nothing out of scope was added, and the brief was not
  narrowed.

## Severity Summary
- **Critical:** R0-01 (PLAN.md:742-748, 728).
- **Major:**
  - R0-02 (PLAN.md:657, 728-731);
  - R0-03 (w1-design-notes.md:92, 74-77);
  - R0-04 (PLAN.md:718-721);
  - R0-05 (PLAN.md:733-734);
  - R0-06 (PLAN.md:611, 746-748, 816-821).
- **Minor:**
  - R0-07 (PLAN.md:738-739);
  - R0-08 (PLAN.md:746-748, wire.rs:112-119);
  - R0-09 (PLAN.md:660-662).
- **Nit:**
  - R0-10 (PLAN.md:618);
  - R0-11 (PLAN.md:754-755);
  - R0-12 (PLAN.md:786-788).

## What's Done Well
- The hash stays the fast path, and per-file logic is confined to the one
  table row that needs it. This keeps the blast radius small and needs no
  wire change.
- "Changed" is measured against each side's own baseline entry. That
  carries the existing per-side-hash rationale over to individual files.
- Building each half as "the target's manifest plus a selection", run
  through the unchanged `native::diff`, reuses ordering, kind changes,
  read-only directories and deletion order rather than reinventing them.
- The resume is re-decided per file instead of rerun in one direction. That
  directly closes the incident's shape for interrupted syncs.
- The sidecar is authenticated by the baseline's `at` and both states, and
  written new-name-first. That is a clean crash-safety story.
