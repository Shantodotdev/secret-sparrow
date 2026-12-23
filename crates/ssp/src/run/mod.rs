//! Runs a command with a project's values in its environment, and masks them in its output.
//!
//! The values go into the child's environment only, never on a command line and never into the
//! environment of `ssp` itself.
//!
//! - Unmasked, without `--file`: the program replaces `ssp`.
//! - Masked, on a terminal: the child runs in a pseudo-terminal in its own session. ^C, ^\ and ^Z
//!   go through that terminal. ^Z typed while the program itself is in the foreground and does
//!   nothing special about it stops the program and `ssp` together, as without `ssp`; `fg` resumes
//!   both. A program that handles ^Z by itself and then tries to stop (some editors) is not
//!   stopped. A shell inside does its own job control.
//! - Otherwise: stdout and stderr go through pipes, stdin is left as it is, and the child stays in
//!   the process group of `ssp`. A SIGINT or SIGQUIT sent only to `ssp` while it is the
//!   foreground job of a terminal is taken for ^C, which the child already got, and not passed on.

mod child;
mod env;
mod files;
mod harden;
mod pump;
mod terminal;
#[cfg(test)]
mod tests;

pub use harden::harden;

use nix::{
    sys::signal::{Signal, killpg},
    unistd::getpgrp,
};
use ssp_proto::types::NamedValue;
use std::{
    ffi::{OsStr, OsString},
    io,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

/// Everything one run needs.
pub struct RunPlan {
    /// The command. The first word is the program's absolute path, see [`resolve_program`].
    pub argv: Vec<OsString>,
    /// The secret values to set.
    pub values: Vec<NamedValue>,
    /// Whether the values are replaced in the output.
    pub masked: bool,
    /// Where `--file` wants an env file for the duration of the run.
    pub env_file: Option<PathBuf>,
    /// Plain variables to set, such as `SSP_STAGE`. A value of the same name wins.
    pub vars: Vec<(String, String)>,
}

/// Why a command did not run.
#[derive(Debug, thiserror::Error)]
pub enum RunError {
    /// No such program.
    #[error("{}: command not found", .0.display())]
    NotFound(PathBuf),
    /// The program is there but cannot be run.
    #[error("{}: cannot be run: {}", .0.display(), .1)]
    NotExecutable(PathBuf, io::Error),
    /// The plan itself is not usable.
    #[error("{0}")]
    Invalid(String),
    /// The env file of `--file` could not be set up.
    #[error("{0}")]
    EnvFile(String),
    /// Something the run needs from the system failed.
    #[error("could not {0}: {1}")]
    System(&'static str, io::Error),
}

impl RunError {
    /// The exit code for `ssp`: 127 when the program is not found, 126 when it cannot be run.
    pub const fn exit_code(&self) -> i32 {
        match self {
            Self::NotFound(_) => 127,
            Self::NotExecutable(..) => 126,
            Self::Invalid(_) | Self::EnvFile(_) | Self::System(..) => 1,
        }
    }

    fn system(what: &'static str) -> impl FnOnce(nix::errno::Errno) -> Self {
        move |errno| Self::System(what, errno.into())
    }

    /// The error for a program that did not start.
    fn start(program: &Path, error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::NotFound => Self::NotFound(program.to_owned()),
            _ => Self::NotExecutable(program.to_owned(), error),
        }
    }
}

/// Runs the command of the plan and returns the exit code for `ssp` to exit with: the program's
/// own, or 128 plus the signal that ended it. When SIGINT or SIGQUIT ended the program, it does
/// not return: `ssp` ends by the same signal.
///
/// Blocks until the program ends. Call it at most once, as the last thing the process does,
/// because a thread may still be reading the terminal when it returns. Without masking and
/// `--file` it does not return at all when the program starts.
pub fn run(plan: RunPlan) -> Result<i32, RunError> {
    files::sweep();

    let Some(program) = plan.argv.first().map(PathBuf::from) else {
        return Err(RunError::Invalid("there is no command to run".into()));
    };
    if !program.is_absolute() {
        return Err(RunError::Invalid("the program's path is not absolute".into()));
    }
    let mut env = env::Environment::new(&plan.values, &plan.vars)?;

    if !plan.masked && plan.env_file.is_none() {
        return Err(env.exec(&program, &plan.argv));
    }

    let mode = pump::Mode::choose(plan.masked);
    // Registered before the env file exists, so that no signal can leave it behind.
    let mut signals = pump::signals(&mode)?;
    let env_file = match &plan.env_file {
        Some(path) => Some(files::EnvFile::create(path, &plan.values)?),
        None => None,
    };
    if let Some(file) = &env_file {
        env.set(env::ENV_FILE_VAR.as_ref(), file.target().as_os_str())?;
    }
    if let Some(signal) = signals.pending().find(|signal| pump::ends(*signal)) {
        return Ok(128 + signal);
    }

    let outcome = pump::run(&mode, signals, &program, &plan.argv, env, &plan.values);
    drop(env_file);

    let outcome = outcome?;
    if let Some(signal @ (Signal::SIGINT | Signal::SIGQUIT)) = outcome.end.signal {
        die_of(signal, outcome.typed);
    }

    Ok(outcome.end.code)
}

/// Ends this process by the signal that ended the child, so that a shell around it stops too. Call
/// it only after everything is cleaned up. Returns when the signal is one our caller ignores.
///
/// A key typed into the child's terminal reached the child only. `typed` sends the signal to our
/// whole process group, as the user's terminal would have done.
fn die_of(signal: Signal, typed: bool) {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    if terminal::in_mask(&status, "SigIgn:", signal as i32) {
        return;
    }
    if typed && terminal::gets_terminal_signals() {
        let _ = killpg(getpgrp(), signal);
    }
    let _ = signal_hook::low_level::emulate_default_handler(signal as i32);
}

/// Finds a program the way `execvp` does, and returns its absolute path. Symlinks are kept as
/// they are, because some programs choose what to do by the name they are called with.
pub fn resolve_program(name: &OsStr) -> Result<PathBuf, RunError> {
    if name.as_bytes().contains(&b'/') {
        return check_program(Path::new(name));
    }
    if name.is_empty() {
        return Err(RunError::NotFound(PathBuf::new()));
    }

    let path = std::env::var_os("PATH").unwrap_or_else(|| "/usr/local/bin:/usr/bin:/bin".into());
    let mut refused = None;
    for folder in std::env::split_paths(&path) {
        let folder = if folder.as_os_str().is_empty() { PathBuf::from(".") } else { folder };
        match check_program(&folder.join(name)) {
            Ok(found) => return Ok(found),
            Err(error @ RunError::NotExecutable(..)) => {
                refused.get_or_insert(error);
            }
            Err(_) => {}
        }
    }

    Err(refused.unwrap_or_else(|| RunError::NotFound(name.into())))
}

/// Checks that the path is a file this user can run, and makes it absolute.
fn check_program(path: &Path) -> Result<PathBuf, RunError> {
    let info = std::fs::metadata(path).map_err(|error| RunError::start(path, error))?;
    let denied = || RunError::NotExecutable(path.into(), io::ErrorKind::PermissionDenied.into());
    if !info.is_file() {
        return Err(denied());
    }
    nix::unistd::access(path, nix::unistd::AccessFlags::X_OK).map_err(|_| denied())?;

    std::path::absolute(path).map_err(|error| RunError::start(path, error))
}
