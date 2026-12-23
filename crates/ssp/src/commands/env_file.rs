//! Reading env files.

use crate::{
    output::{Failure, escape},
    project::shown,
};
use ssp_core::{
    SecretText,
    dotenv::{self, Parsed},
};
use std::path::Path;

/// The largest env file read. A bigger one could not be sent to the agent anyway.
const MAX_LEN: u64 = 512 * 1024;

/// Reads and parses a file. A symlink or anything but a plain file is refused.
pub fn read(path: &Path) -> Result<Parsed, Failure> {
    let data = ssp_core::files::read_limited(path, MAX_LEN)
        .map_err(|error| Failure::new(escape(&error.to_string())))?;
    let text = std::str::from_utf8(&data)
        .map_err(|_| Failure::new(format!("{} is not text", shown(path))))?;

    dotenv::parse(&SecretText::from(text)).map_err(|error| Failure::new(escape(&error.to_string())))
}
