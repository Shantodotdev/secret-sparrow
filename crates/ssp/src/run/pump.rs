//! Carries the child's output to ours through the masker, and passes signals on.

use super::{
    RunError, child,
    env::Environment,
    terminal::{self, RawMode},
};
use crate::mask::Masker;
use nix::{
    errno::Errno,
    sys::signal::{Signal, kill, killpg, raise},
    unistd::Pid,
};
use portable_pty::MasterPty;
use signal_hook::{
    consts::signal::{
        SIGCONT, SIGHUP, SIGINT, SIGQUIT, SIGTERM, SIGTSTP, SIGUSR1, SIGUSR2, SIGWINCH,
    },
    iterator::Signals,
};
use ssp_proto::types::NamedValue;
use std::{
    ffi::OsString,
    io::{self, IsTerminal, Read, Write},
    os::fd::{AsFd, AsRawFd, BorrowedFd},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError, sync_channel},
    },
    thread,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

/// How long the output must pause before a very short held start of a value is shown.
const IDLE: Duration = Duration::from_millis(30);

/// After the child ended, how long a silence ends the wait for programs it left behind.
const QUIET_AFTER_END: Duration = Duration::from_secs(1);

/// After the child ended, how long and how much is read from such programs at most.
const WAIT_AFTER_END: Duration = Duration::from_secs(5);
const BYTES_AFTER_END: usize = 64 * 1024 * 1024;

const CHUNK: usize = 64 * 1024;

/// How the child is connected.
pub enum Mode {
    /// Stdout is a terminal, so the child gets a pseudo-terminal.
    Terminal,
    /// Stdout and stderr go through pipes.
    Pipes,
    /// Unmasked, so the child has our streams.
    Inherit,
}

impl Mode {
    pub fn choose(masked: bool) -> Self {
        if !masked {
            return Self::Inherit;
        }
        let stdin = io::stdin();
        // A background job must not take over the terminal.
        let usable = !stdin.is_terminal() || terminal::in_foreground(&stdin);

        if io::stdout().is_terminal() && usable { Self::Terminal } else { Self::Pipes }
    }
}

/// Whether the signal asks to end.
pub const fn ends(signal: i32) -> bool {
    matches!(signal, SIGINT | SIGTERM | SIGHUP | SIGQUIT)
}

/// Starts to catch the signals the run passes on. One that our caller set to be ignored, such as
/// SIGHUP under `nohup`, stays ignored for us and the child.
pub fn signals(mode: &Mode) -> Result<Signals, RunError> {
    let mut wanted = vec![SIGINT, SIGTERM, SIGHUP, SIGQUIT, SIGUSR1, SIGUSR2];
    if matches!(mode, Mode::Terminal) {
        wanted.extend([SIGWINCH, SIGCONT]);
        // In raw mode ^Z is a byte. Otherwise it stops us, and the child must stop too.
        if !io::stdin().is_terminal() {
            wanted.push(SIGTSTP);
        }
    }
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    wanted.retain(|signal| !terminal::in_mask(&status, "SigIgn:", *signal));

    Signals::new(wanted).map_err(|error| RunError::System("catch signals", error))
}

enum Event {
    Output(usize, Zeroizing<Vec<u8>>),
    Closed(usize),
    Ended,
    Signal(i32),
    /// The suspend key was typed. The answer says whether it was used up.
    SuspendKey(u8, SyncSender<bool>),
}

/// One stream from the child to one of ours.
struct Stream {
    masker: Masker,
    to_stderr: bool,
    open: bool,
    /// Set when we can no longer write, so the reader closes its end.
    broken: Arc<AtomicBool>,
    last: Instant,
}

impl Stream {
    fn new(masker: Masker, to_stderr: bool) -> Self {
        let broken = Arc::default();
        Self { masker, to_stderr, open: true, broken, last: Instant::now() }
    }

