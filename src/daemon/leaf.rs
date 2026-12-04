//! A leaf's daemon: the CLI's requests, relayed to home over mTLS where they
//! need home, and the leaf's own copy of its journal lines.

use super::journal::{Journal, Line};
use super::wire::*;
use crate::config::{
    Addresses, Dirs, HomeEntry, LeafConfig, leaf::check_local, short_hostname, with_port,
};
use crate::plan::apply::{Outcome, Progress};
use crate::plan::{self, HomeLink, LeafCtx};
use crate::{Error, Result, paths};
use link::Link;
use std::path::PathBuf;

pub struct Leaf {
    pub dirs: Dirs,
    pub journal: Journal,
}

#[path = "leaf_link.rs"]
mod link;
#[path = "leaf_status.rs"]
mod status;
#[path = "leaf_sweep.rs"]
pub mod sweep;

impl Leaf {
    pub fn open(dirs: Dirs) -> Self {
        Self {
            journal: Journal::at(dirs.journal()),
            dirs,
        }
    }

    fn cfg(&self) -> Result<LeafConfig> {
        LeafConfig::load(&self.dirs.leaf())?.ok_or_else(|| {
            Error::Config(
                "this machine has no home yet; run `replicant subscribe <home> <paths...>`".into(),
            )
        })
    }

    /// Handle one CLI request. If home no longer knows `host.pem` (reissued
    /// or revoked), ask over the bootstrap for a reissued certificate and,
    /// given one, try once more: home refuses an unknown certificate before
    /// acting on anything, so the retry repeats nothing.
    /// A sync announces its units to `progress`, and stops once its abort
    /// is raised (the CLI hung up).
    pub fn handle(&self, req: LocalRequest, progress: &Progress<'_>) -> LocalAnswer {
        let first = self.dispatch(req.clone(), progress);
        match first {
            Err(e) if e.to_string().contains(super::home::UNKNOWN_CERT) => {
                match self.cfg().and_then(|cfg| self.recollect(&cfg)) {
                    Ok(true) => self.dispatch(req, progress),
                    Ok(false) => Err(e),
                    Err(c) => Err(Error::Remote(format!("{e}\nasking for a new one: {c}"))),
                }
            }
            other => other,
        }
        .map_err(|e| e.to_string())
    }

    fn dispatch(&self, req: LocalRequest, progress: &Progress<'_>) -> Result<LocalReply> {
        match req {
            LocalRequest::Ping => Ok(LocalReply::Pong {
                role: "leaf".into(),
                name: self.cfg().and_then(|c| c.name()).unwrap_or_default(),
            }),
            LocalRequest::Subscribe {
                home,
                address,
                credentials,
                paths,
                as_local,
            } => self.subscribe(home, address, credentials, paths, as_local),
            LocalRequest::Unsubscribe { paths } => {
                let mut cfg = self.cfg()?;
                let reply = self
                    .link(&cfg)?
                    .host()?
                    .call(HomeRequest::Unsubscribe { paths })?;
                let HomeReply::Unsubscribed(out) = reply else {
                    return Err(Error::Remote(format!("unexpected reply: {reply:?}")));
                };
                let gone: Vec<String> = out.removed.iter().chain(&out.carved).cloned().collect();
                cfg.as_local
                    .retain(|k, _| !gone.iter().any(|g| paths::is_within(k, g)));
                cfg.save(&self.dirs.leaf())?;
                Ok(LocalReply::Unsubscribed(out))
            }
            LocalRequest::Status => Ok(LocalReply::LeafStatus(Box::new(self.status()?))),
            LocalRequest::Fleet => {
                let cfg = self.cfg()?;
                match self.link(&cfg)?.host()?.call(HomeRequest::FleetState)? {
                    HomeReply::Fleet(f) => Ok(LocalReply::Fleet(f)),
                    other => Err(Error::Remote(format!("unexpected reply: {other:?}"))),
                }
            }
            LocalRequest::DryRun {
                no_wait,
                accept_rollback,
                resolve,
            } => self.planning(&accept_rollback, &resolve, |link, ctx| {
                Ok(LocalReply::Plan(Box::new(plan::plan(
                    link, ctx, true, no_wait,
                )?)))
            }),
            LocalRequest::Sync { opts } => {
                let (me, report) =
                    self.planning(&opts.accept_rollback, &opts.resolve, |link, ctx| {
                        // Best effort: an old backup left over costs disk, not the sync.
                        let (backup, state) = (ctx.backup_dir(), ctx.state_dir);
                        if let Err(e) =
                            sweep::sweep(&backup, state, &self.journal, ctx.me, crate::now_secs())
                        {
                            eprintln!("replicant: could not sweep old resolved-pull backups: {e}");
                        }
                        let report = plan::apply::sync_with(link, ctx, &opts, progress)?;
                        Ok((ctx.me.to_string(), report))
                    })?;
                journal_unheard(&self.journal, &me, &report.outcome);
                Ok(LocalReply::Synced(Box::new(report)))
            }
            LocalRequest::Log { filter } => Ok(LocalReply::Log {
                lines: self.journal.read(&filter)?,
            }),
            LocalRequest::Pending
            | LocalRequest::PreviewAllow { .. }
            | LocalRequest::Approve { .. }
            | LocalRequest::Reissue { .. }
            | LocalRequest::Revoke { .. } => Err(Error::Refused(
                "approve runs on home, and this machine is a leaf".into(),
            )),
            LocalRequest::Rollback { .. } => Err(Error::Refused(
                "rollback runs on home, where the backups are; this machine is a leaf".into(),
            )),
        }
    }

