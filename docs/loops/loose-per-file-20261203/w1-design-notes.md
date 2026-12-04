# W1 design notes — loose units per file (implementation outline)

The design is PLAN.md rev 25, "Loose units per file" (under Conflicts). This
file is the build outline for phase 2: what changes where, the ~300-line
splits, and the tests mapped to the brief's Acceptance bullets. Nothing here
overrides PLAN.md or the brief.

## Facts the design rests on (traced 2026-12-03, HEAD 6ef41d0)

- Baselines live on the leaf (`state/baselines/`, `record::Store`, JSON, one
  per unit, `RECORD_VERSION` 1 checked on read). `Store::all` reads every
  `*.json` in the directory on every plan, so the sidecar cannot live there.
- Home keeps a copy of each leaf baseline (`Agree { baseline }`,
  `state/leaf-baselines/<host>/`); the `Baseline` struct crosses the wire, so
  it must not change. It does not.
- The loose hash (`state::loose`) is over `repos::Entry` (mtime in whole
  seconds); the transfer's manifest (`native::manifest::Entry`) has mtime to
  the ns. Per-file decisions and the sidecar use the transfer's manifest,
  because that is what home can send (`HomeRequest::Manifest`, wire 5) and
  what the halves move. The hash stays the fast path only.
- `HomeRequest::Manifest` needs a queue entry: `status` cannot decide per file.
- Home executes push frame lists and pull `Get`s as given; nothing on home
  assumes a push carries a unit's whole diff. A half is a shorter list.
- `Report { units: Vec<ReportedUnit{decision}> }` carries `Decision` to home;
  it is best effort (`plan/report.rs` prints and goes on). Same precedent as
  0.4.12's `Decision::Resolved`.
- No `deny_unknown_fields` on `Marker`, `Baseline` or wire types (only
  config files), so an added optional field is ignored by 0.4.14.
- Today's resume of an own marker reruns its direction whole
  (`decide.rs`, marker rows). For a two-direction unit that would push the
  leaf's copy over home's new files (the 2026-12-03 incident shape), hence
  the per-file marker and the per-file resume.

## Version call

0.4.15. `WIRE_VERSION` (5) and `DATA_VERSION` (1) unchanged; `Baseline`
unchanged; sidecar leaf-only; per-file decision leaf-only. Mixed 0.4.14/0.4.15
home and leaf sync. Degradation: a 0.4.14 home rejects a `Report` holding
`per_file` (leaf prints "home did not journal it"). Local wire 7 → 8
(`Decision`, `PlannedUnit`, `Resolution`, `SyncOpts` shapes), same machine.
`--json` gains a decision tag `per_file` and a `files` field on planned units:
additive, as `resolved` was in 0.4.12.

## Changes by file (new files marked +)

Line counts at HEAD in brackets; anything that would pass ~300 is split.

