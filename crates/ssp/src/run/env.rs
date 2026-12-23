//! The environment of the child.

use super::RunError;
use ssp_core::model::env::{check_key_name, check_value};
use ssp_proto::types::NamedValue;
use std::{
    ffi::{CStr, OsStr, OsString},
    os::unix::{ffi::OsStrExt, process::CommandExt},
    path::Path,
    process::Command,
};
use zeroize::Zeroizing;

/// Names the real file of `--file`.
pub const ENV_FILE_VAR: &str = "SSP_ENV_FILE";

/// One `NAME=value` entry with its closing zero byte, wiped when dropped.
pub struct Entry(Zeroizing<Vec<u8>>);

impl AsRef<CStr> for Entry {
    fn as_ref(&self) -> &CStr {
        // `entry` is the only constructor and leaves exactly one zero byte, at the end.
        CStr::from_bytes_with_nul(&self.0).unwrap_or_default()
    }
}

impl Entry {
    fn pair(&self) -> (&[u8], &[u8]) {
        split(self.as_ref().to_bytes())
    }
}

/// The child's variables.
pub struct Environment(Vec<Entry>);

impl Environment {
    /// The environment of this process with the plain variables and then the values set.
    ///
    /// Fails for a name that could take over the command, such as `LD_PRELOAD`, and for a value
    /// an environment cannot hold.
    pub fn new(values: &[NamedValue], vars: &[(String, String)]) -> Result<Self, RunError> {
        for value in values {
            check_key_name(&value.name)
                .and_then(|()| check_value(&value.value))
                .map_err(|error| RunError::Invalid(error.to_string()))?;
        }

        let inherited = std::env::vars_os().map(|(name, value)| entry(&name, &value));
        let mut environment = Self(inherited.collect::<Result<Vec<_>, _>>()?);
        for (name, value) in vars {
            environment.set(name.as_ref(), value.as_ref())?;
        }
        for value in values {
            environment.set(value.name.as_ref(), value.value.expose().as_ref())?;
        }

        Ok(environment)
    }

    /// Sets a variable, replacing one of the same name.
    pub fn set(&mut self, name: &OsStr, value: &OsStr) -> Result<(), RunError> {
        let new = entry(name, value)?;
        self.0.retain(|old| old.pair().0 != name.as_bytes());
        self.0.push(new);

        Ok(())
    }

    /// The entries, for `posix_spawn`.
    pub fn entries(&self) -> &[Entry] {
        &self.0
    }

    /// Replaces this process with the program. Returns only when that failed.
    pub fn exec(&self, program: &Path, argv: &[OsString]) -> RunError {
        let pairs = self.0.iter().map(|entry| {
            let (name, value) = entry.pair();
            (OsStr::from_bytes(name), OsStr::from_bytes(value))
        });
        let error = Command::new(program).args(argv.iter().skip(1)).env_clear().envs(pairs).exec();

        RunError::start(program, error)
    }
}

/// Splits an entry at the first `=` after its first byte.
fn split(entry: &[u8]) -> (&[u8], &[u8]) {
    let at = entry.iter().skip(1).position(|byte| *byte == b'=').map(|found| found + 1);
    match at.and_then(|at| Some((entry.get(..at)?, entry.get(at + 1..)?))) {
        Some(parts) => parts,
        None => (entry, &[]),
    }
}

fn entry(name: &OsStr, value: &OsStr) -> Result<Entry, RunError> {
    let (name, value) = (name.as_bytes(), value.as_bytes());
    let bad_name = name.is_empty() || name.iter().skip(1).any(|byte| *byte == b'=');
    if bad_name || name.contains(&0) || value.contains(&0) {
        return Err(RunError::Invalid("a variable holds a zero byte or a bad name".into()));
    }

    // Sized up front, so the value is never moved and left behind.
    let mut bytes = Zeroizing::new(Vec::with_capacity(name.len() + value.len() + 2));
    for part in [name, b"=", value, b"\0"] {
        bytes.extend_from_slice(part);
    }

    Ok(Entry(bytes))
}
