//! `subscribe` on a leaf: name home, save where it is reached, and ask it
//! for the paths.

use super::Leaf;
use super::link::Link;
use crate::config::{
    Addresses, HomeEntry, LeafConfig, leaf::check_local, short_hostname, with_port,
};
use crate::daemon::wire::*;
use crate::plan::HomeLink;
use crate::{Error, Result};
use std::path::PathBuf;

impl Leaf {
    pub(super) fn subscribe(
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
pub(super) fn replace_address(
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

pub(super) fn replaced_addresses(saved: Option<&Addresses>, new: &Addresses) -> Vec<String> {
    match saved {
        Some(was) if was.iter().any(|a| !new.as_slice().contains(&a.to_string())) => {
            was.iter().map(str::to_string).collect()
        }
        _ => Vec::new(),
    }
}
