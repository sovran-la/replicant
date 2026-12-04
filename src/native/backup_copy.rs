//! Copying into and removing from a backup run: a copy is whole or not
//! there at all, with its modes, mtimes and link targets.

use super::super::temp_name;
use crate::Result;
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// Copy `from` to `to`, whole or not at all: under a temporary name there, and
/// renamed once it is finished. `home_backup::kept` skips temporary names.
pub(super) fn copy_whole(from: &Path, to: &Path) -> io::Result<()> {
    let name = to.file_name().map(|n| n.to_string_lossy());
    let temp = to.with_file_name(temp_name(&name.unwrap_or_default()));
    let _ = remove_tree(&temp);
    let copied = copy_tree(from, &temp).and_then(|()| fs::rename(&temp, to));
    if copied.is_err() {
        let _ = remove_tree(&temp);
    }
    copied
}

/// Whether a path in a run's directory is a temporary name, or under one: a
/// copy that did not finish, which is not something the run kept.
pub fn is_unfinished(rel: &str) -> bool {
    rel.split('/').any(super::super::is_temp)
}

/// Copy a file, link or directory tree with its modes and file mtimes.
pub fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(from)?;
    let ft = meta.file_type();
    if ft.is_symlink() {
        std::os::unix::fs::symlink(fs::read_link(from)?, to)?;
    } else if ft.is_dir() {
        fs::create_dir(to)?;
        for e in fs::read_dir(from)? {
            let e = e?;
            copy_tree(&e.path(), &to.join(e.file_name()))?;
        }
        fs::set_permissions(to, fs::Permissions::from_mode(meta.permissions().mode()))?;
    } else if !ft.is_file() {
        // Copying a FIFO would block for a writer that never comes.
        return Err(io::Error::other(format!(
            "{} is a socket, FIFO or device",
            from.display()
        )));
    } else {
        fs::copy(from, to)?;
        // Read-only is enough: the owner may set times on any mode.
        let f = fs::File::open(to)?;
        f.set_times(fs::FileTimes::new().set_modified(meta.modified()?))?;
        super::super::fsync(&f)?;
    }
    Ok(())
}

/// Remove a file, link or directory tree; a missing path is no error.
pub fn remove_tree(abs: &Path) -> Result<()> {
    match fs::symlink_metadata(abs) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
        Ok(m) if m.is_dir() => Ok(fs::remove_dir_all(abs)?),
        Ok(_) => Ok(fs::remove_file(abs)?),
    }
}
