//! Where the socket is.

use crate::{ErrorCode, ProtoError};
use std::{env, path::PathBuf};

/// The folder for the socket and temporary files: `$XDG_RUNTIME_DIR/secret-sparrow`.
///
/// Fails when `XDG_RUNTIME_DIR` is not set or not absolute, because no other place is private to
/// the user and kept in memory only.
pub fn runtime_dir() -> Result<PathBuf, ProtoError> {
    env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .map(|path| path.join("secret-sparrow"))
        .ok_or_else(|| ProtoError::new(ErrorCode::Io, "XDG_RUNTIME_DIR is not set to a folder"))
}

/// The agent's socket.
pub fn socket_path() -> Result<PathBuf, ProtoError> {
    Ok(runtime_dir()?.join("sspd.sock"))
}