    fn write(&self, data: &[u8]) {
        if data.is_empty() || self.broken.load(Ordering::Relaxed) {
            return;
        }
        let written = if self.to_stderr {
            write_all(io::stderr().as_fd(), data)
        } else {
            write_all(io::stdout().as_fd(), data)
        };
        // A reader that went away, such as `head`, ends the stream without a word.
        if written.is_err() {
            self.broken.store(true, Ordering::Relaxed);
        }
    }
}

/// Writes everything at once, also to a descriptor someone set to not block.
fn write_all(fd: BorrowedFd<'_>, mut data: &[u8]) -> nix::Result<()> {
    while !data.is_empty() {
        match nix::unistd::write(fd, data) {
            Ok(written) => data = data.get(written..).unwrap_or_default(),
            Err(Errno::EINTR) => {}
            Err(Errno::EAGAIN) => thread::sleep(Duration::from_millis(2)),
            Err(errno) => return Err(errno),
        }
    }

    Ok(())
}

/// What the pseudo-terminal mode keeps open.
struct Terminal {
    master: Box<dyn MasterPty + Send>,
    raw: Option<RawMode>,
}

/// How a run ended, once the terminal is as it was.
pub struct Outcome {
    pub end: child::End,
    /// ^C or ^\ was typed into the child's terminal, so only the child got the signal of it.
    pub typed: bool,
}

/// Starts the child and returns how it ended once it and its output have.
pub fn run(
    mode: &Mode,
    signals: Signals,
    program: &Path,
    argv: &[OsString],
    env: Environment,
    values: &[NamedValue],
) -> Result<Outcome, RunError> {
    let (events, received) = sync_channel(16);
    let mut streams = Vec::new();
    let mut readers: Vec<Box<dyn Read + Send>> = Vec::new();
    let mut to_type = None;
    let mut terminal = None;
    let masker = matches!(mode, Mode::Terminal | Mode::Pipes).then(|| Masker::new(values));
    // Text printed before the run must not come after the child's.
    let _ = io::stdout().flush();

    let mut target = child::Streams::default();
    let mut pipes = Vec::new();
    let mut pty = None;
    let pipe_for = match mode {
        Mode::Terminal => {
            let (pair, path) = terminal::open_pty()?;
            let stdin = io::stdin().is_terminal();
            let stderr = io::stderr().is_terminal();
            target.on_terminal = [stdin, true, stderr];
            pty = Some((pair, path));
            // A stderr the user sent elsewhere stays apart.
            [false, !stderr]
        }
        Mode::Pipes => [true, true],
        Mode::Inherit => [false, false],
    };
    for (index, wanted) in pipe_for.into_iter().enumerate() {
        if !wanted {
            continue;
        }
        let (reader, writer) =
            io::pipe().map_err(|error| RunError::System("open a pipe", error))?;
        if let (Some(slot), Some(masker)) = (target.pipes.get_mut(index), &masker) {
            *slot = Some(writer.as_raw_fd());
            readers.push(Box::new(reader));
            streams.push(Stream::new(masker.clone(), index == 1));
            pipes.push(writer);
        }
    }
    target.terminal = pty.as_ref().map(|(_, path)| path.as_path());

    let pid = child::spawn(program, argv, &env, &target)?;
    drop((env, pipes));

    if let (Some((pair, _)), Some(masker)) = (pty, &masker) {
        let master = pair.master;
        drop(pair.slave);
        let failed = |error: &str| {
            RunError::System("use the pseudo-terminal", io::Error::other(error.to_owned()))
        };
        readers.push(master.try_clone_reader().map_err(|e| failed(&e.to_string()))?);
        streams.push(Stream::new(masker.clone(), false));
        if io::stdin().is_terminal() {
            to_type = Some(master.take_writer().map_err(|e| failed(&e.to_string()))?);
        }
        terminal = Some(Terminal { master, raw: RawMode::enter() });
    }

    for (index, (reader, stream)) in readers.into_iter().zip(&streams).enumerate() {
        read_output(index, reader, events.clone(), Arc::clone(&stream.broken));
    }
    let typed = Arc::new(AtomicBool::new(false));
    let raw = terminal.as_ref().and_then(|t| t.raw.as_ref());
    if let (Some(writer), Some(raw)) = (to_type, raw)
        && let Some(key) = raw.suspend_key()
    {
        let interrupts = (raw.interrupt_keys(), Arc::clone(&typed));
        forward_input(writer, key, interrupts, events.clone());
    }
    let ended = Arc::new(AtomicBool::new(false));
    forward_signals(signals, pid, mode, events.clone(), Arc::clone(&ended));
    thread::spawn(move || {
        child::wait_for_end(pid);
        ended.store(true, Ordering::SeqCst);
        let _ = events.send(Event::Ended);
    });

    carry(&received, &mut streams, terminal.as_ref(), pid);
    drop(terminal);

    Ok(Outcome { end: child::reap(pid)?, typed: typed.load(Ordering::SeqCst) })
}

