//! A leaf's daemon: the CLI's requests, relayed to home over mTLS where they
//! need home, and the leaf's own copy of its journal lines.

use super::journal::{Journal, Line};
use super::wire::*;
use crate::config::{Dirs, LeafConfig};
use crate::plan::apply::{Outcome, Progress, SyncOpts};
use crate::plan::{self, HomeLink, LeafCtx};
use crate::{Error, Result, paths};
use link::Link;

pub struct Leaf {
    pub dirs: Dirs,
    pub journal: Journal,
}

#[path = "leaf_link.rs"]
mod link;
#[path = "leaf_status.rs"]
mod status;
#[path = "leaf_subscribe.rs"]
mod subscribe;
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
                skip_files,
                same,
            } => {
                let opts = SyncOpts {
                    accept_rollback,
                    resolve,
                    skip_files,
                    same,
                    ..SyncOpts::default()
                };
                self.planning(&opts, |link, ctx| {
                    Ok(LocalReply::Plan(Box::new(plan::plan(
                        link, ctx, true, no_wait,
                    )?)))
                })
            }
            LocalRequest::Sync { opts } => {
                let (me, report) = self.planning(&opts, |link, ctx| {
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

    /// Run `f` with the link to home, as this host, and the plan context,
    /// which takes from `opts` what the person told this sync so far
    /// (`--accept-rollback`, answers, skips, what was found the same), so a
    /// dry run plans what the sync would.
    fn planning<T>(
        &self,
        opts: &SyncOpts,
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
                accept_rollback: &opts.accept_rollback,
                resolve: &opts.resolve,
                skip_files: &opts.skip_files,
                same: opts.same.as_deref(),
            },
        )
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
