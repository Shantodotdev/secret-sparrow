use super::*;
use ssp_proto::{
    PROTOCOL_VERSION, Request, RequestFrame, Response, ResponseFrame, SecretText,
    frame::{self, MAX_REQUEST_LEN, MAX_RESPONSE_LEN},
    types::{Done, Export, ExportResult, Proof, RemovePin, Unlock, Welcome},
};
use tokio::{
    net::{UnixListener, UnixStream},
    sync::Notify,
};

const TOKEN: &str = "invented-session-token";

/// An agent that opens, locks and knows its one token. An export waits until released.
#[derive(Default)]
struct Fake {
    vault_open: Mutex<bool>,
    release_export: Notify,
    drop_next: Mutex<bool>,
}

fn status(open: bool) -> Status {
    Status {
        version: "0.1.0".into(),
        revision: 1,
        vault: if open { VaultState::Open } else { VaultState::Locked },
        personal_open: open,
        pin_ready: false,
        security_key_ready: false,
        quick_unlock_until: None,
        env_locks_at: None,
        personal_locks_at: None,
        retry_at: None,
        waiting: 0,
        unlock_wanted: false,
    }
}

async fn serve(fake: Arc<Fake>, mut stream: UnixStream) {
    while let Ok(request) = frame::read::<RequestFrame>(&mut stream, MAX_REQUEST_LEN).await {
        let authorized = request.token.as_ref().is_some_and(|token| token.expose() == TOKEN);
        let result = match request.request {
            Request::Hello(_) => {
                Ok(Response::Hello(Welcome { version: "0.1.0".into(), protocol: PROTOCOL_VERSION }))
            }
            Request::Status(_) => Ok(Response::Status(status(*fake.vault_open.lock().unwrap()))),
            Request::Unlock(_) => {
                *fake.vault_open.lock().unwrap() = true;
                Ok(Response::Unlock(Session { token: SecretText::from(TOKEN) }))
            }
            Request::Lock(_) => {
                *fake.vault_open.lock().unwrap() = false;
                Ok(Response::Lock(Done {}))
            }
            _ if !authorized => Err(needs_session()),
            Request::Export(_) => {
                fake.release_export.notified().await;
                Ok(Response::Export(ExportResult { files: vec![], items: 0, env_values: 0 }))
            }
            Request::RemovePin(_) => {
                if std::mem::take(&mut *fake.drop_next.lock().unwrap()) {
                    return;
                }
                Ok(Response::RemovePin(Done {}))
            }
            _ => Err(ProtoError::new(ErrorCode::BadRequest, "not part of this test")),
        };
        let response = ResponseFrame { id: request.id, result };
        frame::write(&mut stream, &response, MAX_RESPONSE_LEN).await.unwrap();
    }
}

fn start() -> (Arc<Fake>, Arc<Agent>, tempfile::TempDir) {
    let folder = tempfile::tempdir().unwrap();
    let socket = folder.path().join("sspd.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let fake = Arc::new(Fake::default());
    let server = fake.clone();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(serve(server.clone(), stream));
        }
    });

    (fake, Arc::new(Agent::new(socket, None)), folder)
}

fn unlock() -> Unlock {
    Unlock { password: "invented password".into(), accept_rollback: false }
}

fn page_vault(agent: &Agent) -> VaultState {
    match agent.subscribe().borrow().as_ref().unwrap().page_state() {
        AgentState::Running { status } => status.vault,
        AgentState::Stopped => panic!("stopped"),
    }
}

#[tokio::test]
async fn an_open_vault_without_a_session_shows_as_locked() {
    let (fake, agent, _folder) = start();
    *fake.vault_open.lock().unwrap() = true;

    let status = agent.status().await.unwrap();

    assert_eq!(status.vault, VaultState::Locked);
    assert!(!status.personal_open);
    // The tray and the clipboard still see the truth.
    let real = agent.subscribe().borrow().clone().unwrap().status.unwrap();
    assert_eq!(real.vault, VaultState::Open);
}

#[tokio::test]
async fn an_unlock_opens_a_session_that_a_lock_ends() {
    let (_fake, agent, _folder) = start();

    let before = agent.call(RemovePin {}).await.unwrap_err();
    assert_eq!(before.code, ErrorCode::NeedsSession);

    agent.open(unlock()).await.unwrap();
    agent.call(RemovePin {}).await.unwrap();
    assert_eq!(page_vault(&agent), VaultState::Open);

    agent.lock().await.unwrap();
    assert_eq!(page_vault(&agent), VaultState::Locked);
    let after = agent.call(RemovePin {}).await.unwrap_err();
    assert_eq!(after.code, ErrorCode::NeedsSession);
}

#[tokio::test]
async fn a_broken_connection_drops_the_session() {
    let (fake, agent, _folder) = start();
    agent.open(unlock()).await.unwrap();
    *fake.drop_next.lock().unwrap() = true;

    assert_eq!(agent.call(RemovePin {}).await.unwrap_err().code, ErrorCode::Io);

    assert_eq!(page_vault(&agent), VaultState::Locked);
    assert_eq!(agent.call(RemovePin {}).await.unwrap_err().code, ErrorCode::NeedsSession);
}

#[tokio::test]
async fn a_locked_answer_from_before_an_unlock_keeps_the_new_session() {
    let (_fake, agent, _folder) = start();
    let asked_at = agent.lock_inner().generation;
    agent.open(unlock()).await.unwrap();

    agent.seen(status(false), asked_at);

    agent.call(RemovePin {}).await.unwrap();
}

#[tokio::test]
async fn a_running_export_does_not_hold_back_lock() {
    let (fake, agent, _folder) = start();
    agent.open(unlock()).await.unwrap();
    let exporting = tokio::spawn({
        let agent = agent.clone();
        async move {
            let proof = Proof::Password("invented password".into());
            let export = Export { folder: "/invented".into(), passphrase: "x".into(), proof };
            agent.call(export).await
        }
    });
    tokio::time::sleep(Duration::from_millis(100)).await;

    tokio::time::timeout(Duration::from_secs(2), agent.lock()).await.unwrap().unwrap();

    assert_eq!(page_vault(&agent), VaultState::Locked);
    fake.release_export.notify_one();
    exporting.await.unwrap().unwrap();
}