/// The main loop: until the child has ended and its output is through.
fn carry(
    events: &Receiver<Event>,
    streams: &mut [Stream],
    terminal: Option<&Terminal>,
    child: Pid,
) {
    let mut ended = false;
    let mut quiet = Duration::ZERO;
    let mut waited = Duration::ZERO;
    let mut late_bytes = 0;
    let mut out = Vec::new();

    while !ended || streams.iter().any(|stream| stream.open) {
        // Only an interactive output needs the short pause release.
        let idle = terminal.and_then(|_| {
            streams
                .iter()
                .filter(|s| s.masker.pending())
                .map(|s| IDLE - s.last.elapsed().min(IDLE))
                .min()
        });
        let left = ended.then(|| {
            (QUIET_AFTER_END.saturating_sub(quiet)).min(WAIT_AFTER_END.saturating_sub(waited))
        });

        let asked = Instant::now();
        let event = match idle.into_iter().chain(left).min() {
            Some(limit) => events.recv_timeout(limit),
            None => events.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        if ended {
            quiet += asked.elapsed();
            waited += asked.elapsed();
        }

        match event {
            Ok(Event::Output(index, data)) => {
                quiet = Duration::ZERO;
                late_bytes += if ended { data.len() } else { 0 };
                if let Some(stream) = streams.get_mut(index) {
                    out.clear();
                    stream.masker.push(&data, &mut out);
                    stream.write(&out);
                    stream.last = Instant::now();
                }
            }
            Ok(Event::Closed(index)) => {
                if let Some(stream) = streams.get_mut(index) {
                    stream.open = false;
                }
            }
            Ok(Event::Ended) => ended = true,
            Ok(Event::Signal(signal)) => {
                if let Some(terminal) = terminal {
                    if signal == SIGCONT {
                        if let Some(raw) = &terminal.raw {
                            raw.apply();
                        }
                        let _ = killpg(child, Signal::SIGCONT);
                    }
                    let _ = terminal.master.resize(terminal::window_size());
                }
                // Asked to end again while only waiting for leftover programs.
                if ended && ends(signal) {
                    break;
                }
            }
            Ok(Event::SuspendKey(key, answer)) => {
                let used = terminal.is_some_and(|terminal| {
                    let used = terminal::suspends_child(terminal.master.as_ref(), child, key);
                    if let (true, Some(raw)) = (used, &terminal.raw) {
                        terminal::suspend(child, raw);
                        let _ = terminal.master.resize(terminal::window_size());
                    }
                    used
                });
                let _ = answer.send(used);
            }
            Err(RecvTimeoutError::Timeout) => {
                for stream in streams.iter_mut().filter(|s| s.last.elapsed() >= IDLE) {
                    out.clear();
                    stream.masker.idle(&mut out);
                    stream.write(&out);
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if ended
            && (quiet >= QUIET_AFTER_END
                || waited >= WAIT_AFTER_END
                || late_bytes > BYTES_AFTER_END)
        {
            break;
        }
    }

    for stream in streams {
        out.clear();
        stream.masker.finish(&mut out);
        stream.write(&out);
    }
}

fn read_output(
    index: usize,
    mut reader: Box<dyn Read + Send>,
    events: SyncSender<Event>,
    broken: Arc<AtomicBool>,
) {
    thread::spawn(move || {
        let mut buffer = Zeroizing::new(vec![0; CHUNK]);
        while !broken.load(Ordering::Relaxed) {
            let count = match reader.read(&mut buffer) {
                Ok(0) => break,
                Ok(count) => count,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            };
            let data = Zeroizing::new(buffer.get(..count).unwrap_or_default().to_vec());
            if events.send(Event::Output(index, data)).is_err() {
                return;
            }
        }
        // Dropping the reader now makes the child's next write fail, as it would without us.
        drop(reader);
        let _ = events.send(Event::Closed(index));
    });
}

/// Sends what the user types to the child's terminal, and notes when an interrupt key was typed.
fn forward_input(
    mut writer: Box<dyn Write + Send>,
    suspend_key: u8,
    (interrupt_keys, interrupted): ([Option<u8>; 2], Arc<AtomicBool>),
    events: SyncSender<Event>,
) {
    thread::spawn(move || {
        let mut buffer = Zeroizing::new(vec![0; 4096]);
        loop {
            let count = match nix::unistd::read(io::stdin(), &mut buffer) {
                Ok(0) => break,
                Ok(count) => count,
                Err(Errno::EINTR) => continue,
                Err(Errno::EAGAIN) => {
                    thread::sleep(Duration::from_millis(10));
                    continue;
                }
                Err(_) => break,
            };
            let typed = buffer.get(..count).unwrap_or_default();
            if typed.iter().any(|byte| interrupt_keys.contains(&Some(*byte))) {
                interrupted.store(true, Ordering::SeqCst);
            }

            for part in typed.split_inclusive(|byte| *byte == suspend_key) {
                let mut part = part;
                if let Some((last, before)) = part.split_last()
                    && *last == suspend_key
                {
                    if writer.write_all(before).is_err() {
                        return;
                    }
                    let (answer, used) = sync_channel(1);
                    if events.send(Event::SuspendKey(suspend_key, answer)).is_err() {
                        return;
                    }
                    let kept = !used.recv().unwrap_or(false);
                    part = if kept { std::slice::from_ref(last) } else { &[] };
                }
                if writer.write_all(part).is_err() {
                    return;
                }
            }
        }
        // Dropping the writer would type an end of input into the child.
        std::mem::forget(writer);
    });
}

/// Passes signals to the child from their own thread, so that a slow reader of our output cannot
/// delay them.
fn forward_signals(
    mut signals: Signals,
    child: Pid,
    mode: &Mode,
    events: SyncSender<Event>,
    ended: Arc<AtomicBool>,
) {
    let own_session = matches!(mode, Mode::Terminal);
    thread::spawn(move || {
        for number in signals.forever() {
            let running = !ended.load(Ordering::SeqCst);
            if running && number == SIGTSTP {
                // The terminal stopped our group only. The child is in its own session.
                let _ = killpg(child, Signal::SIGSTOP);
                let _ = raise(Signal::SIGSTOP);
                let _ = killpg(child, Signal::SIGCONT);
                continue;
            }
            if running
                && !matches!(number, SIGWINCH | SIGCONT)
                && let Ok(signal) = Signal::try_from(number)
            {
                let from_keys = matches!(signal, Signal::SIGINT | Signal::SIGQUIT);
                if own_session {
                    let _ = killpg(child, signal);
                } else if !(from_keys && terminal::gets_terminal_signals()) {
                    let _ = kill(child, signal);
                }
            }
            // Signals to pass on must keep flowing while the main loop is stuck on a slow reader
            // of our output, so only the terminal's size and state wait for room.
            let gone = if matches!(number, SIGWINCH | SIGCONT) {
                events.send(Event::Signal(number)).is_err()
            } else {
                matches!(events.try_send(Event::Signal(number)), Err(TrySendError::Disconnected(_)))
            };
            if gone {
                return;
            }
        }
    });
}
