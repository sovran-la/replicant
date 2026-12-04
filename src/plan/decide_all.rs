//! Every unit both sides hold, decided by the direction table.

use super::apply::accepts_rollback;
use super::{LeafCtx, PlannedUnit};
use crate::baseline::Baseline;
use crate::baseline_files::{self, Loaded};
use crate::daemon::wire::HomeSnapshot;
use crate::decide::{self, Decision};
use crate::marker::Marker;
use crate::state::UnitState;
use crate::units::{SideUnit, UnitKind};

pub(super) fn decide_all(
    ctx: LeafCtx<'_>,
    home_name: &str,
    baselines: &[Baseline],
    snap: &HomeSnapshot,
    leaf_units: &[SideUnit],
    leaf_markers: &[Marker],
) -> Vec<PlannedUnit> {
    let mut out = Vec::new();
    for l in leaf_units {
        let h = snap
            .units
            .iter()
            .find(|h| h.rel == l.rel && h.kind == l.kind);
        let empty = UnitState::Empty;
        let home_state = h.map(|h| &h.state).unwrap_or(&empty);
        let b = baselines.iter().find(|b| b.rel == l.rel);
        let leaf_path = ctx.cfg.local_path(&l.rel, ctx.home_dir);
        let home_path = snap.home_dir.join(&l.rel);
        let leaf_marker = leaf_markers.iter().find(|m| m.rel == l.rel);
        // Another host's marker anywhere over the unit quarantines it;
        // this leaf's own resume only their own unit (`decide` holds
        // that rule too).
        let home_marker = snap
            .markers
            .iter()
            .find(|m| m.host != ctx.me && m.covers(&l.rel))
            .or_else(|| snap.markers.iter().find(|m| m.rel == l.rel));
        let files = files_of(ctx, l, h, home_state, b, leaf_marker);
        let mut table = decide::decide(decide::Inputs {
            rel: &l.rel,
            me: ctx.me,
            home_name,
            leaf: &l.state,
            home: home_state,
            baseline: b,
            leaf_marker,
            home_marker,
            per_file: matches!(files, Some(Loaded::Usable(_))),
        });
        // Why a loose unit both sides changed is still decided whole.
        if let (Decision::Conflict { why }, Some(Loaded::Unusable(whole))) = (&mut table, &files) {
            why.push_str(&format!("; decided whole: {whole}"));
        }
        let held = decide::hold_rolled_back(
            table.clone(),
            decide::Held {
                rel: &l.rel,
                home_name,
                leaf: &l.state,
                home: home_state,
                leaf_path: &leaf_path,
                home_path: &home_path,
                rolled_back: snap.rolled_back.iter().find(|r| r.unit == l.rel),
                accepted: accepts_rollback(ctx, &l.rel, &leaf_path),
            },
        );
        let resolvable = decide::resolvable(decide::Resolvable {
            rel: &l.rel,
            table: &table,
            held: &held,
            leaf: &l.state,
            home: home_state,
            leaf_marker,
            home_marker,
        });
        // The person's answer, for a conflict that may take one.
        let decision = match ctx
            .resolve
            .iter()
            .find(|r| r.rel == l.rel && r.path.is_none())
        {
            Some(r) if resolvable => Decision::Resolved { take: r.take },
            _ => held,
        };
        out.push(PlannedUnit {
            rel: l.rel.clone(),
            kind: l.kind,
            decision,
            leaf: l.state.clone(),
            home: home_state.clone(),
            leaf_head: l.head.clone(),
            home_head: h.and_then(|h| h.head.clone()),
            leaf_path,
            home_path,
            diff: None,
            refusals: vec![],
            leaf_files: l.files,
            home_files: h.map_or(0, |h| h.files),
            resolvable,
            leaf_dirty: l.dirty.len(),
            home_dirty: h.map_or(0, |h| h.dirty.len()),
            files: None,
            unresolved: match files {
                Some(Loaded::Usable(s)) => s.unresolved,
                _ => vec![],
            },
        });
    }
    out
}

/// A directory loose unit's baseline manifests (rev 25), read only where
/// they decide something: both sides changed since the baseline, or a
/// per-file sync of it is marked here (which must resume per file even
/// once both hashes equal a baseline it already wrote, review R0-03).
fn files_of(
    ctx: LeafCtx<'_>,
    l: &SideUnit,
    h: Option<&SideUnit>,
    home_state: &UnitState,
    b: Option<&Baseline>,
    leaf_marker: Option<&Marker>,
) -> Option<Loaded> {
    let b = b?;
    let dir_unit = l.kind == UnitKind::Loose && !l.is_file && h.is_none_or(|h| !h.is_file);
    let both = l.state != b.leaf && *home_state != b.home;
    let resuming = leaf_marker.is_some_and(|m| m.per_file);
    (dir_unit && (both || resuming)).then(|| baseline_files::load(ctx.state_dir, b))
}
