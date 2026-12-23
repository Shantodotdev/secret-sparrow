//! The connections to `sspd`.
//!
//! One connection holds the session token, which never leaves this process. A second one only
//! watches the lock state. Quick requests, lock among them, get a connection of their own, so a
//! security key touch or an export never holds them back.
//!
//! An open vault without a session here (the app was restarted while the agent stayed unlocked)
//! is shown to the page as locked, because only an unlock gives this app a session.

use serde::Serialize;
use ssp_proto::{
    Call, ErrorCode, ProtoError,
    client::Client,
    types::{ClientKind, GetStatus, Lock, Session, Status, VaultState, Watch},
};
use std::{
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};
use tokio::sync::watch;

const FIRST_DELAY: Duration = Duration::from_millis(500);
const LONGEST_DELAY: Duration = Duration::from_secs(10);
/// How often the agent is started again at most.
const START_PAUSE: Duration = Duration::from_secs(5);

/// The state of the agent as the page sees it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "agent", rename_all = "snake_case")]
pub enum AgentState {
    /// The agent answers.
    Running {
        /// Its status, as far as this app can use it.
        status: Status,
    },
    /// The agent does not answer.
    Stopped,
}

/// What the app knows. The tray and the clipboard go by the agent's real status, the page by
/// [`View::page_state`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    /// None while the agent does not answer.
    pub status: Option<Status>,
    /// Whether this app holds a session.
    pub session: bool,
}

impl View {
    /// What the page is told.
    pub fn page_state(&self) -> AgentState {
        match &self.status {
            None => AgentState::Stopped,
            Some(status) => AgentState::Running { status: page_status(status, self.session) },
        }
    }
}

/// An open vault is of no use to a page whose app has no session, so it is shown as locked.
fn page_status(status: &Status, session: bool) -> Status {
    let mut status = status.clone();
    if !session && status.vault == VaultState::Open {
        status.vault = VaultState::Locked;
        status.personal_open = false;
    }

    status
}

type SessionClient = Arc<tokio::sync::Mutex<Client>>;

#[derive(Default)]
struct Inner {
    session: Option<SessionClient>,
    /// Grows with every new session, so an old answer cannot end a newer one.
    generation: u64,
    status: Option<Status>,
    started_at: Option<Instant>,
}

/// The app's side of the agent.
pub struct Agent {
    socket: PathBuf,
    /// The folder that holds our own executable and `sspd`.
    programs: Option<PathBuf>,
    inner: Mutex<Inner>,
    /// None until the first attempt to reach the agent ended.
    view: watch::Sender<Option<View>>,
}

impl Agent {
    /// An agent at `socket`, started from `programs` when it does not run.
    pub fn new(socket: PathBuf, programs: Option<PathBuf>) -> Self {
        Self { socket, programs, inner: Mutex::default(), view: watch::Sender::new(None) }
    }

    /// Follows every change of what the app knows.
    pub fn subscribe(&self) -> watch::Receiver<Option<View>> {
        self.view.subscribe()
    }

    /// The state for the page, once the agent was tried.
    pub async fn state(&self) -> AgentState {
        let mut view = self.subscribe();
        match view.wait_for(Option::is_some).await {
            Ok(view) => view.as_ref().map_or(AgentState::Stopped, View::page_state),
            Err(_) => AgentState::Stopped,
        }
    }

    /// Watches the agent for as long as the app runs, and reconnects when it goes away.
    pub async fn watch(self: Arc<Self>) {
        let mut delay = FIRST_DELAY;
        loop {
            if let Ok(mut client) = self.connect().await {
                delay = FIRST_DELAY;
                let mut revision = None;
                loop {
                    let generation = self.lock_inner().generation;
                    let reply = match revision {
                        None => client.call(GetStatus {}).await,
                        Some(revision) => client.call(Watch { revision }).await,
                    };
                    let Ok(status) = reply else { break };
                    revision = Some(status.revision);
                    self.seen(status, generation);
                }
            }

            self.lost();
            self.start().await;
            tokio::time::sleep(delay).await;
            delay = (delay * 2).min(LONGEST_DELAY);
        }
    }

    /// Sends a request on a connection of its own, without a session.
    pub async fn plain<C: Call>(&self, call: C) -> Result<C::Reply, ProtoError> {
        self.connect().await?.call(call).await
    }

    /// Sends a request with the session. Fails with `needs_session` when there is none.
    pub async fn call<C: Call>(&self, call: C) -> Result<C::Reply, ProtoError> {
        let session = self.lock_inner().session.clone().ok_or_else(needs_session)?;
        let mut client = session.lock().await;
        let reply = client.call(call).await;

        let over = client.is_broken()
            || matches!(&reply, Err(error) if error.code == ErrorCode::NeedsSession);
        if over {
            self.end_session(&session);
        }

        reply
    }

