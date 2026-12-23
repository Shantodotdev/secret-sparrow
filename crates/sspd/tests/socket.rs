//! The socket and its frames.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "test code")]

mod common;

use common::*;
use ssp_proto::{ErrorCode, ResponseFrame, types::*};
use sspd::server::Server;
use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
    time::Duration,
};

fn refusal(frame: &[u8]) -> ErrorCode {
    let frame: ResponseFrame = serde_json::from_slice(frame).unwrap();
    frame.result.unwrap_err().code
}

fn framed(text: &str) -> Vec<u8> {
    let length = u32::try_from(text.len()).unwrap();
    [&length.to_be_bytes()[..], text.as_bytes()].concat()
}

#[tokio::test(flavor = "multi_thread")]
async fn bad_frames_are_answered_and_end_the_connection() {
    let agent = Agent::seeded().await;

    for bytes in [
        u32::MAX.to_be_bytes().to_vec(),
        (1024 * 1024 + 1_u32).to_be_bytes().to_vec(),
        framed("{not json"),
        framed(r#"{"id":2,"request":{"call":"reveal_everything","args":{}}}"#),
        framed(r#"{"id":2,"extra":1,"request":{"call":"status","args":{}}}"#),
    ] {
        let mut conn = agent.connect().await;
        conn.send_bytes(&bytes).await;
        assert_eq!(refusal(&conn.read_frame().await.unwrap()), ErrorCode::BadRequest);
        assert!(conn.read_frame().await.is_none());
    }
    agent.connect().await.call(GetStatus {}).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn hello_comes_first_and_soon_and_a_started_frame_is_finished_in_time() {
    let agent = Agent::seeded().await;

    let mut early = Conn::open(&agent.socket()).await;
    early.send_bytes(&framed(r#"{"id":1,"request":{"call":"status","args":{}}}"#)).await;
    assert_eq!(refusal(&early.read_frame().await.unwrap()), ErrorCode::BadRequest);
    assert!(early.read_frame().await.is_none());

    let mut silent = Conn::open(&agent.socket()).await;
    assert!(silent.read_frame().await.is_none());

    let mut idle = agent.connect().await;
    let mut slow = agent.connect().await;
    slow.send_bytes(&[0, 0]).await;
    assert!(slow.read_frame().await.is_none());
    // Waiting between requests has no limit.
    tokio::time::sleep(Duration::from_millis(800)).await;
    idle.call(GetStatus {}).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn connections_are_limited() {
    let agent = Agent::seeded().await;
    let mut open = Vec::new();
    for _ in 0..64 {
        open.push(agent.connect().await);
    }

    let mut one_more = Conn::open(&agent.socket()).await;
    assert!(one_more.read_frame().await.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_socket_is_private_to_one_agent_and_removed_when_it_stops() {
    let mut agent = Agent::seeded().await;
    let socket = agent.socket();
    let info = fs::metadata(&socket).unwrap();
    assert_eq!(info.permissions().mode() & 0o777, 0o600);
    assert_eq!(fs::metadata(socket.parent().unwrap()).unwrap().mode() & 0o777, 0o700);

    let data = agent.folder.path().join("data");
    let second = |socket| config(socket, data.clone(), agent.keys.clone());
    let Err(refused) = Server::bind(second(socket.clone())) else { panic!("two agents") };
    assert!(refused.contains("already running"));

    let file = agent.folder.path().join("run/other.sock");
    fs::write(&file, "kept").unwrap();
    assert!(Server::bind(second(file.clone())).is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), "kept");

    agent.stop().await;
    assert!(!socket.exists());
}
