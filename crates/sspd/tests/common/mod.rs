//! An agent served in the test process on a socket in a temporary folder, with a fake key store,
//! a fake security key and a caller check that test programs pass.

#![allow(dead_code, reason = "each test binary uses a part of the harness")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "test code")]

use ssp_core::{
    Id, SecretText,
    crypto::{KdfParams, Key},
    model::{EnvRecord, EnvSecret, Field, FieldKind, ItemKind, PersonalItem, Project, Stage},
    recovery::SecretKey,
    store::Store,
};
use ssp_proto::{
    Call, PROTOCOL_VERSION, ProtoError, Request, RequestFrame, ResponseFrame,
    frame::{self, MAX_REQUEST_LEN},
    types::*,
};
use sspd::{
    caller::{CallerFacts, CliCheck},
    config::{Clock, Config, Timing},
    keystore::{KeyStore, KeyStoreError},
    open::{Draft, OpenVault},
    security_key::{Authenticator, SecurityKeyError},
    server::Server,
    session_events::SessionEvent,
};
use std::{
    collections::{BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tempfile::TempDir;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixStream,
    sync::{mpsc, oneshot},
    task::JoinHandle,
};

pub const PASSWORD: &str = "invented master password";
pub const PIN: &str = "482913";
pub const DEV_VALUE: &str = "invented-dev-api-value-8812";
pub const DB_VALUE: &str = "invented-dev-database-value-3301";
pub const PROD_VALUE: &str = "invented-prod-api-value-5520";
pub const PERSONAL_VALUE: &str = "invented-personal-password-9147";
pub const COMMAND: [&str; 3] = ["/usr/bin/bun", "run", "dev"];

/// The socket is bound under a mask that other threads would feel when they make folders.
static SETUP: Mutex<()> = Mutex::new(());

#[derive(Clone, Default)]
pub struct FakeKeys(pub Arc<Mutex<HashMap<Id, SecretKey>>>);

impl KeyStore for FakeKeys {
    fn load(&self, vault: &Id) -> Result<Option<SecretKey>, KeyStoreError> {
        Ok(self.0.lock().unwrap().get(vault).cloned())
    }

    fn save(&self, vault: &Id, key: &SecretKey) -> Result<(), KeyStoreError> {
        self.0.lock().unwrap().insert(*vault, key.clone());
        Ok(())
    }

    fn place(&self) -> SecretKeyPlace {
        SecretKeyPlace::File
    }
}

struct FakeSecurityKey;

impl Authenticator for FakeSecurityKey {
    fn enroll(&self, _key_pin: Option<&SecretText>) -> Result<Vec<u8>, SecurityKeyError> {
        Ok(vec![7; 16])
    }

    fn secret(
        &self,
        _credential_id: &[u8],
        salt: &[u8; 32],
        _key_pin: Option<&SecretText>,
    ) -> Result<Key, SecurityKeyError> {
        Ok(Key::from_slice(salt).unwrap())
    }
}

pub struct Agent {
    pub folder: TempDir,
    pub keys: FakeKeys,
    pub clock: Clock,
    /// The folder the next connection's caller runs in.
    caller_folder: Arc<Mutex<PathBuf>>,
    /// Whether callers count as `ssp`.
    pub is_cli: Arc<AtomicBool>,
    pub events: mpsc::Sender<SessionEvent>,
    stop: Option<oneshot::Sender<()>>,
    running: Option<JoinHandle<()>>,
}

impl Agent {
    /// An agent with no vault yet.
    pub async fn empty() -> Self {
        Self::start(FakeKeys::default(), |_| {}).await
    }

    /// An agent whose vault has the project `demo` and one personal login, still locked.
    pub async fn seeded() -> Self {
        Self::start(FakeKeys::default(), |agent| seed(&agent.0, &agent.1)).await
    }

    async fn start(keys: FakeKeys, prepare: impl FnOnce((PathBuf, FakeKeys))) -> Self {
        let folder = {
            let _setup = SETUP.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let folder = tempfile::tempdir().unwrap();
            for name in ["data", "run", "repo", "other", "backups"] {
                fs::create_dir(folder.path().join(name)).unwrap();
            }
            folder
        };
        prepare((folder.path().join("data"), keys.clone()));

        let clock = Clock::default();
        let caller_folder = Arc::new(Mutex::new(folder.path().join("repo")));
        let is_cli = Arc::new(AtomicBool::new(true));
        let (folder_now, cli_now) = (Arc::clone(&caller_folder), Arc::clone(&is_cli));
        let config = Config {
            identify: Arc::new(move |pid| CallerFacts {
                pid: u32::try_from(pid).unwrap(),
                executable: Some("/usr/bin/invented-ssp".into()),
                folder: Some(folder_now.lock().unwrap().clone()),
                parent_program: Some("/usr/bin/invented-agent".into()),
                parent_command: vec!["invented-agent".into()],
                parent_pid: Some(4_242),
            }),
            check_cli: Arc::new(move |_| {
                if cli_now.load(Ordering::SeqCst) {
                    CliCheck::Ours
                } else {
                    CliCheck::NotOurs("only ssp may ask for values")
                }
            }),
            clock: clock.clone(),
            ..config(folder.path().join("run/sspd.sock"), folder.path().join("data"), keys.clone())
        };

        let server = {
            let _setup = SETUP.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            Server::bind(config).unwrap()
        };
        let (events, receiver) = mpsc::channel(4);
        let (stop, stopped) = oneshot::channel::<()>();
        let running = tokio::spawn(server.run(receiver, async {
            drop(stopped.await);
        }));

        Self {
            folder,
            keys,
            clock,
            caller_folder,
            is_cli,
            events,
            stop: Some(stop),
            running: Some(running),
        }
    }

    pub async fn stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            // The server is already gone when this fails.
            let _ = stop.send(());
        }
        if let Some(running) = self.running.take() {
            running.await.unwrap();
        }
    }

    pub fn socket(&self) -> PathBuf {
        self.folder.path().join("run/sspd.sock")
    }

    pub fn path(&self, name: &str) -> String {
        self.folder.path().join(name).to_str().unwrap().to_owned()
    }

    pub fn store(&self) -> Store {
        Store::open(self.folder.path().join("data")).unwrap()
    }

    /// A connection whose caller runs in the repository.
    pub async fn connect(&self) -> Conn {
        self.connect_in("repo").await
    }

    pub async fn connect_in(&self, folder: &str) -> Conn {
        *self.caller_folder.lock().unwrap() = self.folder.path().join(folder);
        let mut conn = Conn::open(&self.socket()).await;
        conn.call(Hello { client: ClientKind::Cli, protocol: PROTOCOL_VERSION }).await.unwrap();

        conn
    }

    /// A connection with a session from a full unlock.
    pub async fn app(&self) -> Conn {
        let mut conn = self.connect().await;
        conn.unlock().await;

        conn
    }

    /// Changes the vault file behind the agent's back. The agent has to be locked.
    pub fn edit(&self, change: impl FnOnce(&mut Draft<'_>)) {
        let secret_key = self.keys.0.lock().unwrap().values().next().unwrap().clone();
        let (mut open, _) =
            OpenVault::unlock(&self.store(), &PASSWORD.into(), &secret_key, false).unwrap();
        open.change(|draft| {
            change(draft);
            Ok::<_, ssp_core::Error>(())
        })
        .unwrap();
    }
}

