//! The connection to the background agent, which is started once when it is not running.

use crate::output::Failure;
use ssp_proto::{client::Client, path::socket_path, types::ClientKind};
use std::{
    env,
    future::Future,
    os::unix::net::UnixStream,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const START_WAIT: Duration = Duration::from_secs(3);

/// Runs one command's talk with the agent. The runtime is gone when this returns, so no thread and
/// no socket outlive it.
pub fn block_on<T>(work: impl Future<Output = Result<T, Failure>>) -> Result<T, Failure> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| Failure::new("the connection to the agent could not be set up"))?
        .block_on(work)
}

/// Connects to the agent and says Hello, starting the agent through systemd if nothing listens.
pub async fn connect() -> Result<Client, Failure> {
    let socket = socket_path()?;
    if !listening(&socket) {
        start(&socket)?;
    }

    Ok(Client::connect(&socket, ClientKind::Cli).await?)
}

/// Whether something accepts connections on the agent's socket.
pub fn is_running() -> Result<bool, Failure> {
    Ok(listening(&socket_path()?))
}

fn listening(socket: &Path) -> bool {
    UnixStream::connect(socket).is_ok()
}

fn start(socket: &Path) -> Result<(), Failure> {
    let started = Command::new("systemctl")
        .args(["--user", "--no-ask-password", "start", "sspd"])
        // A relative entry would let the current folder supply the program.
        .env("PATH", absolute_path_list())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());

    let deadline = Instant::now() + START_WAIT;
    while started && Instant::now() < deadline {
        if listening(socket) {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(50));
    }

    Err(Failure::new(
        "the background agent is not running. Start it with `systemctl --user start sspd`, or run \
         `sspd` in another terminal.",
    ))
}

/// `PATH` without empty and relative entries.
pub fn absolute_path_list() -> std::ffi::OsString {
    let path = env::var_os("PATH").unwrap_or_default();
    let absolute = env::split_paths(&path).filter(|entry| entry.is_absolute());

    env::join_paths(absolute).unwrap_or_default()
}
