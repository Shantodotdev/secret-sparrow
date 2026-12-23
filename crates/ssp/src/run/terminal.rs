//! The user's terminal and the pseudo-terminal the child runs in.

use super::RunError;
use nix::{
    sys::{
        signal::{Signal, killpg, raise},
        termios::{
            OutputFlags, SetArg, SpecialCharacterIndices, Termios, cfmakeraw, tcgetattr, tcsetattr,
        },
    },
    unistd::{Pid, getpgrp, tcgetpgrp},
};
use portable_pty::{MasterPty, PtyPair, PtySize, native_pty_system};
use std::{
    fs::OpenOptions,
    io::{self, IsTerminal},
    os::{
        fd::{AsFd, AsRawFd},
        unix::fs::OpenOptionsExt,
    },
    path::PathBuf,
};

/// Whether this process may change and read the terminal on `fd` without being stopped.
pub fn in_foreground(fd: impl AsFd) -> bool {
    tcgetpgrp(fd).map_or(true, |group| group == getpgrp())
}

/// Whether ^C typed at the controlling terminal reaches this process, and so its whole group.
pub fn gets_terminal_signals() -> bool {
    std::fs::File::open("/dev/tty").is_ok_and(|tty| tcgetpgrp(tty).is_ok_and(|g| g == getpgrp()))
}

/// The user's terminal in raw mode, restored when dropped.
pub struct RawMode {
    saved: Termios,
}

impl RawMode {
    /// Puts the terminal on stdin into raw mode. `None` when stdin is not a terminal.
    pub fn enter() -> Option<Self> {
        let stdin = io::stdin();
        if !stdin.is_terminal() {
            return None;
        }
        let raw = Self { saved: tcgetattr(&stdin).ok()? };
        raw.apply();

        Some(raw)
    }

    /// Switches to raw mode again, after something else had the terminal.
    pub fn apply(&self) {
        let stdin = io::stdin();
        if in_foreground(&stdin) {
            let mut raw = self.saved.clone();
            cfmakeraw(&mut raw);
            // A terminal that is gone cannot be changed, and then nothing needs to be.
            let _ = tcsetattr(&stdin, SetArg::TCSADRAIN, &raw);
        }
    }

    /// Gives the terminal back as it was.
    pub fn restore(&self) {
        let stdin = io::stdin();
        if in_foreground(&stdin) {
            let _ = tcsetattr(&stdin, SetArg::TCSADRAIN, &self.saved);
        }
    }

    /// The bytes that ask to interrupt and to quit.
    pub fn interrupt_keys(&self) -> [Option<u8>; 2] {
        [SpecialCharacterIndices::VINTR, SpecialCharacterIndices::VQUIT]
            .map(|key| self.saved.control_chars.get(key as usize).copied())
    }

    /// The byte that asks to suspend.
    pub fn suspend_key(&self) -> Option<u8> {
        self.saved.control_chars.get(SpecialCharacterIndices::VSUSP as usize).copied()
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        self.restore();
    }
}

/// The size of the terminal on stdout.
#[allow(unsafe_code, reason = "no dependency has a safe wrapper for TIOCGWINSZ on our terminal")]
pub fn window_size() -> PtySize {
    let mut size = nix::libc::winsize { ws_row: 0, ws_col: 0, ws_xpixel: 0, ws_ypixel: 0 };
    let fd = io::stdout().as_raw_fd();
    // SAFETY: TIOCGWINSZ writes one `winsize` through the pointer, which points to a live,
    // writable `winsize` of this frame. A file descriptor that is no terminal only fails.
    let done = unsafe { nix::libc::ioctl(fd, nix::libc::TIOCGWINSZ, &raw mut size) } == 0;
    if !done {
        return PtySize::default();
    }

    PtySize {
        rows: size.ws_row,
        cols: size.ws_col,
        pixel_width: size.ws_xpixel,
        pixel_height: size.ws_ypixel,
    }
}

/// Opens a pseudo-terminal of the user's size and with the user's terminal settings. Also returns
/// the path of the end the child opens.
pub fn open_pty() -> Result<(PtyPair, PathBuf), RunError> {
    let failed =
        |what: &str| RunError::System("open a pseudo-terminal", io::Error::other(what.to_owned()));
    let pair =
        native_pty_system().openpty(window_size()).map_err(|error| failed(&error.to_string()))?;
    let path = pair.master.tty_name().ok_or_else(|| failed("it has no name"))?;

    let stdin = io::stdin();
    let settings = tcgetattr(&stdin).or_else(|_| tcgetattr(io::stdout()));
    if let Ok(mut settings) = settings {
        // Without raw mode, our terminal already turns `\n` into `\r\n`.
        if !stdin.is_terminal() {
            settings.output_flags.remove(OutputFlags::ONLCR);
        }

        let terminal = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(nix::libc::O_NOCTTY)
            .open(&path)
            .map_err(|error| RunError::System("open a pseudo-terminal", error))?;
        let _ = tcsetattr(&terminal, SetArg::TCSANOW, &settings);
    }

    Ok((pair, path))
}

/// Whether ^Z should stop the child and `ssp` together: the child's terminal would turn it into a
/// signal, the child itself is in the foreground, and it leaves that signal alone. The kernel
/// drops the signal for a process group without a parent in its session, so nothing would happen.
pub fn suspends_child(master: &dyn MasterPty, child: Pid, key: u8) -> bool {
    let signals = master.get_termios().is_some_and(|settings| {
        settings.local_flags.bits() & nix::libc::ISIG != 0
            && settings.control_chars.get(nix::libc::VSUSP) == Some(&key)
    });

    signals
        && master.process_group_leader() == Some(child.as_raw())
        && leaves_alone(child, Signal::SIGTSTP)
}

/// Whether the process neither ignores nor catches the signal.
fn leaves_alone(process: Pid, signal: Signal) -> bool {
    let Ok(status) = std::fs::read_to_string(format!("/proc/{process}/status")) else {
        return false;
    };

    !["SigIgn:", "SigCgt:"].iter().any(|field| in_mask(&status, field, signal as i32))
}

/// Whether a signal is in one of the masks of `/proc/<pid>/status`.
pub fn in_mask(status: &str, field: &str, signal: i32) -> bool {
    status
        .lines()
        .find_map(|line| line.strip_prefix(field))
        .and_then(|mask| u64::from_str_radix(mask.trim(), 16).ok())
        .is_some_and(|mask| mask & (1 << (signal - 1)) != 0)
}

/// Stops the child and then this process, and resumes both when this process is continued.
pub fn suspend(child: Pid, raw: &RawMode) {
    let _ = killpg(child, Signal::SIGSTOP);
    raw.restore();
    // Returns once the shell continues us, or at once when nothing could.
    let _ = raise(Signal::SIGTSTP);
    raw.apply();
    let _ = killpg(child, Signal::SIGCONT);
}
