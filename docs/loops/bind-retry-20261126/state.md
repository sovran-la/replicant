# Loop bind-retry-20261126 — state

Status: COMPLETED (local branch; not pushed, no PR, per authorization).
Objective: bind-retry for home's mTLS listeners on EADDRNOTAVAIL (plan = Brandon's brief, 2026-11-26).
Base: main @ 33e1ce7. Branch: bsneed/bind-retry. Source head reviewed by exit gate: 6dd4507.
Scratch root: /tmp/loops/bind-retry-20261126/ (3.0 GiB cargo target/ only). NOT removed: the cli sandbox refused the delete (outside write_roots). Brandon to remove it by hand.

## Acceptance criteria — evidence
- AC1 EADDRNOTAVAIL retry 250 ms: remote_bind.rs not_here_yet + RETRY_EVERY; tests std_maps_*, addr_not_available_kind_*, the_last_sleep_stops_at_the_deadline.
- AC2 `[daemon] listen_wait_secs`, default 120, 0 = no wait; documented docs/PLAN.md rev 24 + listen section; fleet_tests listen_wait_*.
- AC3 one deadline, all must bind, names missing: seam + real tests, real_binary home_waits_for_an_absent_listen_address_then_exits_naming_it.
- AC4 log once / bound-after-wait: exact log assertions; mutant X3 caught.
- AC5 other errors immediate: an_address_in_use_fails_at_once (elapsed), any_other_bind_error_*, a_hard_error_mid_wait_* (R1-01), a_bad_entry_fails_at_once_even_behind_an_absent_one.
- AC6 Instant only; AC7 no fallback/Tokio/FREEBIND: review inspection.
- AC9 gates on 6dd4507: fmt ok, build ok, test --all-targets 811 lib passed / 1 ignored (pre-existing bench), real_binary 2 passed, clippy 0 warnings (coordinator run + exit reviewer run).
- AC10 0.4.14 + PLAN.md rev 24 in 6ebd976; new files <= ~224 lines; mod.rs 305 (was 307).
- Limit: macOS only; Linux (errno 99) path not executed.

## Agents (all terminal)
- 75f89847 coding W1; a5b76c23 code-reviewer R1; 6df95d60 coding F1; e9a35ef5 code-reviewer EXIT.

## Findings
- R1-01 minor (no test for hard error mid-wait) — fixed 6dd4507, verified by exit review (mutant X1 caught only by new test).
- R1-02 nit (overclaiming comment) — fixed 6dd4507, verified by exit review.
- Exit review: no findings.
