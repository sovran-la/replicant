# Brief (the plan) — per-file three-way sync for loose units

Decided by Brandon 2026-12-03. Verbatim contract below.

## Why
A loose unit (the non-repo files under a subscription, e.g. `work`, ~75k files) is compared as a single hash today. Because of that, any change on both sides shows up as "Conflict: work (both changed since baseline)", and the person has to take one whole side (src/cli/sync_conflicts.rs, rev 22). Real case 2026-12-03: blackbook had moved 4 setup scripts into a new repo unit (work/personal/setup) and deleted an old `stignore`. thinkcentre (home) had a new/modified `work/personal/slab-adb.sh`. Brandon took blackbook's copy, and the push deleted slab-adb.sh on home (it's still in the push backup). Compared per file against a baseline, none of the six files is a conflict: 5 are clean push-deletes and 1 is a clean pull. PLAN.md already says non-git paths conflict per file ("Conflicts", around line 572), but that was never built. The blocker is that `Baseline` (src/baseline.rs) stores only a `UnitState` hash for loose units, not the manifest (src/state.rs).

## Decisions (contract)
D1. The baseline keeps each side's loose manifest (the entries the hash is already computed from: path, kind, size, mtime, mode, link). You choose the storage, but keep baseline records light. A sidecar file keyed to the baseline is fine. Repo units do not change.
D2. A loose unit is decided per file, three ways: baseline vs home vs leaf.
  - Changed on one side only (added, modified, deleted) → that side's version goes over. No question.
  - Changed on both sides, ending identical → nothing.
  - Modified on one side, deleted on the other → keep the modified copy, automatically.
  - Added on both with different content, or modified differently on both → a true file conflict.
D3. True file conflicts are asked at a terminal, one flat question per file: `1) use <home>'s copy`, `2) use <leaf>'s copy`, `s) skip`, showing size and mtime for each side. Skip leaves that file as it is and syncs the rest. The run ends with the skipped files in red and exit 2, as in rev 22 ("Skip is not neutral"). Without a terminal, or with `--yes`, a true file conflict still blocks the sync, as today.
D4. Migration: a loose unit whose baseline has no manifest falls back once to today's whole-unit behavior. The next written baseline carries the manifest.
D5. A loose unit's outcome can now move files in both directions in one sync. That is the core structural change, and the main risk. Every existing guarantee has to hold per file: push backups on home, leaf backups under backup/resolved, markers and resume (an interrupted sync must resume without being misread as a conflict), guardrail 1 and guardrail 6, unserved paths, the loose transfer leaving repos inside it alone, the "Remove excludes repos" fix (F5), and the plan showing deletions before "Apply this plan?". Before writing code, write the design for this as a PLAN.md rev entry, following the rev-line convention, and get it reviewed with the code.
D6. Out of scope: "apply to all in this dir", `d` diff, `--prefer newest`, rename/move detection, any filesystem watcher (FSEvents/inotify). Snapshot diff is the source of truth.

## Acceptance
- The 2026-12-03 scenario, reproduced as a test, syncs with no question: 5 push-deletes and 1 pull.
- Every row of D2 has tests, along with migration (D4), resume of an interrupted two-direction loose sync, skip/exit-2, `--yes` blocking, and each guardrail in D5 still holding per file.
- Gates: `/Users/bsneed/.cargo/bin/cargo fmt --check`, build, `test --all-targets`, clippy with 0 warnings.
- No Tokio. Files stay under about 300 lines; split them where needed.
- Version: classify the change by its effect on consumers (pre-1.0 is 0.BREAKING.FEATUREORFIX). Decide whether a mixed-version home and leaf can still sync, given the new baseline/wire format. If they can't, it's 0.5.0; otherwise 0.4.15. Record the reasoning. Bump Cargo.toml/lock and the PLAN.md rev line the way earlier feature commits did (see 6ebd976, 65e6419).

## Boundaries
No push, PR, merge, amend, binary install, or touching the running daemons on blackbook or thinkcentre. No AI attribution anywhere.
