//! A loose unit decided per file, as the plan shows it (rev 25): each half
//! named for the side it lands on, the paths kept for having been modified
//! on one side and deleted on the other, its file conflicts, and the files a
//! skip left unresolved.

use super::{DIFF_PREVIEW, Style};
use crate::plan::{DiffSummary, FilePlan, Plan, PlannedUnit};
use std::fmt::Write;

/// The lines [`super::unit`] adds for `u`'s per-file plan and unresolved
/// files.
pub fn files(p: &Plan, u: &PlannedUnit, verbose: bool, st: Style) -> String {
    let mut s = String::new();
    if let Some(f) = &u.files {
        halves(&mut s, p, f, verbose, st);
    }
    for c in u.decision.file_conflicts() {
        let line = match c.take {
            None => st.red(&format!("file conflict: {}", c.path)),
            Some(take) => format!(
                "file conflict: {}, taking {}'s copy",
                c.path,
                match take {
                    crate::decide::Take::Home => &p.home,
                    crate::decide::Take::Leaf => &p.me,
                }
            ),
        };
        let _ = writeln!(s, "    {line}");
    }
    if !u.unresolved.is_empty() {
        let n = u.unresolved.len();
        let _ = writeln!(
            s,
            "    {}",
            st.red(&format!(
                "{n} file{} unresolved: {}",
                if n == 1 { "" } else { "s" },
                u.unresolved.join(", ")
            ))
        );
    }
    s
}

fn halves(s: &mut String, p: &Plan, f: &FilePlan, verbose: bool, st: Style) {
    for (head, d) in [
        (format!("→ {}", p.home), &f.push),
        ("← here".to_string(), &f.pull),
    ] {
        if d.changes.is_empty() {
            continue;
        }
        let _ = writeln!(
            s,
            "    {head}: {} changed, {} deleted",
            d.files_changed, d.deleted
        );
        changes(s, d, verbose, st);
    }
    if !f.kept.is_empty() {
        let _ = writeln!(
            s,
            "    kept, modified on one side and deleted on the other: {}",
            f.kept.join(", ")
        );
    }
}

/// A half's change lines. Without `--verbose` every deletion is still
/// listed, since it is asked about before "Apply this plan?"; the rest are
/// cut at [`DIFF_PREVIEW`].
fn changes(s: &mut String, d: &DiffSummary, verbose: bool, st: Style) {
    let mut others = 0;
    let mut hidden = 0;
    for c in &d.changes {
        let deletion = c.starts_with("- ");
        if !verbose && !deletion {
            others += 1;
            if others > DIFF_PREVIEW {
                hidden += 1;
                continue;
            }
        }
        let _ = writeln!(s, "      {c}");
    }
    if hidden > 0 {
        let _ = writeln!(
            s,
            "      {}",
            st.dim(&format!("… {hidden} more (--verbose)"))
        );
    }
}
