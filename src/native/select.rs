//! One half of a loose unit decided per file (rev 25): its target as it is,
//! with a selection of paths taken from the source. The half is then the
//! ordinary change list between the two ([`super::diff`]), so its order,
//! parents, kind changes, read-only directories and deletions are the ones
//! every transfer has.

use super::manifest::Manifest;
use super::transfer::Diffed;
use super::{diff, itemize};
use std::collections::{BTreeMap, BTreeSet};

/// What `target` is to become: itself, with every path in `take` as `source`
/// has it (gone where `source` has none), kept a tree. Nothing lies under
/// what is not a directory, and every directory above a path that stays is
/// kept or made: from the source, else as the target had it. So a directory
/// is not deleted while anything under it stays (the other side kept a child
/// of it).
pub fn desired(target: &Manifest, source: &Manifest, take: &BTreeSet<String>) -> Manifest {
    let mut map: BTreeMap<String, super::Entry> = target
        .entries
        .iter()
        .map(|e| (e.rel.clone(), e.clone()))
        .collect();
    for p in take {
        match source.get(p) {
            Some(e) => map.insert(p.clone(), e.clone()),
            None => map.remove(p),
        };
    }
    // Nothing lies under what is not a directory. Each path's own parents
    // are looked up, not a running cut: in byte order a path's descendants
    // need not follow it at once (`a`, `a b`, `a.txt`, `a/x`).
    let leaves: BTreeSet<String> = map
        .values()
        .filter(|e| !e.is_dir())
        .map(|e| e.rel.clone())
        .collect();
    map.retain(|k, _| {
        let mut up = k.as_str();
        while let Some((parent, _)) = up.rsplit_once('/') {
            if leaves.contains(parent) {
                return false;
            }
            up = parent;
        }
        true
    });
    // A path that stays keeps every directory above it.
    let keys: Vec<String> = map.keys().cloned().collect();
    for k in keys {
        let mut parent = k.as_str();
        while let Some((up, _)) = parent.rsplit_once('/') {
            if !map.contains_key(up) {
                let dir = source
                    .get(up)
                    .filter(|e| e.is_dir())
                    .or_else(|| target.get(up).filter(|e| e.is_dir()));
                if let Some(d) = dir {
                    map.insert(up.to_string(), d.clone());
                }
            }
            parent = up;
        }
    }
    Manifest {
        entries: map.into_values().collect(),
        temps: target.temps.clone(),
        skipped: target.skipped.clone(),
    }
}

/// The half that makes `target` into `want`: a dry run's [`Diffed`], with
/// `notes` as the unit's.
pub fn half(target: Manifest, want: &Manifest, notes: Vec<String>) -> Diffed {
    let changes = diff(want, &target);
    let mut itemized = itemize(&changes, &target);
    itemized.notes = notes;
    Diffed {
        itemized,
        changes,
        temps: target.temps.clone(),
        target,
    }
}

/// Every path a change list writes or deletes on its target.
pub fn written(c: &super::ChangeList) -> BTreeSet<String> {
    c.replace
        .iter()
        .map(|(p, _)| p.clone())
        .chain(c.mkdir.iter().map(|e| e.rel.clone()))
        .chain(c.send.iter().map(|e| e.rel.clone()))
        .chain(c.delete.iter().map(|(p, _)| p.clone()))
        .collect()
}

#[cfg(test)]
#[path = "select_tests.rs"]
mod tests;