- `+src/baseline_files.rs` (+ `_tests.rs`): `FileBaseline` sidecar record
  { version, rel, at, leaf, home (the baseline's states), common, leaf_own,
  home_own: Vec<native Entry> }; `encode(leaf, home)`/`sides()`; `load(state,
  &Baseline) -> Loaded::{Usable(sides) | Unusable(why)}` (missing, unreadable,
  other version, other baseline: never an error); `write(state, &Baseline,
  sides)` = write new name (hash of rel, at, states), caller then writes the
  baseline, then `prune(state, rel, keep)`; `drop(state, rel)`.
- `src/baseline.rs` [138]: `put_with_files` / `remove` helpers that order
  sidecar → baseline → prune, and drop the sidecar with the baseline. Every
  `baseline::store(..).delete` and `.put` site moves to them (apply_unit,
  apply_after adopt/forget, unserved remove paths).
- `src/record.rs`: per-record accepted versions (`Record::accepts(v)`, default
  `v == RECORD_VERSION`); `Marker` accepts 1 and 2.
- `src/marker.rs`: `per_file: bool` (serde default, skipped when false);
  written as record version 2 when true.
- `+src/decide/per_file.rs` (+ `per_file_tests.rs`): the pure per-path table:
  `decide_files(base: Sides, home: &Manifest, leaf: &Manifest, answers) ->
  FileOutcome { push: Selection, pull: Selection, conflicts: Vec<FileConflict>,
  settled: usize, kept: Vec<String> }`, with the two tree rules and
  `changed` (own side, whole entry) / `same` (the transfer's comparison;
  reuse `native::diff`'s `same`, made `pub(crate)`).
- `src/decide.rs` [291 → split]: move `Decision` and its impls to
  `+src/decide/decision.rs`; add `Decision::PerFile { resumed, conflicts:
  Vec<FileConflict { path, take: Option<Take> }> }` (label `per file` /
  `resume per file`; `is_blocking` iff a conflict has no take; `direction()`
  None). `Inputs` gains `per_file: bool` (sidecar usable, directory loose
  unit) and reads `leaf_marker.per_file`. Rows: per-file own marker → empty
  side ? Conflict : PerFile{resumed}; per-file marker without a usable sidecar
  → resolvable whole conflict; `(true,true)`, both present, `per_file` →
  PerFile.
- `src/decide/resolve.rs`: `Resolution.path: Option<String>`; `resolvable`
  admits the per-file-marker-without-sidecar conflict.
- `src/decide/rollback.rs`: PerFile is held like a pull.
- `src/native/diff.rs` [286]: `same` pub(crate). `+src/native/select.rs`:
  `Selection` (paths taken from the source, paths deleted) and
  `desired(target, source, &Selection) -> Manifest`.
- `src/native/transfer.rs` [298 → split]: `Transfer.select: Option<Selection>`;
  `dry_run` diffs `desired` against the target when set; a selected
  transfer skips its whole-unit verify (the unit verifies). `verify` returns
  the manifests it read so whole transfers can record the sidecar. Move
  `Done`/`skipped_notes` to `+transfer_done.rs` to stay under 300.
- `src/native/backup.rs` [253]: `Backup::only(paths)` — only those paths
  (and under them) are renamed into the run; the rest of a pull is held to
  its target as usual.
- `src/plan/decide_all.rs`: load sidecars only for loose units whose hashes
  both changed; pass `per_file`; keep the loaded sides for the dry run.
- `+src/plan/diff_files.rs`: the per-file dry run: walk leaf, `Manifest`
  from home, `decide_files`, two `Xfer`s with selections, guardrails 4/5/6
  per half, `FilePlan` on the unit. `src/plan/diff.rs` routes PerFile there.
- `src/plan/types.rs` [261 → split]: `PlannedUnit.files: Option<FilePlan {
  push: Option<DiffSummary>, pull: Option<DiffSummary>, sides: Vec<(path,
  home: Option<Entry>, leaf: Option<Entry>)>, kept: Vec<String>, settled:
  usize }>`; digest adds per-side deletes; summary counts each half on its
  line. Move `digest`/`summary`/`key_of` to `+src/plan/types_digest.rs`.
- `src/plan/mod.rs` `Planned.transfers`: per unit `Option<PlannedXfer>` stays
  for whole units; add `files: Vec<Option<(Option<PlannedXfer>,
  Option<PlannedXfer>)>>` (index-aligned).
- `src/plan/apply_step.rs`: `Step::Files { push, pull, resumed }`.
- `+src/plan/apply_files.rs`: the six apply steps in PLAN order (leaf marker
  v2 → BeginPush → push half → pull half → rehash both → verify by
  re-deciding → Agree → sidecar → baseline → prune → Settle(push) → leaf
  marker cleared); baseline entries per path as PLAN says; `unresolved`
  hashes when any path was left.
- `src/plan/apply_unit.rs` [290] / `apply_after.rs`: whole transfers and
  adoptions of loose units record the sidecar (adoption only when the two
  manifests agree path by path); `leaf_backup` rewrites an open marker that
  gains a backup run.
- `src/plan/apply_gate.rs`, `src/plan/apply.rs`: `SyncOpts.skip_files:
  Vec<FileRef { rel, path }>`; open file conflicts block unless skipped;
  answers naming no open file conflict are refused.
- `src/daemon/wire_local.rs`: `LOCAL_WIRE_VERSION` 8.
- `src/cli/sync_conflicts.rs`: per-file questions (size via `render::bytes`,
  mtime via `timefmt::iso`), answers with paths, `unresolved` lists
  `<unit>/<path>`. `src/cli/sync_blockers.rs`: per-file. `src/cli/render.rs`
  [302 → split]: per-file unit rendering in `+render_files.rs`.
- Status: `open_markers` names a per-file marker.
- `Cargo.toml`/`Cargo.lock` 0.4.15; PLAN rev 25 line reworded from
  "designed ahead of the build" to built, once it is.

## Tests, by Acceptance bullet

AC1 — the 2026-12-03 scenario (`+src/plan/apply_files_scenario_tests.rs`,
in-process home): baseline with sidecar; the leaf moves 4 loose scripts into a
new repo dir and deletes `stignore`; home adds `personal/slab-adb.sh`. Plan:
no question, `per file`, push half 5 deletes, pull half 1 create. Apply: home's
push backup holds the 5, the leaf has slab-adb.sh, the new repo is its own
unit and untouched by the loose halves, new sidecar matches, next plan
"unchanged".

AC2 — every D2 row, pure (`per_file_tests.rs`): neither changed (incl. sides
differing only in a link mode); one side changed each way × {add, modify,
delete, mode-only, kind change, link retarget, empty dir add/delete}; both
gone; both same now; modified vs deleted both orientations (incl. a directory
deleted while a file under it changed on the other side: kept, directory
recreated); both added same / different; both modified differently; kind
change vs change under it (one conflict at the path); excluded path (repo
inside the unit) not decided; answered conflicts land in the right half;
skipped ones in none; own-side `changed` uses the whole entry, cross-side
`same` the transfer's fields.
- Integration per row family (apply): one-side each direction, mod/delete
  keep, true conflict blocks with `--yes` and without a terminal.
- D4: no sidecar → whole conflict with the note; resolving it writes a
  sidecar and the next both-changed sync is per file; corrupt, other-version,
  other-baseline sidecar → whole; crash between sidecar and baseline (new
  sidecar, old baseline) → old sidecar still names the old baseline.
- Resume of an interrupted two-direction unit: push half stopped (abort and
  faulty connection) → both markers; next plan `resume per file`, no conflict,
  only the rest moves, baseline written, markers cleared. Same for a stopped
  pull half. Answered take-home not carried → asked again, backup run from
  the marker reused. Guardrail 6 on the resumed pull half (path touched after
  the marker → refusal; `--confirm-delete` waives). A per-file marker without
  a sidecar → resolvable whole conflict. A v2 marker is refused by a v1-only
  reader (record test).
- Skip/exit 2 (`sync_conflicts_tests`, `sync_resolve_tests` style, scripted
  input): skip one of two files → the other and the rest of the plan apply,
  red `<unit>/<path>`, exit 2, baseline `unresolved` with old entries for the
  skipped path, next plan asks again.
- `--yes` and no terminal: open file conflict → blocked, exit 2, nothing
  written (no marker, no baseline).
- Each D5 guarantee per file: push backup holds the push half's replaced and
  deleted paths and `rollback` restores them; `backup/resolved` holds only
  take-home paths, not auto pulls; the leaf marker's fields; guardrail 1 (a
  dirty repo inside the loose unit: neither half lists it, it is untouched);
  guardrail 5 bounds both halves; unserved `Remove` of a loose unit with a
  sidecar drops the sidecar and spares the repos (F5); plan shows deletions per
  side before "Apply this plan?"; digest changes for a delete added on either
  side, not for an edit to a pushed file; a half that changed since the plan
  stops the unit before its first write; a half path that did not land fails
  verify with markers kept; a live edit to an unrelated path during the sync
  is carried (old entries + `unresolved`), not lost.
- Compatibility: golden JSON of `Baseline` and of the requests a per-file
  sync sends home is unchanged; `WIRE_VERSION` stays 5.

AC3 gates (CARGO_TARGET_DIR in the scratch root): `cargo fmt --check`,
`cargo build`, `cargo test --all-targets`, `cargo clippy --all-targets` with
0 warnings. AC4: no Tokio; every touched file ≤ ~300 lines.

## Open points for review

- Home's marker is taken even when only the pull half moves (an empty push
  run on home, visible in `rollback`'s list). Chosen so an interrupted unit's
  home side cannot change under it; the alternative leaves a narrow case
  where a resume asks about a file another leaf pushed meanwhile.
- A file the leaf edits while it is being sent: recorded as sent, so it goes
  over next time; it does not fail the unit (today's whole transfer fails
  verify and resumes). An edit to an unrelated path during the sync is
  carried the same way, so a live tree does not fail per-file units.
- Whole transfers keep today's order (verify, then rehash the target), which
  has a pre-existing window where a target edit between the two is recorded
  as agreed. Per-file units rehash before the verify look and do not have it.
  Not changed for whole units (out of scope); noted.
