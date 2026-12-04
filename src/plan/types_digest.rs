//! What a person confirms ([`Plan::digest`]) and the lines `sync` prints
//! first ([`Plan::summary`]).

use super::Plan;
use crate::decide::Decision;
use crate::units::UnitKind;
use std::collections::BTreeMap;

fn deletes(d: Option<&super::DiffSummary>) -> Vec<&str> {
    let mut v: Vec<&str> = d
        .into_iter()
        .flat_map(|d| &d.changes)
        .filter_map(|c| c.strip_prefix("- "))
        .collect();
    v.sort_unstable();
    v
}

impl Plan {
    /// What a person confirms, hashed: per unit its path, kind, decision
    /// (direction, deletion, removal, conflict, resume…), refusals, and the
    /// set of paths its dry run would delete on the target; and the refused
    /// subscriptions. A `sync` confirmed against a plan applies only if its
    /// own plan, made again at apply time, has the same digest.
    ///
    /// Neither side's [`UnitState`] nor the dry run's creates and updates
    /// count. The person confirmed what each unit will do, not the bytes it
    /// will carry: a push or pull copies whatever is there when it runs, and
    /// on a live tree something (an editor's autosave, `.DS_Store`, a `git
    /// status` rewriting an index) touches a file in the seconds between the
    /// plan shown and the `y`. Deletions are different: what would be lost
    /// is what the person agreed to lose, so one path more or fewer stops
    /// the sync. Timings do not count.
    pub fn digest(&self) -> String {
        use sha2::{Digest, Sha256};
        let shape: Vec<_> = self
            .units
            .iter()
            .map(|u| {
                // A unit decided per file deletes on both sides: each
                // side's paths count (rev 25).
                let f = u.files.as_ref();
                (
                    &u.rel,
                    u.kind,
                    &u.decision,
                    &u.refusals,
                    deletes(u.diff.as_ref()),
                    deletes(f.map(|f| &f.push)),
                    deletes(f.map(|f| &f.pull)),
                )
            })
            .collect();
        let text = serde_json::to_string(&(shape, &self.refused)).unwrap_or_default();
        Sha256::digest(text.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// One line per direction, as PLAN.md's `sync` prints it:
    /// `push → thistledown: 3 repos, 41 files changed, 0 deleted`.
    pub fn summary(&self) -> Vec<String> {
        // (units, repos, files changed, deleted) per decision kind.
        let mut by: BTreeMap<&str, (usize, usize, usize, usize)> = BTreeMap::new();
        for u in &self.units {
            // Each half of a unit decided per file counts on its
            // direction's line (rev 25).
            if let Some(f) = u.files.as_ref().filter(|f| f.moves()) {
                for (k, d) in [("push →", &f.push), ("pull ←", &f.pull)] {
                    if d.changes.is_empty() {
                        continue;
                    }
                    let e = by.entry(k).or_default();
                    e.0 += 1;
                    e.2 += d.files_changed;
                    e.3 += d.deleted;
                }
                continue;
            }
            let k = key_of(&u.decision);
            if k == "nothing" {
                continue;
            }
            let e = by.entry(k).or_default();
            e.0 += 1;
            e.1 += usize::from(u.kind == UnitKind::Repo);
            if let Some(d) = &u.diff {
                e.2 += d.files_changed;
                e.3 += d.deleted;
            }
        }
        if by.is_empty() {
            return vec![format!("nothing to do with {}", self.home)];
        }
        by.into_iter()
            .map(|(k, (n, repos, files, del))| match k {
                "pull ←" | "push →" if self.dry_run => {
                    format!(
                        "{k} {}: {repos} repos, {files} files changed, {del} deleted",
                        self.home
                    )
                }
                _ => format!("{k}: {n} units"),
            })
            .collect()
    }
}

fn key_of(d: &Decision) -> &'static str {
    match d {
        Decision::Pull
        | Decision::Resolved {
            take: crate::decide::Take::Home,
        }
        | Decision::Resume {
            direction: crate::marker::Direction::Pull,
        } => "pull ←",
        Decision::Push | Decision::Resume { .. } | Decision::Resolved { .. } => "push →",
        Decision::Remove => "remove",
        Decision::DeletedOn { .. } => "deleted, needs confirmation",
        Decision::Orphaned { .. } => "orphaned, not served",
        Decision::HomeRootMissing { .. } => "home root missing",
        Decision::Conflict { .. } => "conflict",
        Decision::Quarantined { .. } => "quarantined",
        Decision::Nothing { .. } => "nothing",
        Decision::PerFile { .. } => "per file",
    }
}
