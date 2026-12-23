//! Starting the child and waiting for it, without `unsafe`.

use super::{RunError, env::Environment};
use nix::{
    fcntl::OFlag,
    spawn::{PosixSpawnAttr, PosixSpawnFileActions, PosixSpawnFlags, posix_spawn},
    sys::{
        signal::{SigSet, Signal},
        stat::Mode,
        wait::{Id, WaitPidFlag, WaitStatus, waitid, waitpid},
    },
    unistd::Pid,
};
use std::{
    ffi::{CString, OsString},
    os::{fd::RawFd, unix::ffi::OsStrExt},
    path::Path,
};

/// Where the child's standard streams go. `None` leaves a stream as it is.
#[derive(Default)]
pub struct Streams<'a> {
    /// The pseudo-terminal to open. The child gets its own session with it as controlling
    /// terminal.
    pub terminal: Option<&'a Path>,
    /// Which of the three streams are that terminal.
    pub on_terminal: [bool; 3],
    /// The write ends of the pipes for stdout and stderr.
    pub pipes: [Option<RawFd>; 2],
}

/// Starts the program.
pub fn spawn(
    program: &Path,
    argv: &[OsString],
    env: &Environment,
    streams: &Streams<'_>,
) -> Result<Pid, RunError> {
    let arguments = argv
        .iter()
        .map(|argument| CString::new(argument.as_bytes()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| RunError::Invalid("an argument holds a zero byte".into()))?;

    let failed = RunError::system("prepare the program");
    let prepare = || -> nix::Result<(PosixSpawnAttr, PosixSpawnFileActions)> {
        let mut attr = PosixSpawnAttr::init()?;
        let mut flags = PosixSpawnFlags::POSIX_SPAWN_SETSIGDEF;
        let mut actions = PosixSpawnFileActions::init()?;

        // Rust ignores SIGPIPE, and a program expects the usual behavior.
        let mut defaults = SigSet::empty();
        defaults.add(Signal::SIGPIPE);
        attr.set_sigdefault(&defaults)?;

        if let Some(terminal) = streams.terminal {
            flags |= PosixSpawnFlags::from_bits_retain(nix::libc::POSIX_SPAWN_SETSID.into());
            // The new session has no terminal yet, so the first one it opens becomes its
            // controlling terminal.
            let mut opened = None;
            for (stream, wanted) in (0..).zip(streams.on_terminal) {
                if !wanted {
                    continue;
                }
                match opened {
                    None => {
                        actions.add_open(stream, terminal, OFlag::O_RDWR, Mode::empty())?;
                        opened = Some(stream);
                    }
                    Some(first) => actions.add_dup2(first, stream)?,
                }
            }
        }
        for (stream, pipe) in (1..).zip(streams.pipes) {
            if let Some(pipe) = pipe {
                actions.add_dup2(pipe, stream)?;
            }
        }
        attr.set_flags(flags)?;

        Ok((attr, actions))
    };
    let (attr, actions) = prepare().map_err(failed)?;

    posix_spawn(program, &actions, &attr, &arguments, env.entries())
        .map_err(|errno| RunError::start(program, errno.into()))
}

/// Blocks until the child has ended, but leaves it to [`reap`], so its id is not used again
/// while signals may still be sent to it.
pub fn wait_for_end(child: Pid) {
    while waitid(Id::Pid(child), WaitPidFlag::WEXITED | WaitPidFlag::WNOWAIT)
        == Err(nix::errno::Errno::EINTR)
    {}
}

/// How the child ended.
pub struct End {
    /// The exit code to pass on.
    pub code: i32,
    /// The signal that killed it, when one did.
    pub signal: Option<Signal>,
}

/// Collects the ended child.
pub fn reap(child: Pid) -> Result<End, RunError> {
    loop {
        match waitpid(child, None) {
            Ok(WaitStatus::Exited(_, code)) => return Ok(End { code, signal: None }),
            Ok(WaitStatus::Signaled(_, signal, _)) => {
                return Ok(End { code: 128 + signal as i32, signal: Some(signal) });
            }
            Ok(_) | Err(nix::errno::Errno::EINTR) => {}
            Err(errno) => return Err(RunError::system("wait for the program")(errno)),
        }
    }
}
