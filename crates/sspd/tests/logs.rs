//! What the agent writes to its log.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "test code")]

mod common;

use common::*;
use ssp_proto::types::*;
use std::{
    io,
    sync::{Arc, Mutex},
};

#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl io::Write for Captured {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn secrets_never_reach_the_log() {
    let captured = Captured::default();
    let writer = captured.clone();
    tracing_subscriber::fmt()
        .with_ansi(false)
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || writer.clone())
        .init();

    let agent = Agent::seeded().await;
    let mut app = agent.connect().await;
    let wrong = "invented wrong password";
    app.call(Unlock { password: wrong.into(), accept_rollback: false }).await.unwrap_err();
    app.unlock().await;
    let first_token = app.token.clone().unwrap();
    app.call(SetPin { password: PASSWORD.into(), pin: PIN.into() }).await.unwrap();

    let mut cli = agent.connect().await;
    let waiting = cli.held(run("dev", &[])).await;
    let id = app.approval().await.id;
    app.decide(id, Decision::Always).await.unwrap();
    cli.collect(waiting.ticket).await;
    cli.call(OfferImport {
        project: ProjectRef::Id("demo".into()),
        name: "Demo".into(),
        stage: "dev".into(),
        values: vec![NamedValue { name: "API_KEY".into(), value: "invented-offered-1".into() }],
    })
    .await
    .unwrap();
    app.call(Lock {}).await.unwrap();
    app.call(UnlockPin { pin: "111111".into() }).await.unwrap_err();
    app.send_bytes(&[0, 0, 0, 30]).await;
    app.send_bytes(format!("{{\"value\":\"{DEV_VALUE}\"").as_bytes()).await;
    app.send_bytes(b"  ").await;
    app.read_frame().await;

    let log = captured.0.lock().unwrap().clone();
    assert!(contains(&log, "Unlock") && contains(&log, "WrongCredentials"), "nothing logged");
    let secret_key = agent.keys.0.lock().unwrap().values().next().unwrap().to_text();
    for secret in [
        PASSWORD,
        wrong,
        PIN,
        "111111",
        DEV_VALUE,
        DB_VALUE,
        "invented-offered-1",
        PERSONAL_VALUE,
        first_token.expose(),
        secret_key.expose(),
        "run dev",
    ] {
        assert!(!contains(&log, secret), "{secret} is in the log");
    }
}
