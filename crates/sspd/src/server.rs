//! The socket: who may connect, how requests are read, and the requests that wait.

use crate::{
    agent::{Agent, error},
    config::Config,
    session::Connection,
    session_events::SessionEvent,
};
use nix::{
    fcntl::{Flock, FlockArg},
    sys::stat::{Mode, umask},
};
use ssp_core::files;
use ssp_proto::{
    ErrorCode, PROTOCOL_VERSION, ProtoError, Request, RequestFrame, Response, ResponseFrame,
    frame::{self, FrameError, MAX_REQUEST_LEN, MAX_RESPONSE_LEN},
    types::*,
};
use std::{
    fs::{self, File, OpenOptions},
    io,
    os::unix::{
        fs::{FileTypeExt, MetadataExt, OpenOptionsExt},
        net::UnixStream as StdStream,
    },
    path::{Path, PathBuf},
    sync::Arc,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{
        UnixListener, UnixStream,
        unix::{OwnedReadHalf, OwnedWriteHalf},
    },
    sync::{Semaphore, mpsc, watch},
    task::JoinSet,
    time::{Instant, sleep, timeout, timeout_at},
};

const MAX_CONNECTIONS: usize = 64;

/// An agent that listens on its socket but does not serve yet.
pub struct Server {
    agent: Arc<Agent>,
    listener: UnixListener,
    socket: Socket,
}

impl Server {
    /// Prepares the folders and binds the socket with mode 0600.
    ///
    /// Fails when another agent already answers there, or when something else is in the way.
    /// Must be called inside a tokio runtime.
    pub fn bind(config: Config) -> Result<Self, String> {
        let path = config.socket.clone();
        let (socket, listener) = Socket::bind(&path)?;
        let agent = Agent::new(config).map_err(|failure| failure.to_string())?;

        Ok(Self { agent: Arc::new(agent), listener, socket })
    }

    /// Serves until `shutdown` completes, then locks and removes the socket.
    pub async fn run(
        self,
        mut events: mpsc::Receiver<SessionEvent>,
        shutdown: impl Future<Output = ()>,
    ) {
        let Self { agent, listener, socket } = self;
        let mut tasks = JoinSet::new();

        let ticking = Arc::clone(&agent);
        tasks.spawn(async move {
            loop {
                sleep(ticking.timing.tick).await;
                // Reading the state applies the deadlines.
                drop(blocking(&ticking, |agent| drop(agent.state())).await);
            }
        });
        let watching = Arc::clone(&agent);
        tasks.spawn(async move {
            while let Some(event) = events.recv().await {
                drop(blocking(&watching, |agent| agent.session_event(event)).await);
            }
        });
        tasks.spawn(accept(Arc::clone(&agent), listener));

        shutdown.await;
        tasks.shutdown().await;
        drop(blocking(&agent, |agent| agent.lock_all("the agent stopped")).await);
        drop(socket);
    }
}

/// The socket file, removed when dropped if it is still the one that was bound.
struct Socket {
    path: PathBuf,
    inode: u64,
    /// Held while the agent runs, so two agents cannot take the place of each other.
    _lock: Flock<File>,
}

impl Socket {
    fn bind(path: &Path) -> Result<(Self, UnixListener), String> {
        let folder = path.parent().ok_or("the socket path has no folder")?;
        files::private_dir(folder).map_err(|failure| failure.to_string())?;
        let failed = |failure: io::Error| format!("{}: {failure}", path.display());

        let running = || "another agent is already running".to_owned();
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_CLOEXEC)
            .open(path.with_extension("lock"))
            .map_err(failed)?;
        let lock = Flock::lock(lock, FlockArg::LockExclusiveNonblock).map_err(|_| running())?;

        if StdStream::connect(path).is_ok() {
            return Err(running());
        }
        match fs::symlink_metadata(path) {
            Ok(info) if info.file_type().is_socket() && info.uid() == files::own_uid() => {
                fs::remove_file(path).map_err(failed)?;
            }
            Ok(_) => return Err(format!("{} is in the way", path.display())),
            Err(failure) if failure.kind() == io::ErrorKind::NotFound => {}
            Err(failure) => return Err(failed(failure)),
        }

        // The mask gives the socket mode 0600 from the moment it exists.
        let previous = umask(Mode::from_bits_truncate(0o177));
        let listener = UnixListener::bind(path);
        umask(previous);
        let listener = listener.map_err(failed)?;
        let inode = fs::symlink_metadata(path).map_err(failed)?.ino();

        Ok((Self { path: path.to_owned(), inode, _lock: lock }, listener))
    }
}

impl Drop for Socket {
    fn drop(&mut self) {
        if fs::symlink_metadata(&self.path).is_ok_and(|info| info.ino() == self.inode) {
            drop(fs::remove_file(&self.path));
        }
    }
}