/// A configuration with the fake parts and short time limits.
pub fn config(socket: PathBuf, data: PathBuf, keys: FakeKeys) -> Config {
    Config {
        socket,
        data,
        kdf: Some(KdfParams::MINIMUM),
        keys: Box::new(keys),
        security_key: Arc::new(FakeSecurityKey),
        identify: Arc::new(sspd::caller::identify),
        check_cli: Arc::new(sspd::caller::check_cli),
        clock: Clock::default(),
        timing: Timing {
            hello: Duration::from_millis(500),
            frame: Duration::from_millis(500),
            long_poll: Duration::from_millis(300),
            approval: Duration::from_secs(600),
            tick: Duration::from_millis(20),
        },
    }
}

fn seed(data: &Path, keys: &FakeKeys) {
    let store = Store::open(data).unwrap();
    let secret_key = SecretKey::random().unwrap();
    let (mut open, _) =
        OpenVault::create(&store, &PASSWORD.into(), &secret_key, KdfParams::MINIMUM).unwrap();
    keys.save(&open.vault().id(), &secret_key).unwrap();

    open.change(|draft| {
        let project = Project {
            id: "demo".into(),
            name: "Demo".into(),
            stages: vec![Stage::new("dev"), Stage::new("prod")],
            origin: Some("example.invalid/demo".into()),
            created_at: 0,
        };
        draft.vault.put_env(draft.env, Id::random()?, &EnvRecord::Project(project))?;
        for (stage, name, value) in [
            ("dev", "API_KEY", DEV_VALUE),
            ("dev", "DATABASE_URL", DB_VALUE),
            ("prod", "API_KEY", PROD_VALUE),
        ] {
            put_key(draft, stage, name, value);
        }
        let item = PersonalItem {
            kind: ItemKind::Login,
            title: "Invented bank".into(),
            fields: vec![Field {
                id: "password".into(),
                label: "Password".into(),
                kind: FieldKind::Password,
                value: PERSONAL_VALUE.into(),
            }],
            tags: BTreeSet::new(),
            favorite: false,
            history: Vec::new(),
            created_at: 0,
            updated_at: 0,
        };
        let mut vault = draft.vault.clone();
        vault.put_personal(draft.personal().unwrap(), Id::random()?, &item)?;
        draft.vault = vault;

        Ok::<_, ssp_core::Error>(())
    })
    .unwrap();
}