    /// Run `f` with the link to home, as this host, and the plan context
    /// (`accept`: `--accept-rollback`; `resolve`: the person's answers to
    /// conflicts).
    fn planning<T>(
        &self,
        accept: &[String],
        resolve: &[crate::decide::Resolution],
        f: impl FnOnce(&dyn HomeLink, LeafCtx<'_>) -> Result<T>,
    ) -> Result<T> {
        let cfg = self.cfg()?;
        let link = self.link(&cfg)?.host()?;
        let (me, hd, state) = (cfg.name()?, cfg.home_dir()?, self.dirs.state());
        f(
            &link,
            LeafCtx {
                me: &me,
                home_dir: &hd,
                cfg: &cfg,
                state_dir: &state,
                plane: plan::Plane::default(),
                accept_rollback: accept,
                resolve,
                skip_files: &[],
            },
        )
    }

    fn subscribe(
        &self,
        home: String,
        address: Vec<String>,
        credentials: Option<String>,
        raw: Vec<String>,
        as_local: Option<PathBuf>,
    ) -> Result<LocalReply> {
        let home_name = short_hostname(&home)
            .ok_or_else(|| Error::Config(format!("{home:?} is not a host name")))?;
        if let Some(local) = &as_local {
            check_local(local)?;
            if raw.len() != 1 {
                return Err(Error::Path("--as maps exactly one path".into()));
            }
        }
        let had_file = self.dirs.leaf().exists();
        let mut cfg = match LeafConfig::load(&self.dirs.leaf())? {
            Some(c) if c.home.name != home_name => {
                return Err(Error::Refused(format!(
                    "this leaf's home is {}; a leaf talks to exactly one home",
                    c.home.name
                )));
            }
            Some(c) => c,
            None => LeafConfig {
                name: None,
                home_dir: None,
                home: HomeEntry {
                    name: home_name.clone(),
                    address: Addresses::one(with_port(&home)),
                    credentials: None,
                    rsync_host: None,
                    rsync_timeout_secs: None,
                    streams: None,
                },
                as_local: Default::default(),
            },
        };
        let replaced = replace_address(&mut cfg, had_file, address)?;
        cfg.home.credentials = credentials.or(cfg.home.credentials);
        cfg.save(&self.dirs.leaf())?;

        // The list is saved before the request, so a home that is down can
        // still be named now and reached later. If the request then fails,
        // what the list replaced must still reach the terminal (review A29).
        let with_note = |e: Error| {
            if replaced.is_empty() {
                e
            } else {
                Error::Noted(
                    Box::new(e),
                    format!(
                        "--address replaced the saved list ({}); {} is now reached at: {}",
                        replaced.join(", "),
                        cfg.home.name,
                        cfg.home.address
                    ),
                )
            }
        };
        let reply = match self.link(&cfg).map_err(with_note)? {
            Link::Host(r) | Link::Bootstrap(r, _) => r
                .call(HomeRequest::Subscribe { paths: raw })
                .map_err(with_note)?,
        };
        let HomeReply::Subscribed(mut out) = reply else {
            return Err(Error::Remote(format!("unexpected reply: {reply:?}")));
        };
        if let (Some(local), Some(rel)) = (as_local, out.requested.first()) {
            cfg.as_local.insert(rel.clone(), local);
            cfg.save(&self.dirs.leaf())?;
        }
        out.addresses = cfg.home.address.iter().map(str::to_string).collect();
        out.replaced = replaced;
        Ok(LocalReply::Subscribed(out))
    }
}

/// An interruption home did not journal (it was unreachable): the leaf's
/// own journal keeps it, so the history survives home being away.
fn journal_unheard(journal: &Journal, me: &str, outcome: &Outcome) {
    if let Outcome::Interrupted {
        rel,
        why,
        journaled: false,
    } = outcome
    {
        let detail = format!("interrupted ({why}); marker kept; home did not hear of it");
        if let Err(e) = journal.append(&Line::new("sync", me, rel, detail)) {
            eprintln!("replicant: could not journal an interrupted sync: {e}");
        }
    }
}

#[cfg(test)]
#[path = "leaf_tests.rs"]
mod tests;

/// What `--address` is replacing, when it drops any address that was saved:
/// the whole saved list, so the terminal can show it. Nothing when nothing
/// was saved (a list made up from the home's name is not a list anyone
/// chose), or when every saved address is still listed.
/// `--address` replaces the whole list. What it replaced is returned, for
/// the terminal: an old command line with one address would otherwise
/// silently cost the tailnet fallback. A list made up just now from the
/// home's name (`had_file` false: no leaf.toml yet) was never saved, so
/// replacing it is not worth a word (review A28). No `--address` keeps the
/// list and replaces nothing.
fn replace_address(
    cfg: &mut LeafConfig,
    had_file: bool,
    address: Vec<String>,
) -> Result<Vec<String>> {
    if address.is_empty() {
        return Ok(Vec::new());
    }
    let new = Addresses::new(address).map_err(|why| Error::Config(format!("--address: {why}")))?;
    let was = had_file.then_some(&cfg.home.address);
    let replaced = replaced_addresses(was, &new);
    if !replaced.is_empty() {
        eprintln!(
            "replicant: --address replaces every address of {}: was {}, now {new}",
            cfg.home.name, cfg.home.address
        );
    }
    cfg.home.address = new;
    Ok(replaced)
}

fn replaced_addresses(saved: Option<&Addresses>, new: &Addresses) -> Vec<String> {
    match saved {
        Some(was) if was.iter().any(|a| !new.as_slice().contains(&a.to_string())) => {
            was.iter().map(str::to_string).collect()
        }
        _ => Vec::new(),
    }
}
