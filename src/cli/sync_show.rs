//! Where `sync`'s report goes, and in which form.

use super::Args;
use super::Term;
use crate::Result;
use std::io::Write;

/// Print `text` (or `json`; on one line when it ends a stream of events):
/// to stdout, unless this is a non-interactive run that did not finish
/// cleanly, which reports on stderr.
pub fn show(
    a: &Args,
    t: &mut Term<'_>,
    code: i32,
    text: String,
    json: &dyn erased_json::Json,
    one_line: bool,
) -> Result<i32> {
    let w: &mut dyn Write = if !a.interactive && code != 0 {
        &mut *t.err
    } else {
        &mut *t.out
    };
    if a.json {
        writeln!(w, "{}", json.json(one_line)?)?;
    } else {
        write!(w, "{text}")?;
    }
    Ok(code)
}

mod erased_json {
    pub trait Json {
        fn json(&self, one_line: bool) -> crate::Result<String>;
    }
    impl<T: serde::Serialize> Json for T {
        fn json(&self, one_line: bool) -> crate::Result<String> {
            match one_line {
                true => serde_json::to_string(self),
                false => serde_json::to_string_pretty(self),
            }
            .map_err(|e| crate::Error::Daemon(e.to_string()))
        }
    }
}
