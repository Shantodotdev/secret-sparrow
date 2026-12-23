//! Who may ask for what, and what never leaves the agent.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "test code")]

mod common;

use common::*;
use serde_json::json;
use ssp_proto::{ErrorCode, Request, ResponseFrame, Right, types::*};
use std::sync::atomic::Ordering;

const ID: &str = "00000000000000000000000000000000";

/// The names of every request, as the parser itself lists them.
fn request_names() -> Vec<String> {
    let unknown = serde_json::from_value::<Request>(json!({"call": "nope", "args": {}}));
    let message = unknown.unwrap_err().to_string();
    let listed = message.split_once("expected one of ").unwrap().1;

    listed.split('`').skip(1).step_by(2).map(str::to_owned).collect()
}

/// Arguments that parse, for every request. A new request fails the tests until it is here.
fn sample(name: &str, agent: &Agent) -> Request {
    let path = agent.path("never-written");
    let project = json!({"id": "demo"});
    let proof = json!({"password": PASSWORD});
    let args = match name {
        "hello" => json!({"client": "cli", "protocol": 1}),
        "status"
        | "lock"
        | "remove_pin"
        | "remove_security_key"
        | "drill_done"
        | "overview"
        | "projects"
        | "items"
        | "report"
        | "approvals"
        | "rules"
        | "settings"
        | "copies" => {
            json!({})
        }
        "watch" => json!({"revision": 0}),
        "list_keys" => json!({"project": null, "stage": null}),
        "run_env" => json!({"project": project, "stage": "dev", "command": COMMAND,
            "keys": [], "allow_missing": false, "unmasked": false}),
        "run_wait" | "import_wait" => json!({"ticket": ID}),
        "offer_import" => json!({"project": project, "name": "Demo", "stage": "dev",
            "values": [{"name": "NEW_KEY", "value": "invented-offered-value"}]}),
        "strength" => json!({"password": "invented"}),
        "generate" => json!({"characters": {"length": 20, "lowercase": true,
            "uppercase": true, "digits": true, "symbols": false, "avoid_ambiguous": true}}),
        "create_vault" => json!({"password": PASSWORD}),
        "unlock" => json!({"password": "invented wrong one", "accept_rollback": false}),
        "unlock_pin" => json!({"pin": PIN}),
        "unlock_security_key" => json!({"key_pin": null}),
        "restore_backup" => json!({"path": path, "secret_key": "invented",
            "password": PASSWORD}),
        "change_password" => json!({"current": PASSWORD, "new": "invented other password"}),
        "set_pin" => json!({"password": PASSWORD, "pin": PIN}),
        "add_security_key" => json!({"password": PASSWORD, "key_pin": null}),
        "save_recovery_kit" => json!({"path": path, "password": PASSWORD}),
        "project" | "delete_project" => json!({"id": "demo"}),
        "add_project" => json!({"id": "new", "name": "New", "origin": null, "stages": []}),
        "update_project" => json!({"id": "demo", "name": "Demo", "origin": null,
            "stages": [{"name": "dev", "protected": false}]}),
        "save_key" => json!({"project": "demo", "stage": "dev", "name": "A", "value": null,
            "note": "", "create": true}),
        "delete_key" | "reveal_key" | "item" | "delete_item" | "revoke_rule" => {
            json!({"id": ID})
        }
        "preview_env_import" => json!({"project": "demo", "stage": "dev",
            "source": {"text": ""}}),
        "import_env" => json!({"project": "demo", "stage": "dev", "source": {"text": ""},
            "keys": []}),
        "save_item" => json!({"id": null, "kind": "login", "title": "t", "fields": [],
            "tags": [], "favorite": false}),
        "set_favorite" => json!({"id": ID, "favorite": true}),
        "reveal_field" | "one_time_code" => json!({"id": ID, "field": "password"}),
        "reveal_past" => json!({"id": ID, "index": 0}),
        "preview_item_import" => json!({"path": path}),
        "import_items" => json!({"path": path, "shred": false}),
        "export" => json!({"folder": path, "passphrase": "invented passphrase",
            "proof": proof}),
        "decide" => json!({"id": ID, "decision": "once", "proof": null}),
        "touch" => json!({"personal": true}),
        "activity" => json!({"before": null, "limit": 10}),
        "update_settings" => json!({"settings": {}}),
        "back_up_now" => json!({"folder": null}),
        "restore_copy" => json!({"number": 1, "written_at": 0, "password": PASSWORD}),
        other => panic!("add a sample for the new request {other}"),
    };

    serde_json::from_value(json!({"call": name, "args": args})).unwrap()
}

fn code(answer: &[u8]) -> Option<ErrorCode> {
    let frame: ResponseFrame = serde_json::from_slice(answer).unwrap();
    frame.result.err().map(|error| error.code)
}