async fn accept(agent: Arc<Agent>, listener: UnixListener) {
    let slots = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    let mut connections = JoinSet::new();
    let mut next_id = 0;

    loop {
        let stream = match listener.accept().await {
            Ok((stream, _)) => stream,
            Err(failure) => {
                tracing::warn!("a connection could not be accepted: {failure}");
                sleep(std::time::Duration::from_millis(100)).await;
                continue;
            }
        };
        while connections.try_join_next().is_some() {}

        let Ok(slot) = Arc::clone(&slots).try_acquire_owned() else {
            tracing::warn!("a connection was dropped, too many are open");
            continue;
        };
        next_id += 1;
        let (agent, id) = (Arc::clone(&agent), next_id);
        connections.spawn(async move {
            serve(agent, stream, id).await;
            drop(slot);
        });
    }
}

/// Runs blocking work of the agent on its own thread.
async fn blocking<T: Send + 'static>(
    agent: &Arc<Agent>,
    work: impl FnOnce(&Agent) -> T + Send + 'static,
) -> Result<T, ProtoError> {
    let agent = Arc::clone(agent);
    tokio::task::spawn_blocking(move || work(&agent))
        .await
        .map_err(|_| error(ErrorCode::Internal, "the agent failed to answer"))
}

/// The process on the other end, when it runs as this user.
fn peer_pid(stream: &UnixStream) -> Option<i32> {
    let peer = stream.peer_cred().ok()?;
    if peer.uid() != files::own_uid() {
        tracing::warn!("a connection of user {} was refused", peer.uid());
        return None;
    }

    peer.pid()
}

type Incoming = mpsc::Receiver<Result<RequestFrame, FrameError>>;

/// Reads frames until the connection ends. Waiting for a frame has no limit, finishing one does.
async fn read_frames(
    agent: Arc<Agent>,
    mut stream: OwnedReadHalf,
    frames: mpsc::Sender<Result<RequestFrame, FrameError>>,
    closed: watch::Sender<bool>,
) {
    loop {
        let mut first = [0];
        if !matches!(stream.read(&mut first).await, Ok(1)) {
            break;
        }
        let mut whole = first.as_slice().chain(&mut stream);
        let read = frame::read(&mut whole, MAX_REQUEST_LEN);
        let Ok(result) = timeout(agent.timing.frame, read).await else { break };

        let failed = result.is_err();
        if frames.send(result).await.is_err() || failed {
            break;
        }
    }
    closed.send_replace(true);
}

async fn serve(agent: Arc<Agent>, stream: UnixStream, id: u64) {
    let Some(pid) = peer_pid(&stream) else { return };
    let hello_by = Instant::now() + agent.timing.hello;
    let (read, mut write) = stream.into_split();
    let (sender, mut incoming) = mpsc::channel(1);
    let (closing, mut closed) = watch::channel(false);
    let mut reader = JoinSet::new();
    reader.spawn(read_frames(Arc::clone(&agent), read, sender, closing));

    let greeted = timeout_at(hello_by, greet(&agent, &mut incoming, &mut write, pid, id));
    let Ok(Some(connection)) = greeted.await else { return };
    let connection = Arc::new(connection);

    while let Some(incoming) = incoming.recv().await {
        let request = match incoming {
            Ok(request) => request,
            Err(failure) => {
                refuse(&agent, &mut write, &failure).await;
                break;
            }
        };
        let name = request.request.name();
        let number = request.id;
        let Some(result) = answer(&agent, &connection, request, &mut closed).await else {
            break;
        };
        log(&connection, name, &result);
        if !send(&agent, &mut write, number, result).await {
            break;
        }
    }

    drop(blocking(&agent, move |agent| agent.withdraw(connection.id)).await);
}

/// Waits for `Hello`, which must be the first request, and reads who the caller is.
async fn greet(
    agent: &Arc<Agent>,
    incoming: &mut Incoming,
    write: &mut OwnedWriteHalf,
    pid: i32,
    id: u64,
) -> Option<Connection> {
    let request = match incoming.recv().await? {
        Ok(request) => request,
        Err(failure) => {
            refuse(agent, write, &failure).await;
            return None;
        }
    };
    let Request::Hello(hello) = request.request else {
        let failure = error(ErrorCode::BadRequest, "the first request must be hello");
        send(agent, write, request.id, Err(failure)).await;
        return None;
    };

    let connection =
        // Both now, because `ssp` closes itself to other processes as soon as it is welcomed.
        blocking(agent, move |agent| {
            let caller = (agent.identify)(pid);
            let check = (agent.check_cli)(&caller);
            Connection::new(id, caller, check)
        })
        .await
        .ok()?;
    let welcome = Response::Hello(Welcome {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        protocol: PROTOCOL_VERSION,
    });
    log(&connection, "Hello", &Ok(()));
    let sent = send(agent, write, request.id, Ok(welcome)).await;

    // A client of another protocol version learns ours from the welcome, and nothing more.
    (sent && hello.protocol == PROTOCOL_VERSION).then_some(connection)
}

