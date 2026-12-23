//! The life of a vault, and every way a changed or foreign file must be refused.

#![allow(clippy::unwrap_used, reason = "tests")]

use ssp_core::{
    Error, Id, SecretText,
    crypto::KdfParams,
    format::Namespace,
    model::{EnvRecord, EnvSecret, Field, FieldKind, ItemKind, PersonalItem},
    recovery::SecretKey,
    store::{self, COPIES, DeviceRecord, Store},
    vault::{LockedVault, Vault, VaultKey},
};
use std::sync::LazyLock;

/// A small vault, made once because every key derivation takes real time.
struct Sample {
    file: Vec<u8>,
    secret_key: SecretKey,
    env_id: Id,
    personal_id: Id,
}

const PASSWORD: &str = "invented master password";

static SAMPLE: LazyLock<Sample> = LazyLock::new(|| {
    let secret_key = SecretKey::random().unwrap();
    let (mut vault, key) =
        Vault::create(&PASSWORD.into(), &secret_key, KdfParams::MINIMUM, 1_000).unwrap();
    let (env, personal) = (vault.env_keys(&key).unwrap(), vault.personal_keys(&key).unwrap());
    let (env_id, personal_id) = (Id::random().unwrap(), Id::random().unwrap());
    vault.put_env(&env, env_id, &secret("API_KEY", "invented-value-1234")).unwrap();
    vault.put_env(&env, Id::random().unwrap(), &secret("OTHER", "invented-other-99")).unwrap();
    vault.put_personal(&personal, personal_id, &login("invented-login-password")).unwrap();

    Sample { file: vault.to_file(&env, 0, 2_000).unwrap(), secret_key, env_id, personal_id }
});

fn secret(name: &str, value: &str) -> EnvRecord {
    EnvRecord::Secret(EnvSecret {
        project: "demo".into(),
        stage: "dev".into(),
        name: name.into(),
        value: value.into(),
        note: String::new(),
        created_at: 1,
        rotated_at: 1,
        updated_at: 1,
    })
}

fn login(password: &str) -> PersonalItem {
    PersonalItem {
        kind: ItemKind::Login,
        title: "Example".into(),
        fields: vec![Field {
            id: "password".into(),
            label: "Password".into(),
            kind: FieldKind::Password,
            value: password.into(),
        }],
        tags: [].into(),
        favorite: false,
        history: vec![],
        created_at: 1,
        updated_at: 1,
    }
}

fn unlock(file: &[u8]) -> ssp_core::Result<(Vault, VaultKey)> {
    LockedVault::parse(file)?.unlock(&PASSWORD.into(), &SAMPLE.secret_key)
}

/// Recomputes the public checksum, as an attacker who edits the file would.
fn fix_checksum(file: &mut [u8]) {
    use sha2::{Digest, Sha256};
    let body = file.len() - 32;
    let checksum = Sha256::digest(&file[..body]);
    file[body..].copy_from_slice(&checksum);
}

#[test]
fn a_vault_survives_create_edit_password_change_and_reopen() {
    let (mut vault, key) = unlock(&SAMPLE.file).unwrap();
    let env = vault.env_keys(&key).unwrap();
    assert_eq!(
        vault.env_record(&env, SAMPLE.env_id).unwrap(),
        secret("API_KEY", "invented-value-1234")
    );

    vault.put_env(&env, SAMPLE.env_id, &secret("API_KEY", "rotated-value-5678")).unwrap();
    let new: SecretText = "another invented password".into();
    vault.set_password(&key, &new, &SAMPLE.secret_key, KdfParams::MINIMUM).unwrap();
    let file = vault.to_file(&env, 0, 3_000).unwrap();

    assert!(matches!(unlock(&file), Err(Error::WrongCredentials)));
    let (vault, key) = LockedVault::parse(&file).unwrap().unlock(&new, &SAMPLE.secret_key).unwrap();
    assert_eq!(vault.counter(), 2);
    let (env, personal) = (vault.env_keys(&key).unwrap(), vault.personal_keys(&key).unwrap());
    assert_eq!(
        vault.env_record(&env, SAMPLE.env_id).unwrap(),
        secret("API_KEY", "rotated-value-5678")
    );
    assert_eq!(
        vault.personal_item(&personal, SAMPLE.personal_id).unwrap(),
        login("invented-login-password")
    );
    assert_eq!(vault.env_records(&env).unwrap().len(), 2);
}

#[test]
fn the_password_and_the_secret_key_are_both_needed() {
    let vault = LockedVault::parse(&SAMPLE.file).unwrap();
    let other = SecretKey::random().unwrap();
    assert!(matches!(
        vault.unlock(&"wrong".into(), &SAMPLE.secret_key),
        Err(Error::WrongCredentials)
    ));
    assert!(matches!(vault.unlock(&PASSWORD.into(), &other), Err(Error::WrongCredentials)));
}

#[test]
fn values_do_not_appear_in_the_file() {
    for value in ["invented-value", "invented-login", "API_KEY", "Example", "demo"] {
        assert!(!SAMPLE.file.windows(value.len()).any(|part| part == value.as_bytes()));
    }
}

#[test]
fn accidental_damage_and_truncation_are_reported_as_damage() {
    let file = &SAMPLE.file;
    for index in (10..file.len()).step_by(7) {
        let mut changed = file.clone();
        changed[index] ^= 0x10;
        assert!(matches!(LockedVault::parse(&changed), Err(Error::Damaged(_))), "byte {index}");
    }
    for length in (0..file.len()).step_by(13) {
        assert!(LockedVault::parse(&file[..length]).is_err(), "length {length}");
    }
}

