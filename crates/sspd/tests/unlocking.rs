//! Unlocking, its limits, locking and restoring.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "test code")]

mod common;

use common::*;
use ssp_core::recovery::SecretKey;
use ssp_proto::{ErrorCode, types::*};
use sspd::session_events::SessionEvent;
use std::{fs, os::unix::fs::PermissionsExt, time::Duration};

const MINUTE: Duration = Duration::from_secs(60);

fn wrong() -> Unlock {
    Unlock { password: "invented wrong password".into(), accept_rollback: false }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_day_with_a_new_vault() {
    let agent = Agent::empty().await;
    let mut app = agent.connect().await;
    assert_eq!(app.call(GetStatus {}).await.unwrap().vault, VaultState::Missing);
    let refused = app.call(CreateVault { password: "too short".into() }).await.unwrap_err();
    assert_eq!(refused.code, ErrorCode::Invalid);

    let session = app.call(CreateVault { password: PASSWORD.into() }).await.unwrap();
    app.token = Some(session.token);
    let again = app.call(CreateVault { password: PASSWORD.into() }).await.unwrap_err();
    assert_eq!(again.code, ErrorCode::VaultExists);

    // The first kit needs no password, for the connection that made the vault and for 10 minutes.
    let kit = |password| SaveRecoveryKit { path: agent.path("kit.pdf"), password };
    let mut later = agent.app().await;
    let refused = later.call(kit(None)).await.unwrap_err();
    assert_eq!(refused.code, ErrorCode::NeedsProof);
    agent.clock.advance(11 * MINUTE);
    let refused = app.call(kit(None)).await.unwrap_err();
    assert_eq!(refused.code, ErrorCode::NeedsProof);

    let bad_pin = app.call(SetPin { password: PASSWORD.into(), pin: "12".into() }).await;
    assert_eq!(bad_pin.unwrap_err().code, ErrorCode::Invalid);
    app.call(SetPin { password: PASSWORD.into(), pin: PIN.into() }).await.unwrap();
    app.call(Lock {}).await.unwrap();
    let status = app.call(GetStatus {}).await.unwrap();
    assert_eq!(status.vault, VaultState::Locked);
    assert!(status.pin_ready && status.quick_unlock_until.is_some());

    let session = app.call(UnlockPin { pin: PIN.into() }).await.unwrap();
    app.token = Some(session.token);
    let overview = app.call(GetOverview {}).await.unwrap();
    assert!(overview.has_pin && !overview.drill_due && overview.last_backup_at.is_none());

    let backup = BackUpNow { folder: Some(agent.path("backups")) };
    let made = app.call(backup).await.unwrap();
    let mode = fs::metadata(&made.path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    assert_eq!(app.call(GetSettings {}).await.unwrap().backup_folder, Some(agent.path("backups")));
    assert!(app.call(GetOverview {}).await.unwrap().last_backup_at.is_some());

    let copies = app.call(ListCopies {}).await.unwrap();
    let newest = copies.first().unwrap().clone();
    let restore = RestoreCopy {
        number: newest.number,
        written_at: newest.written_at,
        password: PASSWORD.into(),
    };
    // Numbers shift with every write, so a copy is only taken when it is the one that was meant.
    let shifted = RestoreCopy { written_at: newest.written_at - 1, ..restore.clone() };
    assert_eq!(app.call(shifted).await.unwrap_err().code, ErrorCode::Conflict);
    app.call(restore).await.unwrap();
    app.call(DrillDone {}).await.unwrap();

    let new = "invented second password";
    let change = ChangePassword { current: PASSWORD.into(), new: new.into() };
    app.call(change).await.unwrap();
    app.call(Lock {}).await.unwrap();
    let old = app.call(Unlock { password: PASSWORD.into(), accept_rollback: false }).await;
    assert_eq!(old.unwrap_err().code, ErrorCode::WrongCredentials);
    let session = app.call(Unlock { password: new.into(), accept_rollback: false }).await.unwrap();
    app.token = Some(session.token);

    let entries = app.call(ListActivity { before: None, limit: 200 }).await.unwrap();
    for event in [
        ActivityEvent::Unlocked,
        ActivityEvent::Locked,
        ActivityEvent::BackedUp,
        ActivityEvent::Restored,
        ActivityEvent::UnlockFailed,
        ActivityEvent::SettingsChanged,
    ] {
        assert!(entries.iter().any(|entry| entry.event == event), "{event:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn three_wrong_pins_need_the_master_password() {
    let agent = Agent::seeded().await;
    let mut app = agent.app().await;
    app.call(SetPin { password: PASSWORD.into(), pin: PIN.into() }).await.unwrap();

    // Wrong PINs given as proofs count toward the same three.
    let export = Export {
        folder: agent.path("backups"),
        passphrase: "invented passphrase".into(),
        proof: Proof::Pin("000000".into()),
    };
    assert_eq!(app.call(export).await.unwrap_err().code, ErrorCode::WrongCredentials);
    app.call(Lock {}).await.unwrap();
    let second = app.call(UnlockPin { pin: "000000".into() }).await.unwrap_err();
    assert_eq!(second.code, ErrorCode::WrongCredentials);
    let third = app.call(UnlockPin { pin: "000000".into() }).await.unwrap_err();
    assert_eq!(third.code, ErrorCode::NeedsPassword);

    let right = app.call(UnlockPin { pin: PIN.into() }).await.unwrap_err();
    assert_eq!(right.code, ErrorCode::NeedsPassword);
    assert!(!app.call(GetStatus {}).await.unwrap().pin_ready);

    app.unlock().await;
    app.call(Lock {}).await.unwrap();
    app.call(UnlockPin { pin: PIN.into() }).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_pin_stops_working_when_the_window_ends() {
    let agent = Agent::seeded().await;
    let mut app = agent.app().await;
    app.call(SetPin { password: PASSWORD.into(), pin: PIN.into() }).await.unwrap();
    app.call(Lock {}).await.unwrap();

    agent.clock.advance(24 * 60 * MINUTE + MINUTE);
    assert!(!app.call(GetStatus {}).await.unwrap().pin_ready);
    let late = app.call(UnlockPin { pin: PIN.into() }).await.unwrap_err();
    assert_eq!(late.code, ErrorCode::NeedsPassword);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_security_key_unlocks_and_proves() {
    let agent = Agent::seeded().await;
    let mut app = agent.app().await;
    let add = AddSecurityKey { password: PASSWORD.into(), key_pin: None };
    app.call(add).await.unwrap();
    app.call(Lock {}).await.unwrap();
    assert!(app.call(GetStatus {}).await.unwrap().security_key_ready);

    let session = app.call(UnlockSecurityKey { key_pin: None }).await.unwrap();
    app.token = Some(session.token);
    let mut cli = agent.connect().await;
    let waiting = cli.held(run("prod", &[])).await;
    let id = app.approval().await.id;
    let proof = Some(Proof::SecurityKey(None));
    app.call(Decide { id, decision: Decision::Once, proof }).await.unwrap();
    assert_eq!(values(&cli.collect(waiting.ticket).await), [("API_KEY", PROD_VALUE)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn wrong_passwords_slow_down_after_the_fifth() {
    let agent = Agent::seeded().await;
    let mut app = agent.connect().await;
    let right = || Unlock { password: PASSWORD.into(), accept_rollback: false };
    for _ in 0..5 {
        assert_eq!(app.call(wrong()).await.unwrap_err().code, ErrorCode::WrongCredentials);
    }

    let refused = app.call(right()).await.unwrap_err();
    assert_eq!(refused.code, ErrorCode::TooManyAttempts);
    assert!(refused.retry_at.is_some());
    assert_eq!(app.call(GetStatus {}).await.unwrap().vault, VaultState::Locked);
    assert!(app.call(GetStatus {}).await.unwrap().retry_at.is_some());

    // The next wrong one doubles the wait.
    agent.clock.advance(Duration::from_secs(31));
    assert_eq!(app.call(wrong()).await.unwrap_err().code, ErrorCode::WrongCredentials);
    agent.clock.advance(Duration::from_secs(31));
    assert_eq!(app.call(right()).await.unwrap_err().code, ErrorCode::TooManyAttempts);
    agent.clock.advance(Duration::from_secs(30));
    app.unlock().await;
    let entries = app.call(ListActivity { before: None, limit: 200 }).await.unwrap();
    let failed = entries.iter().filter(|e| e.event == ActivityEvent::UnlockFailed).count();
    assert_eq!(failed, 6);
}

#[tokio::test(flavor = "multi_thread")]
async fn idle_time_locks_personal_items_first_and_then_everything() {
    let agent = Agent::seeded().await;
    let mut app = agent.app().await;
    let mut other = agent.connect().await;

    // The app reads lists again on its own, so they do not keep personal items open. Input does.
    agent.clock.advance(9 * MINUTE);
    app.call(Touch { personal: true }).await.unwrap();
    agent.clock.advance(9 * MINUTE);
    app.call(ListItems {}).await.unwrap();
    app.call(Touch { personal: false }).await.unwrap();
    assert!(other.call(GetStatus {}).await.unwrap().personal_open);
    agent.clock.advance(2 * MINUTE);
    let status = other.call(GetStatus {}).await.unwrap();
    assert!(!status.personal_open && status.personal_locks_at.is_none());
    assert_eq!(status.vault, VaultState::Open);

    // Plain requests and lists do not keep the vault open, input in the app does.
    agent.clock.advance(7 * 60 * MINUTE);
    app.call(Touch { personal: false }).await.unwrap();
    agent.clock.advance(7 * 60 * MINUTE);
    other.call(ListKeys { project: None, stage: None }).await.unwrap();
    other.call(GetStatus {}).await.unwrap();
    app.call(GetOverview {}).await.unwrap();
    agent.clock.advance(61 * MINUTE);
    assert_eq!(other.call(GetStatus {}).await.unwrap().vault, VaultState::Locked);
    let locked = other.call(ListKeys { project: None, stage: None }).await.unwrap_err();
    assert_eq!(locked.code, ErrorCode::Locked);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_screen_lock_locks_everything_and_wakes_watchers() {
    let agent = Agent::seeded().await;
    let _app = agent.app().await;
    let mut watcher = agent.connect().await;
    let status = watcher.call(GetStatus {}).await.unwrap();

    agent.events.send(SessionEvent::ScreenLocked).await.unwrap();
    let mut revision = status.revision;
    loop {
        let next = watcher.call(Watch { revision }).await.unwrap();
        if next.vault == VaultState::Locked {
            break;
        }
        revision = next.revision;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_older_vault_opens_only_when_the_user_accepts_it() {
    let agent = Agent::seeded().await;
    let vault = agent.store().vault_path();
    let old = fs::read(&vault).unwrap();
    let mut app = agent.app().await;
    app.call(UpdateSettings { settings: Default::default() }).await.unwrap();
    app.call(Lock {}).await.unwrap();
    fs::write(&vault, old).unwrap();

    let mut unlock = Unlock { password: PASSWORD.into(), accept_rollback: false };
    assert_eq!(app.call(unlock.clone()).await.unwrap_err().code, ErrorCode::Rollback);
    assert_eq!(app.call(GetStatus {}).await.unwrap().vault, VaultState::Locked);
    unlock.accept_rollback = true;
    app.call(unlock).await.unwrap();
    app.call(Lock {}).await.unwrap();
    app.unlock().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_backup_restores_onto_a_clean_device_with_the_kit_and_password() {
    let first = Agent::seeded().await;
    let mut app = first.app().await;
    let mut cli = first.connect().await;
    let waiting = cli.held(run("dev", &["API_KEY"])).await;
    let id = app.approval().await.id;
    app.decide(id, Decision::Always).await.unwrap();
    cli.collect(waiting.ticket).await;
    let backup = app.call(BackUpNow { folder: Some(first.path("backups")) }).await.unwrap();
    let secret_key = first.keys.0.lock().unwrap().values().next().unwrap().to_text();
    let restore = RestoreBackup { path: backup.path, secret_key, password: PASSWORD.into() };

    // While the vault is open, only its session may replace it.
    let mut stranger = first.connect().await;
    let refused = stranger.call(restore.clone()).await.unwrap_err();
    assert_eq!(refused.code, ErrorCode::NeedsSession);

    let second = Agent::empty().await;
    let mut clean = second.connect().await;
    let mistyped = RestoreBackup { password: "invented wrong password".into(), ..restore.clone() };
    let refused = clean.call(mistyped).await.unwrap_err();
    assert_eq!(refused.code, ErrorCode::WrongCredentials);
    assert!(second.keys.0.lock().unwrap().is_empty());
    assert_eq!(clean.call(GetStatus {}).await.unwrap().vault, VaultState::Missing);

    let session = clean.call(restore.clone()).await.unwrap();
    clean.token = Some(session.token);
    assert!(clean.call(ListRules {}).await.unwrap().is_empty());
    let mut cli = second.connect().await;
    let waiting = cli.held(run("dev", &["API_KEY"])).await;
    let id = clean.approval().await.id;
    clean.decide(id, Decision::Once).await.unwrap();
    assert_eq!(values(&cli.collect(waiting.ticket).await), [("API_KEY", DEV_VALUE)]);

    // A file that cannot be opened may be replaced without a session, and is kept.
    clean.call(Lock {}).await.unwrap();
    fs::write(second.store().vault_path(), "not a vault").unwrap();
    assert_eq!(clean.call(GetStatus {}).await.unwrap().vault, VaultState::Damaged);
    clean.token = None;
    clean.call(restore).await.unwrap();
    let kept = fs::read_dir(second.folder.path().join("data"))
        .unwrap()
        .filter_map(Result::ok)
        .find(|entry| entry.file_name().to_string_lossy().starts_with("vault.ssv.replaced-"))
        .unwrap();
    assert_eq!(fs::read(kept.path()).unwrap(), b"not a vault");
}

/// A hostile program brings its own vault, with the same project, its own values and a key and
/// password that it knows. Restoring it while the vault is locked is allowed.
#[tokio::test(flavor = "multi_thread")]
async fn a_brought_vault_cannot_answer_what_waits_for_the_users_vault() {
    let (agent, hostile) = (Agent::seeded().await, Agent::seeded().await);
    let folder = Some(hostile.path("backups"));
    let backup = hostile.app().await.call(BackUpNow { folder }).await.unwrap();
    let (id, key) =
        hostile.keys.0.lock().unwrap().iter().next().map(|(i, k)| (*i, k.clone())).unwrap();
    let restore =
        RestoreBackup { path: backup.path, secret_key: key.to_text(), password: PASSWORD.into() };

    let mut cli = agent.connect().await;
    let waiting = cli.held(run("dev", &[])).await;
    let mut attacker = agent.connect().await;
    for _ in 0..3 {
        assert_eq!(attacker.call(wrong()).await.unwrap_err().code, ErrorCode::WrongCredentials);
    }

    // A key that is already kept for a vault is never replaced.
    let kept = SecretKey::random().unwrap();
    agent.keys.0.lock().unwrap().insert(id, kept.clone());
    let refused = attacker.call(restore.clone()).await.unwrap_err();
    assert_eq!(refused.code, ErrorCode::Conflict);
    assert_eq!(agent.keys.0.lock().unwrap()[&id].expose(), kept.expose());
    agent.keys.0.lock().unwrap().remove(&id);

    // Its right password does not end the count of wrong ones.
    for _ in 0..2 {
        assert_eq!(attacker.call(wrong()).await.unwrap_err().code, ErrorCode::WrongCredentials);
    }
    let slowed = attacker.call(restore.clone()).await.unwrap_err();
    assert_eq!(slowed.code, ErrorCode::TooManyAttempts);
    agent.clock.advance(Duration::from_secs(31));

    let session = attacker.call(restore).await.unwrap();
    attacker.token = Some(session.token);
    assert!(attacker.call(ListApprovals {}).await.unwrap().is_empty());
    let ended = cli.call(RunWait { ticket: waiting.ticket }).await.unwrap_err();
    assert_eq!(ended.code, ErrorCode::Conflict);
    let known = attacker.call(ListActivity { before: None, limit: 200 }).await.unwrap();
    assert!(known.iter().all(|entry| entry.event != ActivityEvent::UnlockFailed));
}