fn log<T>(connection: &Connection, request: &str, result: &Result<T, ProtoError>) {
    let outcome = result.as_ref().map_or_else(|f| format!("{:?}", f.code), |_| "Ok".into());
    let executable = connection.caller.executable.as_deref().unwrap_or(Path::new("?"));
    tracing::info!(
        pid = connection.caller.pid,
        executable = %executable.display(),
        request,
        outcome,
    );
}

/// Says what was wrong with a frame, if the other side still listens.
async fn refuse(agent: &Agent, write: &mut OwnedWriteHalf, failure: &FrameError) {
    if matches!(failure, FrameError::TooLarge | FrameError::Malformed) {
        tracing::warn!("a request was refused: {failure}");
        let answer = Err(error(ErrorCode::BadRequest, failure.to_string()));
        send(agent, write, 0, answer).await;
    }
}

async fn send(
    agent: &Agent,
    write: &mut OwnedWriteHalf,
    id: u64,
    result: Result<Response, ProtoError>,
) -> bool {
    let response = ResponseFrame { id, result };
    let limit = agent.timing.frame;
    match timeout(limit, frame::write(write, &response, MAX_RESPONSE_LEN)).await {
        Ok(Ok(())) => true,
        Ok(Err(FrameError::TooLarge)) => {
            let failure = error(ErrorCode::Internal, "the answer is too large");
            let response = ResponseFrame { id, result: Err(failure) };
            let written = frame::write(write, &response, MAX_RESPONSE_LEN);
            matches!(timeout(limit, written).await, Ok(Ok(())))
        }
        _ => {
            drop(write.shutdown().await);
            false
        }
    }
}

/// Answers one request. Nothing when the connection closed while it waited.
async fn answer(
    agent: &Arc<Agent>,
    connection: &Arc<Connection>,
    frame: RequestFrame,
    closed: &mut watch::Receiver<bool>,
) -> Option<Result<Response, ProtoError>> {
    let RequestFrame { token, request, .. } = frame;
    let right = request.right();
    let checked = {
        let connection = Arc::clone(connection);
        let token = token.clone();
        blocking(agent, move |agent| agent.authorize(&connection, right, token.as_ref())).await
    };
    if let Err(failure) = checked.and_then(|result| result) {
        return Some(Err(failure));
    }

    let connection = Arc::clone(connection);
    Some(match request {
        Request::Watch(args) => watch_status(agent, args, closed).await?,
        Request::RunWait(args) => {
            wait(agent, closed, move |agent| {
                let reply = agent.run_reply(&connection, args.ticket)?;
                let done = !matches!(reply, RunReply::Waiting(_));
                Ok((Response::RunWait(reply), done))
            })
            .await?
        }
        Request::ImportWait(args) => {
            wait(agent, closed, move |agent| {
                let reply = agent.import_reply(&connection, args.ticket)?;
                let done = !matches!(reply, ImportReply::Waiting(_));
                Ok((Response::ImportWait(reply), done))
            })
            .await?
        }
        request => blocking(agent, move |agent| agent.handle(&connection, token.as_ref(), request))
            .await
            .and_then(|result| result),
    })
}

/// The status, as soon as its revision differs from the one seen, or after the long poll.
async fn watch_status(
    agent: &Arc<Agent>,
    args: Watch,
    closed: &mut watch::Receiver<bool>,
) -> Option<Result<Response, ProtoError>> {
    let mut revision = agent.revision.subscribe();
    tokio::select! {
        _ = revision.wait_for(|current| *current != args.revision) => {}
        () = sleep(agent.timing.long_poll) => {}
        _ = closed.wait_for(|closed| *closed) => return None,
    }

    Some(blocking(agent, |agent| Response::Watch(agent.status())).await)
}

/// Asks again after every change until there is an outcome, or the long poll ends.
async fn wait(
    agent: &Arc<Agent>,
    closed: &mut watch::Receiver<bool>,
    check: impl Fn(&Agent) -> Result<(Response, bool), ProtoError> + Send + Sync + 'static,
) -> Option<Result<Response, ProtoError>> {
    let check = Arc::new(check);
    let mut revision = agent.revision.subscribe();
    let deadline = Instant::now() + agent.timing.long_poll;

    loop {
        // Before the check, so no change between the two is missed.
        revision.borrow_and_update();
        if *closed.borrow() {
            return None;
        }
        let check = Arc::clone(&check);
        let checked = blocking(agent, move |agent| check(agent)).await;
        let (response, done) = match checked.and_then(|result| result) {
            Ok(outcome) => outcome,
            Err(failure) => return Some(Err(failure)),
        };
        if done || Instant::now() >= deadline {
            return Some(Ok(response));
        }

        tokio::select! {
            _ = revision.changed() => {}
            () = tokio::time::sleep_until(deadline) => {}
            _ = closed.wait_for(|closed| *closed) => return None,
        }
    }
}
