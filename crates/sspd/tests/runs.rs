//! Held runs, approvals and rules.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "test code")]

mod common;

use common::*;
use ssp_core::model::EnvRecord;
use ssp_proto::{ErrorCode, types::*};
use std::time::Duration;

fn run_approval(approval: &Approval) -> &RunApproval {
    match &approval.kind {
        ApprovalKind::Run(run) => run,
        ApprovalKind::Import(_) => panic!("an import"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_held_run_is_approved_once_then_by_a_rule_until_it_is_revoked() {
    let agent = Agent::seeded().await;
    let mut cli = agent.connect().await;
    let waiting = cli.held(run("dev", &["API_KEY"])).await;
    assert_eq!(waiting.reason, WaitReason::Unlock);
    let status = cli.call(GetStatus {}).await.unwrap();
    assert!(status.unlock_wanted && status.waiting == 1);

    let mut app = agent.app().await;
    let held = cli.call(RunWait { ticket: waiting.ticket }).await.unwrap();
    assert!(matches!(held, RunReply::Waiting(w) if w.reason == WaitReason::Approval));
    let approval = app.approval().await;
    assert!(!approval.protected);
    assert_eq!((approval.project.as_str(), approval.caller.pid), ("demo", 4_242));
    assert_eq!(run_approval(&approval).command, COMMAND);
    app.decide(approval.id, Decision::Once).await.unwrap();
    let granted = cli.collect(waiting.ticket).await;
    assert_eq!(values(&granted), [("API_KEY", DEV_VALUE)]);
    assert!(!granted.unmasked);
    let used = cli.call(RunWait { ticket: waiting.ticket }).await.unwrap_err();
    assert_eq!(used.code, ErrorCode::NotFound);

    let waiting = cli.held(run("dev", &["API_KEY"])).await;
    let id = app.approval().await.id;
    app.decide(id, Decision::Always).await.unwrap();
    cli.collect(waiting.ticket).await;
    assert_eq!(values(&cli.granted(run("dev", &["API_KEY"])).await), [("API_KEY", DEV_VALUE)]);

    // Switching masking off is not covered by a rule made with it on.
    let mut unmasked = run("dev", &["API_KEY"]);
    unmasked.unmasked = true;
    let other = cli.held(unmasked).await;
    let id = app.approval().await.id;
    app.decide(id, Decision::Deny).await.unwrap();
    let denied = cli.call(RunWait { ticket: other.ticket }).await.unwrap_err();
    assert_eq!(denied.code, ErrorCode::Denied);

    let rules = app.call(ListRules {}).await.unwrap();
    assert_eq!(rules.len(), 1);
    assert!(rules[0].last_used_at.is_some() && rules[0].expires_at.is_none());
    app.call(RevokeRule { id: rules[0].id }).await.unwrap();
    cli.held(run("dev", &["API_KEY"])).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rule_does_not_reach_another_folder_or_another_key() {
    let agent = Agent::seeded().await;
    let mut app = agent.app().await;
    let mut cli = agent.connect().await;
    let waiting = cli.held(run("dev", &["API_KEY"])).await;
    let id = app.approval().await.id;
    app.decide(id, Decision::Always).await.unwrap();
    cli.collect(waiting.ticket).await;

    let mut copy = agent.connect_in("other").await;
    let elsewhere = copy.held(run("dev", &["API_KEY"])).await;
    let approval = app.approval().await;
    assert_eq!(run_approval(&approval).root, agent.path("other"));
    app.decide(approval.id, Decision::Deny).await.unwrap();
    copy.call(RunWait { ticket: elsewhere.ticket }).await.unwrap_err();

    // No key list means every key, which is more than the rule has.
    cli.held(run("dev", &[])).await;
    let approval = app.approval().await;
    let asked = run_approval(&approval);
    assert_eq!(asked.new_keys.iter().collect::<Vec<_>>(), ["DATABASE_URL"]);
    assert_eq!(asked.keys.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn eight_hour_rules_end_with_time_and_with_a_lock() {
    let agent = Agent::seeded().await;
    let mut app = agent.app().await;
    let mut cli = agent.connect().await;
    let waiting = cli.held(run("dev", &["API_KEY"])).await;
    let id = app.approval().await.id;
    app.decide(id, Decision::EightHours).await.unwrap();
    cli.collect(waiting.ticket).await;
    cli.granted(run("dev", &["API_KEY"])).await;

    app.call(Lock {}).await.unwrap();
    app.unlock().await;
    let waiting = cli.held(run("dev", &["API_KEY"])).await;
    let id = app.approval().await.id;
    app.decide(id, Decision::EightHours).await.unwrap();
    cli.collect(waiting.ticket).await;

    // Use keeps the vault open past the rule's end.
    agent.clock.advance(Duration::from_secs(7 * 3_600));
    cli.granted(run("dev", &["API_KEY"])).await;
    agent.clock.advance(Duration::from_secs(3_600 + 1));
    cli.held(run("dev", &["API_KEY"])).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lock_takes_back_an_approval_that_was_not_collected() {
    let agent = Agent::seeded().await;
    let mut app = agent.app().await;
    let mut cli = agent.connect().await;
    let waiting = cli.held(run("dev", &["API_KEY"])).await;
    let id = app.approval().await.id;
    app.decide(id, Decision::Once).await.unwrap();
    app.call(Lock {}).await.unwrap();

    let held = cli.call(RunWait { ticket: waiting.ticket }).await.unwrap();
    assert!(matches!(held, RunReply::Waiting(w) if w.reason == WaitReason::Unlock));
    app.unlock().await;
    let again = app.approval().await;
    assert_ne!(again.id, id);
    let stale = app.decide(id, Decision::Once).await.unwrap_err();
    assert_eq!(stale.code, ErrorCode::NotFound);
}

#[tokio::test(flavor = "multi_thread")]
async fn production_is_approved_every_time_with_a_proof() {
    let agent = Agent::seeded().await;
    let mut app = agent.app().await;
    let mut cli = agent.connect().await;

    for _ in 0..2 {
        let waiting = cli.held(run("prod", &[])).await;
        let approval = app.approval().await;
        assert!(approval.protected);
        for decision in [Decision::EightHours, Decision::Always] {
            let proof = Some(Proof::Password(PASSWORD.into()));
            let lasting = Decide { id: approval.id, decision, proof };
            assert_eq!(app.call(lasting).await.unwrap_err().code, ErrorCode::Invalid);
        }
        let bare = app.decide(approval.id, Decision::Once).await.unwrap_err();
        assert_eq!(bare.code, ErrorCode::NeedsProof);
        let proof = Some(Proof::Password("invented wrong password".into()));
        let wrong = Decide { id: approval.id, decision: Decision::Once, proof };
        assert_eq!(app.call(wrong).await.unwrap_err().code, ErrorCode::WrongCredentials);

        let proof = Some(Proof::Password(PASSWORD.into()));
        app.call(Decide { id: approval.id, decision: Decision::Once, proof }).await.unwrap();
        assert_eq!(values(&cli.collect(waiting.ticket).await), [("API_KEY", PROD_VALUE)]);
    }
    assert!(app.call(ListRules {}).await.unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_saved_rule_stops_working_when_its_stage_becomes_protected() {
    let agent = Agent::seeded().await;
    let mut app = agent.app().await;
    let mut cli = agent.connect().await;
    let waiting = cli.held(run("dev", &["API_KEY"])).await;
    let id = app.approval().await.id;
    app.decide(id, Decision::Always).await.unwrap();
    cli.collect(waiting.ticket).await;

    app.call(Lock {}).await.unwrap();
    agent.edit(|draft| {
        let records = draft.vault.env_records(draft.env).unwrap();
        for (id, record) in records {
            if let EnvRecord::Project(mut project) = record {
                project.stages[0].protected = true;
                draft.vault.put_env(draft.env, id, &EnvRecord::Project(project)).unwrap();
            }
        }
    });
    app.unlock().await;

    cli.held(run("dev", &["API_KEY"])).await;
    let approval = app.approval().await;
    assert!(approval.protected);
    assert_eq!(app.call(ListRules {}).await.unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_ticket_works_only_on_its_connection_and_ends_with_it() {
    let agent = Agent::seeded().await;
    let mut app = agent.app().await;
    let mut cli = agent.connect().await;
    let waiting = cli.held(run("dev", &["API_KEY"])).await;
    let id = app.approval().await.id;

    let mut thief = agent.connect().await;
    let stolen = thief.call(RunWait { ticket: waiting.ticket }).await.unwrap_err();
    assert_eq!(stolen.code, ErrorCode::NotFound);
    app.decide(id, Decision::Once).await.unwrap();
    let stolen = thief.call(RunWait { ticket: waiting.ticket }).await.unwrap_err();
    assert_eq!(stolen.code, ErrorCode::NotFound);
    cli.collect(waiting.ticket).await;

    cli.held(run("dev", &["API_KEY"])).await;
    let id = app.approval().await.id;
    drop(cli);
    for _ in 0..100 {
        if app.call(ListApprovals {}).await.unwrap().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let gone = app.decide(id, Decision::Always).await.unwrap_err();
    assert_eq!(gone.code, ErrorCode::NotFound);
    assert!(app.call(ListRules {}).await.unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn only_so_many_wait_and_not_forever() {
    let agent = Agent::seeded().await;
    let mut app = agent.app().await;
    let mut cli = agent.connect().await;
    let first = cli.held(run("dev", &["API_KEY"])).await;
    for _ in 1..16 {
        cli.held(run("dev", &["API_KEY"])).await;
    }
    let full = cli.call(run("dev", &["API_KEY"])).await.unwrap_err();
    assert_eq!(full.code, ErrorCode::Conflict);

    agent.clock.advance(Duration::from_secs(601));
    let late = cli.call(RunWait { ticket: first.ticket }).await.unwrap_err();
    assert_eq!(late.code, ErrorCode::TimedOut);
    assert!(app.call(ListApprovals {}).await.unwrap().is_empty());
    cli.held(run("dev", &["API_KEY"])).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn runs_that_make_no_sense_are_refused() {
    let agent = Agent::seeded().await;
    let _app = agent.app().await;
    let mut cli = agent.connect().await;

    let relative = RunEnv { command: vec!["bun".into()], ..run("dev", &[]) };
    let zero = RunEnv { command: vec!["/bin/x\0".into()], ..run("dev", &[]) };
    let long = RunEnv { command: vec![format!("/{}", "x".repeat(300_000))], ..run("dev", &[]) };
    for bad in [relative, zero, long, run("dev", &["LD_PRELOAD"])] {
        assert_eq!(cli.call(bad).await.unwrap_err().code, ErrorCode::Invalid);
    }
    let missing = cli.call(run("dev", &["ABSENT"])).await.unwrap_err();
    assert_eq!(missing.code, ErrorCode::NotFound);
    assert!(missing.message.contains("ABSENT"));
    let none = RunEnv { allow_missing: true, ..run("dev", &["ABSENT"]) };
    assert_eq!(cli.call(none).await.unwrap_err().code, ErrorCode::NotFound);
    let stage = cli.call(run("staging", &[])).await.unwrap_err();
    assert_eq!(stage.code, ErrorCode::NotFound);
    let by_origin =
        RunEnv { project: ProjectRef::Origin("example.invalid/demo".into()), ..run("dev", &[]) };
    cli.held(by_origin).await;
}

/// `.ssp.toml` lists what a project needs, and a stage may hold only a part of it.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_allows_missing_keys_gets_only_the_ones_that_exist() {
    let agent = Agent::seeded().await;
    let mut app = agent.app().await;
    let mut cli = agent.connect().await;

    let asked = RunEnv { allow_missing: true, ..run("dev", &["API_KEY", "ABSENT"]) };
    let waiting = cli.held(asked).await;
    let approval = app.approval().await;
    let ApprovalKind::Run(shown) = &approval.kind else { panic!("an import") };
    assert_eq!(shown.keys.iter().collect::<Vec<_>>(), ["API_KEY"]);
    app.decide(approval.id, Decision::Once).await.unwrap();
    assert_eq!(values(&cli.collect(waiting.ticket).await), [("API_KEY", DEV_VALUE)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_offered_import_is_stored_only_after_approval() {
    let agent = Agent::seeded().await;
    let mut app = agent.app().await;
    let mut cli = agent.connect().await;
    let offer = |stage: &str| OfferImport {
        project: ProjectRef::Id("demo".into()),
        name: "Demo".into(),
        stage: stage.into(),
        values: vec![
            NamedValue { name: "API_KEY".into(), value: DEV_VALUE.into() },
            NamedValue { name: "NEW_KEY".into(), value: "invented-new-value".into() },
        ],
    };

    // The caller learns nothing about which values it guessed right before the approval.
    let ImportReply::Waiting(waiting) = cli.call(offer("dev")).await.unwrap() else {
        panic!("stored without approval")
    };
    let approval = app.approval().await;
    let ApprovalKind::Import(changes) = &approval.kind else { panic!("a run") };
    assert_eq!(changes.unchanged, 1);
    assert_eq!(changes.added.iter().collect::<Vec<_>>(), ["NEW_KEY"]);
    let lasting = app.decide(approval.id, Decision::Always).await.unwrap_err();
    assert_eq!(lasting.code, ErrorCode::Invalid);
    app.decide(approval.id, Decision::Once).await.unwrap();
    let stored = cli.call(ImportWait { ticket: waiting.ticket }).await.unwrap();
    assert!(matches!(stored, ImportReply::Stored(r) if (r.added, r.unchanged) == (1, 1)));
    let waiting = cli.held(run("dev", &["NEW_KEY"])).await;
    let id = app.approval().await.id;
    app.decide(id, Decision::Once).await.unwrap();
    assert_eq!(values(&cli.collect(waiting.ticket).await), [("NEW_KEY", "invented-new-value")]);

    cli.call(offer("prod")).await.unwrap();
    let approval = app.approval().await;
    assert!(approval.protected);
    let bare = app.decide(approval.id, Decision::Once).await.unwrap_err();
    assert_eq!(bare.code, ErrorCode::NeedsProof);
}
