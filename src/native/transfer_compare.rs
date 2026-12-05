//! Whether files both sides changed hold the same bytes (rev 25, owner
//! decision 2026-12-03): the one place a dry run reads content. Home's copy
//! is read as a pull reads it, over one data connection said hello on as a
//! pull (a [`Kind::Get`], answered with a batch or a file's start, chunks
//! and end, each acked, then [`Kind::Done`]), and compared as it arrives
//! with this leaf's copy. Nothing is written, and nothing new crosses the
//! wire: a home that serves pulls serves this.
//!
//! A pair is the same only when every check holds: home sent the entry its
//! manifest showed, this leaf's file is the entry its manifest showed when
//! it is opened and once it was read (by its open descriptor and by its
//! path), and every byte agrees. Anything else (a refused or broken
//! connection, an entry changed since, a file that changed while it was
//! read, more or fewer bytes) leaves the pair unproven, and the person is
//! asked, as without the comparison. A large file streams a chunk at a
//! time; nothing is held whole.

use super::{Env, Transfer};
use crate::marker::Direction;
use crate::native::frame::{self, Frame, Kind};
use crate::native::manifest::{Entry, EntryKind};
use crate::native::source::{self, Source};
use crate::native::workers::{self, Item, Shared};
use crate::{Error, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::Read;

/// Bytes a unit's decision compares, at most: a would-be conflict past
/// them is asked about. Only one plan per sync compares (the terminal's
/// first dry run, or `--yes`'s one plan), under home's queue lease; the
/// plans after it carry what it found (`plan::diff_same`, review R3-02).
pub const COMPARE_BYTES: u64 = 1 << 30;

/// This leaf's copy of one file, read alongside home's.
pub(crate) struct Reading<'s> {
    src: &'s Source<'s>,
    file: File,
    entry: Entry,
    read: u64,
    buf: Vec<u8>,
}

impl<'s> Reading<'s> {
    /// `e`'s file, if it is still exactly `e`.
    pub(crate) fn open(src: &'s Source<'s>, e: &Entry) -> Option<Self> {
        let (abs, now) = src.now(&e.rel).ok().flatten()?;
        if now != *e || e.kind != EntryKind::File {
            return None;
        }
        let file = source::open(&abs).filter(|f| source::unchanged(f, e))?;
        Some(Self {
            src,
            file,
            entry: e.clone(),
            read: 0,
            buf: Vec::new(),
        })
    }

    /// The next bytes of home's copy: whether this leaf's agree.
    pub(crate) fn feed(&mut self, bytes: &[u8]) -> bool {
        let n = bytes.len() as u64;
        if self.read + n > self.entry.size {
            return false;
        }
        self.buf.resize(bytes.len(), 0);
        if self.file.read_exact(&mut self.buf).is_err() {
            return false;
        }
        self.read += n;
        self.buf == bytes
    }

    /// Home's copy ended: whether this leaf's ended with it, unchanged.
    pub(crate) fn finish(mut self) -> bool {
        let mut one = [0u8; 1];
        self.read == self.entry.size
            && matches!(self.file.read(&mut one), Ok(0))
            && source::unchanged(&self.file, &self.entry)
            && self
                .src
                .now(&self.entry.rel)
                .ok()
                .flatten()
                .is_some_and(|(_, now)| now == self.entry)
    }
}

/// Each candidate by path: (home's entry, this leaf's).
type Pairs<'p> = BTreeMap<&'p str, (&'p Entry, &'p Entry)>;

impl Transfer {
    /// The paths of `pairs` (home's entry, this leaf's, both regular files
    /// of one size) whose bytes are the same on both sides. Never fails:
    /// what could not be compared is not in it.
    pub fn same_bytes(&self, env: &Env<'_>, pairs: &[(Entry, Entry)]) -> BTreeSet<String> {
        let mut same = BTreeSet::new();
        if pairs.is_empty() || env.abort.raised() {
            return same;
        }
        let Ok(leaf) = Source::open(&self.leaf_path, self.is_file, None) else {
            return same;
        };
        let by: Pairs<'_> = pairs
            .iter()
            .map(|(h, l)| (h.rel.as_str(), (h, l)))
            .collect();
        let homes: Vec<Entry> = pairs.iter().map(|(h, _)| h.clone()).collect();
        let pull = Transfer {
            direction: Direction::Pull,
            backup: None,
            keep_only: vec![],
            named_in: None,
            ..self.clone()
        };
        let _ = Self::supervised(env, &Shared::default(), (0, 0), |watch, s| {
            let mut conns = pull.connect(env, 1, watch, s)?;
            let conn = &mut conns[0];
            for item in workers::items(&homes) {
                if env.abort.raised() {
                    return Err(Error::Transfer("stopped".into()));
                }
                let asked = match item {
                    Item::Batch(rels) => rels,
                    Item::Big(rel) => vec![rel],
                };
                ask(conn, &asked, &by, &leaf, &mut same)?;
            }
            conn.send(&Frame::new(Kind::Done, vec![]))
        });
        same
    }
}

/// Ask home for `asked` and compare what it sends; every frame acked.
fn ask(
    conn: &mut crate::native::conn::Conn,
    asked: &[String],
    by: &Pairs<'_>,
    leaf: &Source<'_>,
    same: &mut BTreeSet<String>,
) -> Result<()> {
    // Home sent what its manifest showed, for a path that was asked.
    let served = |e: &Entry| {
        let pair = by.get(e.rel.as_str()).filter(|_| asked.contains(&e.rel));
        pair.filter(|(h, _)| *h == e).map(|(_, l)| *l)
    };
    conn.send(&Frame::json(Kind::Get, &asked)?)?;
    let mut open: Option<(String, Option<Reading<'_>>)> = None;
    loop {
        let f = conn.recv()?;
        match f.kind {
            Kind::Done => return Ok(()),
            Kind::Batch => {
                let (entries, bytes) = frame::unbatch(&f)?;
                let mut at = 0usize;
                for e in entries {
                    let n = if e.kind == EntryKind::File {
                        e.size as usize
                    } else {
                        0
                    };
                    let mine = bytes.get(at..at + n);
                    at += n;
                    let r = served(&e).and_then(|l| Reading::open(leaf, l));
                    if let (Some(mut r), Some(b)) = (r, mine)
                        && r.feed(b)
                        && r.finish()
                    {
                        same.insert(e.rel);
                    }
                }
            }
            Kind::FileStart => {
                let e: Entry = f.parse()?;
                let r = served(&e).and_then(|l| Reading::open(leaf, l));
                open = Some((e.rel, r));
            }
            Kind::Chunk => {
                if let Some((_, r)) = open.as_mut()
                    && r.as_mut().is_some_and(|r| !r.feed(&f.payload))
                {
                    *r = None;
                }
            }
            Kind::FileEnd => {
                if let Some((rel, Some(r))) = open.take()
                    && r.finish()
                {
                    same.insert(rel);
                }
            }
            Kind::FileDiscard => open = None,
            _ => {
                f.expect(Kind::Done)?;
            }
        }
        conn.send(&Frame::new(Kind::Ack, vec![]))?;
    }
}

#[cfg(test)]
#[path = "transfer_compare_tests.rs"]
mod tests;