#[tokio::test(flavor = "multi_thread")]
async fn every_session_request_needs_the_token_of_its_own_connection() {
    let agent = Agent::seeded().await;
    let app = agent.app().await;
    let mut plain = agent.connect().await;
    let mut other = agent.app().await;

    let names = request_names();
    let session: Vec<&String> =
        names.iter().filter(|name| sample(name, &agent).right() == Right::Session).collect();
    assert!(session.len() > 30, "{session:?}");

    for name in session {
        plain.token = None;
        let answer = plain.raw(sample(name, &agent)).await;
        assert_eq!(code(&answer), Some(ErrorCode::NeedsSession), "{name} without a token");

        plain.token.clone_from(&app.token);
        let answer = plain.raw(sample(name, &agent)).await;
        assert_eq!(code(&answer), Some(ErrorCode::NeedsSession), "{name} with another's");

        other.token = Some("00".repeat(32).into());
        let answer = other.raw(sample(name, &agent)).await;
        assert_eq!(code(&answer), Some(ErrorCode::NeedsSession), "{name} with a made one");
    }
    assert!(!std::path::Path::new(&agent.path("never-written")).exists());
}

/// With everything unlocked, no request without a session gets a personal value, or any env
/// value apart from an approved run.
#[tokio::test(flavor = "multi_thread")]
async fn a_personal_item_cannot_be_reached_by_a_plain_request() {
    let agent = Agent::seeded().await;
    let mut app = agent.app().await;
    assert!(app.call(GetStatus {}).await.unwrap().personal_open);

    let mut seen = Vec::new();
    for name in request_names() {
        let request = sample(&name, &agent);
        if request.right() == Right::Session || name == "lock" {
            continue;
        }
        // Hello may only come first, and a wrong-argument opening request only fails.
        let mut plain = agent.connect().await;
        seen.extend(plain.raw(request).await);
    }
    assert!(contains(&seen, "DATABASE_URL"), "the requests did reach the vault");
    for value in [PERSONAL_VALUE, DEV_VALUE, DB_VALUE, PROD_VALUE] {
        assert!(!contains(&seen, value), "{value} left the agent");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_cannot_approve_its_own_run() {
    let agent = Agent::seeded().await;
    let app = agent.app().await;
    let mut cli = agent.connect().await;
    let waiting = cli.held(run("dev", &["API_KEY"])).await;
    assert_eq!(waiting.reason, WaitReason::Approval);

    let mut app = app;
    let id = app.approval().await.id;
    let refused = cli.decide(id, Decision::Once).await.unwrap_err();
    assert_eq!(refused.code, ErrorCode::NeedsSession);
    cli.token.clone_from(&app.token);
    let refused = cli.decide(id, Decision::Always).await.unwrap_err();
    assert_eq!(refused.code, ErrorCode::NeedsSession);

    let still = cli.call(RunWait { ticket: waiting.ticket }).await.unwrap();
    assert!(matches!(still, RunReply::Waiting(_)));
}

#[tokio::test(flavor = "multi_thread")]
async fn only_ssp_may_ask_for_values() {
    let agent = Agent::seeded().await;
    let _app = agent.app().await;
    agent.is_cli.store(false, Ordering::SeqCst);
    let mut other = agent.connect().await;

    let refused = other.call(run("dev", &[])).await.unwrap_err();
    assert_eq!(refused.code, ErrorCode::Denied);
    assert_eq!(refused.message, "only ssp may ask for values");

    // The check is made once, on connection. Later `ssp` has closed itself to the agent too.
    agent.is_cli.store(true, Ordering::SeqCst);
    let mut cli = agent.connect().await;
    agent.is_cli.store(false, Ordering::SeqCst);
    cli.held(run("dev", &[])).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_token_dies_with_a_full_lock_but_not_with_a_personal_one() {
    let agent = Agent::seeded().await;
    let mut app = agent.app().await;

    agent.clock.advance(std::time::Duration::from_secs(11 * 60));
    let status = app.call(GetStatus {}).await.unwrap();
    assert_eq!((status.vault, status.personal_open), (VaultState::Open, false));
    let overview = app.call(GetOverview {}).await.unwrap();
    assert_eq!(overview.weak_passwords, None);

    let mut other = agent.connect().await;
    other.call(Lock {}).await.unwrap();
    let dead = app.call(GetOverview {}).await.unwrap_err();
    assert_eq!(dead.code, ErrorCode::NeedsSession);

    // Unlocking elsewhere does not bring the old token back.
    let _second = agent.app().await;
    let dead = app.call(GetOverview {}).await.unwrap_err();
    assert_eq!(dead.code, ErrorCode::NeedsSession);
}
