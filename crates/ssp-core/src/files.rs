//! Reading and writing private files: mode 0600, atomic, bounded, and never through a symlink.

use crate::{Error, Result};
use nix::unistd::Uid;
use std::{
    fs::{self, DirBuilder, File, OpenOptions, Permissions},
    io::{Read, Seek, SeekFrom, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};
use zeroize::Zeroizing;

/// The id of the user this process acts as.
pub fn own_uid() -> u32 {
    Uid::effective().as_raw()
}

/// Creates a folder only this user can open, or checks an existing one.
///
/// Fails when the path is a symlink or belongs to someone else, because whoever controls the
/// folder controls what is read from it.
pub fn private_dir(path: &Path) -> Result<()> {
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
        .map_err(|error| Error::io(format!("create {}", path.display()), error))?;

    let info = fs::symlink_metadata(path)
        .map_err(|error| Error::io(format!("inspect {}", path.display()), error))?;
    if !info.is_dir() || info.uid() != own_uid() {
        return Err(Error::invalid(format!("{} is not a folder you own", path.display())));
    }
    if info.permissions().mode() & 0o077 != 0 {
        fs::set_permissions(path, Permissions::from_mode(0o700))
            .map_err(|error| Error::io(format!("restrict {}", path.display()), error))?;
    }

    Ok(())
}

/// Opens a regular file for reading without following a symlink in its last part.
pub fn open_regular(path: &Path) -> Result<File> {
    let file = OpenOptions::new()
        .read(true)
        // Without O_NONBLOCK, opening a named pipe would wait forever.
        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK | nix::libc::O_CLOEXEC)
        .open(path)
        .map_err(|error| Error::io(format!("open {}", path.display()), error))?;
    let info =
        file.metadata().map_err(|error| Error::io(format!("inspect {}", path.display()), error))?;
    if !info.is_file() {
        return Err(Error::invalid(format!("{} is not a regular file", path.display())));
    }

    Ok(file)
}

/// Reads a whole file of at most `limit` bytes into memory that is wiped when dropped.
pub fn read_limited(path: &Path, limit: u64) -> Result<Zeroizing<Vec<u8>>> {
    let file = open_regular(path)?;
    let size = file
        .metadata()
        .map_err(|error| Error::io(format!("inspect {}", path.display()), error))?
        .len();
    let too_large = || Error::invalid(format!("{} is larger than allowed", path.display()));
    if size > limit {
        return Err(too_large());
    }

    // The capacity covers the whole file, so the buffer never moves and leaves a copy behind.
    let capacity = usize::try_from(size).map_err(|_| too_large())? + 1;
    let mut data = Zeroizing::new(Vec::with_capacity(capacity));
    file.take(size + 1)
        .read_to_end(&mut data)
        .map_err(|error| Error::io(format!("read {}", path.display()), error))?;
    if data.len() as u64 > size {
        return Err(Error::invalid(format!("{} changed while it was read", path.display())));
    }

    Ok(data)
}

/// New content for a file, already synced to disk under a temporary name beside it. It is removed
/// when dropped without [`Prepared::replace`].
pub struct Prepared {
    file: tempfile::NamedTempFile,
    path: PathBuf,
}

/// Writes new content next to a file without touching the file yet.
pub fn prepare(path: &Path, data: &[u8]) -> Result<Prepared> {
    let folder = path
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .ok_or_else(|| Error::invalid("the file has no folder"))?;
    let failed = |error| Error::io(format!("write {}", path.display()), error);

    let mut file = tempfile::Builder::new()
        .prefix(".ssp-")
        .permissions(Permissions::from_mode(0o600))
        .tempfile_in(folder)
        .map_err(failed)?;
    file.write_all(data).map_err(failed)?;
    file.as_file().sync_all().map_err(failed)?;

    Ok(Prepared { file, path: path.to_owned() })
}

impl Prepared {
    /// Puts the new content in place in one step. A symlink there is replaced, never followed.
    pub fn replace(self) -> Result<()> {
        let failed = |error| Error::io(format!("write {}", self.path.display()), error);
        self.file.persist(&self.path).map_err(|error| failed(error.error))?;

        self.path
            .parent()
            .map_or(Ok(()), |folder| File::open(folder).and_then(|folder| folder.sync_all()))
            .map_err(failed)
    }
}

/// Replaces a file in one step: writes a temporary file next to it, syncs it and renames it.
///
/// A symlink at `path` is replaced, never followed.
pub fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    prepare(path, data)?.replace()
}

/// Overwrites a file with zeros and removes it.
///
/// This is best effort: SSDs and copy-on-write file systems can keep old blocks.
pub fn shred(path: &Path) -> Result<()> {
    let failed = |error| Error::io(format!("remove {}", path.display()), error);
    let mut file = OpenOptions::new()
        .write(true)
        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK | nix::libc::O_CLOEXEC)
        .open(path)
        .map_err(failed)?;
    let info = file.metadata().map_err(failed)?;
    if !info.is_file() {
        return Err(Error::invalid(format!("{} is not a regular file", path.display())));
    }

    let zeros = [0; 64 * 1024];
    let mut left = info.len();
    file.seek(SeekFrom::Start(0)).map_err(failed)?;
    while left > 0 {
        let step = usize::try_from(left).unwrap_or(zeros.len()).min(zeros.len());
        file.write_all(zeros.get(..step).unwrap_or(&zeros)).map_err(failed)?;
        left -= step as u64;
    }
    file.sync_all().map_err(failed)?;

    fs::remove_file(path).map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn written_files_are_private_and_replace_a_symlink() {
        let folder = tempfile::tempdir().unwrap();
        let (target, path) = (folder.path().join("target"), folder.path().join("vault"));
        fs::write(&target, "untouched").unwrap();
        symlink(&target, &path).unwrap();

        write_atomic(&path, b"data").unwrap();

        assert_eq!(fs::read_to_string(&target).unwrap(), "untouched");
        let info = fs::symlink_metadata(&path).unwrap();
        assert!(info.is_file());
        assert_eq!(info.permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn reading_refuses_symlinks_pipes_and_large_files() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("file");
        fs::write(&path, [1; 100]).unwrap();
        let link = folder.path().join("link");
        symlink(&path, &link).unwrap();
        let pipe = folder.path().join("pipe");
        nix::unistd::mkfifo(&pipe, nix::sys::stat::Mode::S_IRUSR).unwrap();

        assert_eq!(read_limited(&path, 100).unwrap().len(), 100);
        assert!(read_limited(&path, 99).is_err());
        assert!(read_limited(&link, 100).is_err());
        assert!(read_limited(&pipe, 100).is_err());
        assert!(shred(&link).is_err());
    }

    #[test]
    fn shredding_removes_the_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("export");
        fs::write(&path, vec![7; 200_000]).unwrap();
        shred(&path).unwrap();
        assert!(!path.exists());
    }
}