#[test]
fn deliberate_changes_are_refused_even_with_a_new_checksum() {
    let (_, key) = unlock(&SAMPLE.file).unwrap();
    let body = SAMPLE.file.len() - 32;
    for index in (14..body).step_by(5) {
        let mut changed = SAMPLE.file.clone();
        changed[index] ^= 1;
        fix_checksum(&mut changed);
        let result = LockedVault::parse(&changed).and_then(|vault| vault.open(&key));
        assert!(result.is_err(), "byte {index}");
    }
}

/// The file's own code already stops these changes, so this checks the second line: an item that
/// is sealed for one place never opens in another, even for code that skips the file check.
#[test]
fn an_item_opens_only_in_its_own_place() {
    let (vault, key) = unlock(&SAMPLE.file).unwrap();
    let (env, personal) = (vault.env_keys(&key).unwrap(), vault.personal_keys(&key).unwrap());

    // The right keys with the other namespace's id find nothing.
    assert!(matches!(vault.env_record(&env, SAMPLE.personal_id), Err(Error::NotFound)));
    assert!(matches!(vault.personal_item(&personal, SAMPLE.env_id), Err(Error::NotFound)));

    // Another vault made with the same password and secret key cannot open the item either.
    let (other, other_key) =
        Vault::create(&PASSWORD.into(), &SAMPLE.secret_key, KdfParams::MINIMUM, 1).unwrap();
    let foreign = other.env_keys(&other_key).unwrap();
    assert!(matches!(vault.env_record(&foreign, SAMPLE.env_id), Err(Error::Tampered(_))));
}

#[test]
fn a_quick_unlock_opens_only_its_own_vault() {
    let (vault, key) = unlock(&SAMPLE.file).unwrap();
    let (right, wrong) = (
        store::pin_key(&"4821".into(), &[1; 16]).unwrap(),
        store::pin_key(&"4822".into(), &[1; 16]).unwrap(),
    );
    let sealed = key.seal_for_quick_unlock(&vault.id(), &right).unwrap();

    let again = VaultKey::open_quick_unlock(&vault.id(), &right, &sealed).unwrap();
    assert!(LockedVault::parse(&SAMPLE.file).unwrap().open(&again).is_ok());
    assert!(matches!(
        VaultKey::open_quick_unlock(&vault.id(), &wrong, &sealed),
        Err(Error::WrongCredentials)
    ));
    assert!(VaultKey::open_quick_unlock(&Id::random().unwrap(), &right, &sealed).is_err());
}

#[test]
fn an_older_vault_and_a_changed_device_record_are_refused() {
    let (vault, key) = unlock(&SAMPLE.file).unwrap();
    let env = vault.env_keys(&key).unwrap();
    let mut record = DeviceRecord::new(vault.id());
    record.counter = 7;
    record.sign(&env).unwrap();
    record.verify(&env).unwrap();
    assert!(matches!(
        store::check_rollback(vault.counter(), record.counter),
        Err(Error::Rollback { found: 1, seen: 7 })
    ));

    record.counter = 1;
    assert!(matches!(record.verify(&env), Err(Error::Tampered(_))));
}

#[test]
fn the_store_keeps_the_last_five_versions() {
    let folder = tempfile::tempdir().unwrap();
    let store = Store::open(folder.path().join("vault")).unwrap();
    assert!(store.load().unwrap().is_none());

    let (mut vault, key) = unlock(&SAMPLE.file).unwrap();
    let env = vault.env_keys(&key).unwrap();
    for time in 0..8 {
        store.save(&vault.to_file(&env, 0, time).unwrap()).unwrap();
    }

    assert_eq!(store.load().unwrap().unwrap().written_at(), 7);
    let times: Vec<_> = store.copies().iter().map(|(_, time)| *time).collect();
    assert_eq!(times, [6, 5, 4, 3, 2]);
    assert_eq!(times.len(), COPIES);
    assert_eq!(vault.count(Namespace::Personal), 1);
}

/// A file written by the first release must open in every later one.
#[test]
fn a_saved_version_1_vault_still_opens() {
    let file = include_bytes!("vectors/vault-v1.ssv");
    let key = SecretKey::from_text(include_str!("vectors/vault-v1.key").trim()).unwrap();
    let (vault, key) = LockedVault::parse(file).unwrap().unlock(&PASSWORD.into(), &key).unwrap();
    let (env, personal) = (vault.env_keys(&key).unwrap(), vault.personal_keys(&key).unwrap());

    let records = vault.env_records(&env).unwrap();
    assert!(records.iter().any(|(_, record)| *record == secret("API_KEY", "invented-value-1234")));
    let items = vault.personal_items(&personal).unwrap();
    assert_eq!(items[0].1, login("invented-login-password"));
}

/// Writes the vectors of [`a_saved_version_1_vault_still_opens`]. Run it by hand only when a new
/// format version needs its own file; never replace an existing one.
#[test]
#[ignore = "writes test vectors"]
fn write_vectors() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/vectors");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("vault-v1.ssv"), &SAMPLE.file).unwrap();
    std::fs::write(folder.join("vault-v1.key"), SAMPLE.secret_key.to_text().expose()).unwrap();
}