    /// Sends a request that carries its own proof, and keeps the session it opens.
    pub async fn open<C: Call<Reply = Session>>(&self, call: C) -> Result<(), ProtoError> {
        let mut client = self.connect().await?;
        let session = client.call(call).await?;
        client.set_token(Some(session.token));
        self.keep(Arc::new(tokio::sync::Mutex::new(client))).await;

        Ok(())
    }

    /// Like [`Agent::open`], on the session's own connection when there is one. A restore over a
    /// vault that exists needs that.
    pub async fn open_in_session<C: Call<Reply = Session>>(
        &self,
        call: C,
    ) -> Result<(), ProtoError> {
        let Some(current) = self.lock_inner().session.clone() else {
            return self.open(call).await;
        };

        let mut client = current.lock().await;
        let session = client.call(call).await;
        if client.is_broken() {
            self.end_session(&current);
        }
        client.set_token(Some(session?.token));
        drop(client);
        self.keep(current).await;

        Ok(())
    }

    /// Locks everything and forgets the session.
    pub async fn lock(&self) -> Result<(), ProtoError> {
        let mut client = self.connect().await?;
        client.call(Lock {}).await?;

        self.lock_inner().session = None;
        let generation = self.lock_inner().generation;
        match client.call(GetStatus {}).await {
            Ok(status) => self.seen(status, generation),
            Err(_) => self.publish(),
        }

        Ok(())
    }

    /// The status for the page. Starts the agent when it does not answer.
    pub async fn status(&self) -> Result<Status, ProtoError> {
        let mut client = match self.connect().await {
            Ok(client) => client,
            Err(_) => {
                self.start().await;
                tokio::time::sleep(Duration::from_secs(1)).await;
                self.connect().await?
            }
        };

        let generation = self.lock_inner().generation;
        let status = client.call(GetStatus {}).await?;
        self.seen(status.clone(), generation);
        let session = self.lock_inner().session.is_some();

        Ok(page_status(&status, session))
    }

    /// Starts the agent, unless that was just tried.
    pub async fn start(&self) {
        {
            let mut inner = self.lock_inner();
            if inner.started_at.is_some_and(|at| at.elapsed() < START_PAUSE) {
                return;
            }
            inner.started_at = Some(Instant::now());
        }

        let programs = self.programs.clone();
        let started = tokio::task::spawn_blocking(move || start_agent(programs.as_deref()));
        if !matches!(started.await, Ok(true)) {
            eprintln!("secret-sparrow: the background agent could not be started");
        }
    }

    async fn connect(&self) -> Result<Client, ProtoError> {
        Client::connect(&self.socket, ClientKind::App).await
    }

    async fn keep(&self, session: SessionClient) {
        {
            let mut inner = self.lock_inner();
            inner.session = Some(session);
            inner.generation += 1;
        }

        // The watch may have reported the unlock before the session was here, so ask again.
        let generation = self.lock_inner().generation;
        match self.plain(GetStatus {}).await {
            Ok(status) => self.seen(status, generation),
            Err(_) => self.publish(),
        }
    }

    /// Takes in a status that was asked for while the session had this generation.
    fn seen(&self, status: Status, generation: u64) {
        {
            let mut inner = self.lock_inner();
            // A full lock ends every session.
            if status.vault != VaultState::Open && inner.generation == generation {
                inner.session = None;
            }
            inner.status = Some(status);
        }
        self.publish();
    }

    fn lost(&self) {
        {
            let mut inner = self.lock_inner();
            inner.session = None;
            inner.status = None;
        }
        self.publish();
    }

    fn end_session(&self, session: &SessionClient) {
        {
            let mut inner = self.lock_inner();
            if inner.session.as_ref().is_some_and(|current| Arc::ptr_eq(current, session)) {
                inner.session = None;
            }
        }
        self.publish();
    }

    fn publish(&self) {
        let inner = self.lock_inner();
        let view = Some(View { status: inner.status.clone(), session: inner.session.is_some() });
        self.view.send_if_modified(|current| {
            let changed = *current != view;
            *current = view;
            changed
        });
    }

    fn lock_inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn needs_session() -> ProtoError {
    ProtoError::new(ErrorCode::NeedsSession, "unlock the vault first")
}

/// Starts the systemd user service, or else the `sspd` next to this program.
fn start_agent(programs: Option<&Path>) -> bool {
    let systemctl = |action: &[&str]| {
        Command::new("systemctl")
            .arg("--user")
            .args(action)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    };
    if systemctl(&["cat", "sspd.service"]) && systemctl(&["start", "sspd.service"]) {
        return true;
    }

    let Some(program) = programs.map(|folder| folder.join("sspd")) else { return false };
    let child = Command::new(program)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        // Its own group, so a signal to the app does not stop it.
        .process_group(0)
        .spawn();
    match child {
        Ok(mut child) => {
            // Waiting keeps a stopped agent from staying behind as a zombie.
            std::thread::spawn(move || child.wait());
            true
        }
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests;