pub fn put_key(draft: &mut Draft<'_>, stage: &str, name: &str, value: &str) {
    let secret = EnvSecret {
        project: "demo".into(),
        stage: stage.into(),
        name: name.into(),
        value: value.into(),
        note: String::new(),
        created_at: 0,
        rotated_at: 0,
        updated_at: 0,
    };
    draft.vault.put_env(draft.env, Id::random().unwrap(), &EnvRecord::Secret(secret)).unwrap();
}

/// A client that keeps the raw bytes of answers.
pub struct Conn {
    pub stream: UnixStream,
    pub token: Option<SecretText>,
    next: u64,
}

impl Conn {
    /// Connects without saying hello.
    pub async fn open(socket: &Path) -> Self {
        Self { stream: UnixStream::connect(socket).await.unwrap(), token: None, next: 1 }
    }

    /// Sends a request and returns the answer as it was on the wire.
    pub async fn raw(&mut self, request: Request) -> Vec<u8> {
        let request = RequestFrame { id: self.next, token: self.token.clone(), request };
        self.next += 1;
        frame::write(&mut self.stream, &request, MAX_REQUEST_LEN).await.unwrap();
        self.read_frame().await.expect("the agent closed the connection")
    }

    /// The next frame's content, or nothing when the connection closed.
    pub async fn read_frame(&mut self) -> Option<Vec<u8>> {
        let mut length = [0; 4];
        let read =
            tokio::time::timeout(Duration::from_secs(30), self.stream.read_exact(&mut length));
        read.await.expect("no answer").ok()?;
        let mut data = vec![0; u32::from_be_bytes(length) as usize];
        self.stream.read_exact(&mut data).await.ok()?;

        Some(data)
    }

    pub async fn send_bytes(&mut self, bytes: &[u8]) {
        self.stream.write_all(bytes).await.unwrap();
    }

    pub async fn call<C: Call>(&mut self, call: C) -> Result<C::Reply, ProtoError> {
        let raw = self.raw(call.into()).await;
        let response: ResponseFrame = serde_json::from_slice(&raw).unwrap();

        response.result.map(|response| C::reply(response).expect("another answer"))
    }

    pub async fn unlock(&mut self) {
        let session =
            self.call(Unlock { password: PASSWORD.into(), accept_rollback: false }).await.unwrap();
        self.token = Some(session.token);
    }

    /// Asks for values and expects the request to be held.
    pub async fn held(&mut self, run: RunEnv) -> Waiting {
        match self.call(run).await.unwrap() {
            RunReply::Waiting(waiting) => waiting,
            RunReply::Granted(_) => panic!("the run was allowed without asking"),
        }
    }

    /// Asks for values and expects them at once.
    pub async fn granted(&mut self, run: RunEnv) -> GrantedRun {
        match self.call(run).await.unwrap() {
            RunReply::Granted(granted) => granted,
            RunReply::Waiting(_) => panic!("the run was held"),
        }
    }

    pub async fn collect(&mut self, ticket: Id) -> GrantedRun {
        match self.call(RunWait { ticket }).await.unwrap() {
            RunReply::Granted(granted) => granted,
            RunReply::Waiting(_) => panic!("the run is still held"),
        }
    }

    /// The only approval that waits.
    pub async fn approval(&mut self) -> Approval {
        let mut approvals = self.call(ListApprovals {}).await.unwrap();
        assert_eq!(approvals.len(), 1);

        approvals.remove(0)
    }

    pub async fn decide(&mut self, id: Id, decision: Decision) -> Result<Done, ProtoError> {
        self.call(Decide { id, decision, proof: None }).await
    }
}

pub fn run(stage: &str, keys: &[&str]) -> RunEnv {
    RunEnv {
        project: ProjectRef::Id("demo".into()),
        stage: stage.into(),
        command: COMMAND.map(str::to_owned).to_vec(),
        keys: keys.iter().map(|&key| key.to_owned()).collect(),
        allow_missing: false,
        unmasked: false,
    }
}

pub fn values(granted: &GrantedRun) -> Vec<(&str, &str)> {
    granted.values.iter().map(|value| (value.name.as_str(), value.value.expose())).collect()
}

/// Whether `needle` is anywhere in `haystack`.
pub fn contains(haystack: &[u8], needle: &str) -> bool {
    haystack.windows(needle.len()).any(|window| window == needle.as_bytes())
}
