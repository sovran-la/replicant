//! `subscribe` and `unsubscribe`: what changed, and what happens next.

use crate::daemon::wire::{SubscribeOutcome, UnsubscribeOutcome};
use std::fmt::Write;

pub fn subscribed(o: &SubscribeOutcome) -> String {
    let mut s = format!("requested: {}\n", o.requested.join(", "));
    if !o.absorbed.is_empty() {
        let _ = writeln!(
            s,
            "absorbed (covered by a broader path): {}",
            o.absorbed.join(", ")
        );
    }
    if o.enrolled {
        let _ = writeln!(s, "subscribed on {}: {}", o.home, o.paths.join(", "));
    } else {
        let _ = writeln!(
            s,
            "pending on {}: {}\nThis machine is not enrolled yet. On {} run `replicant approve`; \
             nothing is served until then.",
            o.home,
            o.paths.join(", "),
            o.home
        );
    }
    if !o.addresses.is_empty() {
        let _ = writeln!(s, "{} is reached at: {}", o.home, o.addresses.join(", "));
    }
    if !o.replaced.is_empty() {
        let _ = writeln!(
            s,
            "note: --address replaced the saved list ({}); add every address you want tried, \
             LAN first, with one --address each",
            o.replaced.join(", ")
        );
    }
    s
}

pub fn unsubscribed(o: &UnsubscribeOutcome) -> String {
    let mut s = String::new();
    if !o.removed.is_empty() {
        let _ = writeln!(s, "removed: {}", o.removed.join(", "));
    }
    if !o.carved.is_empty() {
        let _ = writeln!(s, "carved out: {}", o.carved.join(", "));
    }
    let _ = writeln!(
        s,
        "now subscribed: {}",
        if o.paths.is_empty() {
            "nothing".into()
        } else {
            o.paths.join(", ")
        }
    );
    if !o.except.is_empty() {
        let _ = writeln!(s, "except: {}", o.except.join(", "));
    }
    s.push_str(
        "The next sync removes unsubscribed paths from this machine, if nothing changed there \
         since the last sync (and through guardrail 1).\n",
    );
    s
}
