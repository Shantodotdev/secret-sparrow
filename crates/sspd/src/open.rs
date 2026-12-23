//! The vault while it is open: its keys, and the one way to change it.

use crate::{clock, quick::QuickUnlock};
use ssp_core::{
    Error, Id, Result, SecretText,
    crypto::KdfParams,
    model::{EnvRecord, Settings},
    recovery::SecretKey,
    store::{self, DeviceRecord, Store},
    vault::{EnvKeys, LockedVault, PersonalKeys, Vault, VaultKey},
};
use ssp_proto::{ErrorCode, ProtoError};
use std::{collections::HashMap, sync::Mutex};

/// The highest version number taken from a device record that is not authentic.
const MAX_UNVERIFIED_COUNTER: u64 = 1 << 48;

/// An unlocked vault. Dropping it wipes every key.
pub struct OpenVault {
    store: Store,
    vault: Vault,
    env: EnvKeys,
    /// None while personal items are locked. No request from a plain connection ever gets it.
    personal: Option<PersonalKeys>,
    record: DeviceRecord,
    /// Password estimates, by a keyed digest of what was estimated. They take about a millisecond
    /// each, which adds up, and are forgotten when personal items lock.
    estimates: Mutex<Estimates>,
}

/// Known password estimates.
pub type Estimates = HashMap<[u8; 32], ssp_proto::types::Strength>;

impl OpenVault {
    /// Creates the vault of this device. Fails when one exists.
    pub fn create(
        store: &Store,
        password: &SecretText,
        secret_key: &SecretKey,
        kdf: KdfParams,
    ) -> Result<(Self, QuickUnlock)> {
        Self::create_keeping(store, password, secret_key, kdf, |_| Ok::<_, Error>(()))
    }

    /// Like [`OpenVault::create`], and hands the new vault's id to `keep` before anything is
    /// written. The caller stores the secret key there, so no vault is ever left without it.
    pub fn create_keeping<E: From<Error>>(
        store: &Store,
        password: &SecretText,
        secret_key: &SecretKey,
        kdf: KdfParams,
        keep: impl FnOnce(&Id) -> std::result::Result<(), E>,
    ) -> std::result::Result<(Self, QuickUnlock), E> {
        if store.vault_path().symlink_metadata().is_ok() {
            return Err(Error::invalid("a vault already exists").into());
        }

        let (vault, key) = Vault::create(password, secret_key, kdf, clock::wall_ms())?;
        keep(&vault.id())?;
        let mut record = DeviceRecord::new(vault.id());
        record.last_drill_at = Some(clock::wall_ms());

        Ok(Self::start(store, vault, &key, record)?)
    }

    /// Full unlock with the master password.
    ///
    /// Fails with [`Error::Rollback`] when the vault is older than the last one seen here, and
    /// with [`Error::Tampered`] when the device record was changed or belongs to another vault,
    /// unless the user has accepted that.
    pub fn unlock(
        store: &Store,
        password: &SecretText,
        secret_key: &SecretKey,
        accept_rollback: bool,
    ) -> std::result::Result<(Self, QuickUnlock), UnlockError> {
        let locked = store.load()?.ok_or(Error::NotFound)?;
        let (_, key) = locked.unlock(password, secret_key)?;

        Self::finish_unlock(store, &key, accept_rollback)
    }

    /// The second half of a full unlock, for a vault key that the master password just gave.
    ///
    /// The agent derives the key without holding its state lock, so this reads the file again:
    /// a change written in the meantime is kept. Fails like [`OpenVault::unlock`].
    pub fn finish_unlock(
        store: &Store,
        key: &VaultKey,
        accept_rollback: bool,
    ) -> std::result::Result<(Self, QuickUnlock), UnlockError> {
        let vault = store.load()?.ok_or(Error::NotFound)?.open(key)?;
        let env = vault.env_keys(key)?;

        let (record, trusted) = match check_record(store, &vault, &env) {
            Ok(record) => (record, true),
            Err((_, record)) if accept_rollback => (*record, false),
            Err((error, _)) => return Err(UnlockError::NotTheLatest(error)),
        };
        if trusted {
            let personal = vault.personal_keys(key)?;
            let quick = QuickUnlock::start(key, vault.id(), &env, &record)?;
            let mut open = Self::assemble(store, vault, env, personal, record);
            open.remember_version()?;
            return Ok((open, quick));
        }

        // Writing the vault again puts it above every version seen before, so the older file
        // that was accepted is now the latest one.
        Ok(Self::start(store, vault, key, record)?)
    }

    /// Opens the vault again with a key from a quick unlock.
    pub fn reopen(store: &Store, key: &VaultKey) -> std::result::Result<Self, UnlockError> {
        let vault = store.load()?.ok_or(Error::NotFound)?.open(key)?;
        let env = vault.env_keys(key)?;
        let record =
            check_record(store, &vault, &env).map_err(|(e, _)| UnlockError::NotTheLatest(e))?;
        let personal = vault.personal_keys(key)?;

        Ok(Self::assemble(store, vault, env, personal, record))
    }

    fn assemble(
        store: &Store,
        vault: Vault,
        env: EnvKeys,
        personal: PersonalKeys,
        record: DeviceRecord,
    ) -> Self {
        Self {
            store: store.clone(),
            vault,
            env,
            personal: Some(personal),
            record,
            estimates: Mutex::default(),
        }
    }

    /// Puts a backup in place of the current vault, on this or a new device.
    ///
    /// Approval rules are left behind, because they name folders and programs of the device the
    /// backup was made on, and one of them may have been revoked since.
    pub fn restore(
        store: &Store,
        backup: &LockedVault,
        password: &SecretText,
        secret_key: &SecretKey,
    ) -> Result<(Self, QuickUnlock)> {
        let (mut vault, key) = backup.unlock(password, secret_key)?;
        let env = vault.env_keys(&key)?;
        for (id, record) in vault.env_records(&env)? {
            if matches!(record, EnvRecord::Rule(_)) {
                vault.remove(ssp_core::format::Namespace::Env, id)?;
            }
        }

        let mut record = DeviceRecord::new(vault.id());
        if let Ok(Some(previous)) = store.load_device()
            && previous.vault_id == vault.id()
        {
            // An authentic record of this device keeps its PIN and security key. From any other
            // one only the counter is used, which can do no more than raise the next version. The
            // limit keeps a changed record from using up all versions there are.
            if previous.verify(&env).is_ok() {
                record = previous;
            } else {
                record.counter = previous.counter.min(MAX_UNVERIFIED_COUNTER);
            }
        }
        record.last_drill_at = Some(clock::wall_ms());

        Self::start(store, vault, &key, record)
    }

    /// Opens the keys of a vault and writes its next version together with the device record.
    fn start(
        store: &Store,
        vault: Vault,
        key: &VaultKey,
        record: DeviceRecord,
    ) -> Result<(Self, QuickUnlock)> {
        let (env, personal) = (vault.env_keys(key)?, vault.personal_keys(key)?);
        let quick = QuickUnlock::start(key, vault.id(), &env, &record)?;
        let mut open = Self::assemble(store, vault, env, personal, record);
        open.change(|_| Ok(()))?;

        Ok((open, quick))
    }

    /// The vault's content, still sealed.
    pub const fn vault(&self) -> &Vault {
        &self.vault
    }

    /// The keys of the `env` half.
    pub const fn env(&self) -> &EnvKeys {
        &self.env
    }

    /// The keys of the `personal` half, or an error that asks for an unlock.
    pub fn personal(&self) -> std::result::Result<&PersonalKeys, ProtoError> {
        self.personal
            .as_ref()
            .ok_or_else(|| ProtoError::new(ErrorCode::PersonalLocked, "personal items are locked"))
    }

    /// Whether personal items are open.
    pub const fn personal_open(&self) -> bool {
        self.personal.is_some()
    }

    /// Wipes the keys of the `personal` half.
    pub fn lock_personal(&mut self) {
        self.personal = None;
        self.estimates = Mutex::default();
    }

    /// The password estimates made since personal items were opened.
    pub const fn estimates(&self) -> &Mutex<Estimates> {
        &self.estimates
    }

    /// The folder with the vault.
    pub const fn store(&self) -> &Store {
        &self.store
    }

    /// What this device remembers about the vault.
    pub const fn record(&self) -> &DeviceRecord {
        &self.record
    }

    /// Changes the vault and writes it. Nothing changes when the closure or the write fails.
    pub fn change<T, E: From<Error>>(
        &mut self,
        change: impl FnOnce(&mut Draft<'_>) -> std::result::Result<T, E>,
    ) -> std::result::Result<T, E> {
        let mut draft =
            Draft { vault: self.vault.clone(), env: &self.env, personal: self.personal.as_ref() };
        let result = change(&mut draft)?;
        let mut vault = draft.vault;

        let file = vault.to_file(&self.env, self.record.counter, clock::wall_ms())?;
        self.store.save(&file)?;
        self.vault = vault;
        self.remember_version()?;

        Ok(result)
    }

    /// The vault as a file of its own, for a backup.
    pub fn sealed_copy(&self, at: i64) -> Result<Vec<u8>> {
        self.vault.clone().to_file(&self.env, self.record.counter, at)
    }

    /// Changes the device record and writes it.
    pub fn change_record(&mut self, change: impl FnOnce(&mut DeviceRecord)) -> Result<()> {
        let mut record = self.record.clone();
        change(&mut record);
        record.sign(&self.env)?;
        self.store.save_device(&record)?;
        self.record = record;

        Ok(())
    }

    /// The settings, or the defaults when none were saved.
    pub fn settings(&self) -> Result<Settings> {
        let saved = self.vault.env_records(&self.env)?.into_iter().find_map(|(_, record)| {
            if let EnvRecord::Settings(settings) = record { Some(settings) } else { None }
        });

        Ok(saved.unwrap_or_default())
    }

    /// Checks the master password again, and gives the vault key for a change that needs it.
    pub fn confirm_password(
        &self,
        password: &SecretText,
        secret_key: &SecretKey,
    ) -> Result<VaultKey> {
        let locked = self.store.load()?.ok_or(Error::NotFound)?;
        locked.unlock(password, secret_key).map(|(_, key)| key)
    }

    fn remember_version(&mut self) -> Result<()> {
        let counter = self.vault.counter();
        self.change_record(|record| record.counter = counter)
    }
}

/// A copy of the vault being changed, with the keys to change it.
pub struct Draft<'a> {
    /// The copy. It replaces the open vault only after it was written.
    pub vault: Vault,
    /// The keys of the `env` half.
    pub env: &'a EnvKeys,
    personal: Option<&'a PersonalKeys>,
}

impl<'a> Draft<'a> {
    /// The keys of the `personal` half, or an error that asks for an unlock.
    pub fn personal(&self) -> std::result::Result<&'a PersonalKeys, ProtoError> {
        self.personal
            .ok_or_else(|| ProtoError::new(ErrorCode::PersonalLocked, "personal items are locked"))
    }
}

/// Why an unlock failed.
#[derive(Debug, thiserror::Error)]
pub enum UnlockError {
    /// The credentials are right, but this is not the state the device saw last. The user can
    /// accept it.
    #[error("{0}")]
    NotTheLatest(Error),
    /// Anything else.
    #[error("{0}")]
    Failed(#[from] Error),
}

impl From<UnlockError> for ProtoError {
    fn from(error: UnlockError) -> Self {
        match error {
            UnlockError::NotTheLatest(error) => Self::new(ErrorCode::Rollback, error.to_string()),
            UnlockError::Failed(Error::NotFound) => {
                Self::new(ErrorCode::NoVault, "there is no vault on this device yet")
            }
            UnlockError::Failed(error) => error.into(),
        }
    }
}

/// Reads the device record and checks it against the vault. A failure comes with the record to
/// go on with if the user accepts it.
fn check_record(
    store: &Store,
    vault: &Vault,
    env: &EnvKeys,
) -> std::result::Result<DeviceRecord, (Error, Box<DeviceRecord>)> {
    let fresh = || DeviceRecord::new(vault.id());
    let record = match store.load_device() {
        Ok(Some(record)) => record,
        // The first unlock on this device, or someone deleted the record. The two look alike,
        // which docs/SECURITY.md lists as a limit.
        Ok(None) => return Ok(fresh()),
        Err(error) => return Err((error, Box::new(fresh()))),
    };

    if record.vault_id != vault.id() {
        let error = Error::Tampered("this is another vault than the last one opened here");
        return Err((error, Box::new(fresh())));
    }
    if let Err(error) = record.verify(env) {
        return Err((error, Box::new(fresh())));
    }
    match store::check_rollback(vault.counter(), record.counter) {
        Ok(()) => Ok(record),
        Err(error) => Err((error, Box::new(record))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quick::MAX_WRONG_PINS;
    use std::fs;

    const PASSWORD: &str = "invented master password";

    struct Device {
        _folder: tempfile::TempDir,
        store: Store,
        secret_key: SecretKey,
    }

    /// A device with a vault that was written three times, and the first version of its file.
    fn device() -> (Device, Vec<u8>) {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(folder.path().join("data")).unwrap();
        let secret_key = SecretKey::random().unwrap();
        let (mut open, _) =
            OpenVault::create(&store, &PASSWORD.into(), &secret_key, KdfParams::MINIMUM).unwrap();
        let first = fs::read(store.vault_path()).unwrap();
        for _ in 0..2 {
            open.change(|_| Ok::<_, Error>(())).unwrap();
        }

        (Device { _folder: folder, store, secret_key }, first)
    }

    impl Device {
        fn unlock(
            &self,
            accept: bool,
        ) -> std::result::Result<(OpenVault, QuickUnlock), UnlockError> {
            OpenVault::unlock(&self.store, &PASSWORD.into(), &self.secret_key, accept)
        }
    }

    #[test]
    fn an_older_vault_file_is_refused_until_the_user_accepts_it() {
        let (device, first) = device();
        device.unlock(false).unwrap();
        fs::write(device.store.vault_path(), first).unwrap();

        assert!(matches!(
            device.unlock(false),
            Err(UnlockError::NotTheLatest(Error::Rollback { found: 1, seen: 3 }))
        ));

        let (open, _) = device.unlock(true).unwrap();
        assert_eq!(open.vault().counter(), 4);
        device.unlock(false).unwrap();
    }

    #[test]
    fn a_changed_device_record_does_not_hide_a_rollback() {
        let (device, first) = device();
        let path = device.store.folder().join("device.json");
        let record = fs::read_to_string(&path).unwrap();
        fs::write(&path, record.replace("\"counter\":3", "\"counter\":1")).unwrap();
        fs::write(device.store.vault_path(), first).unwrap();

        assert!(matches!(device.unlock(false), Err(UnlockError::NotTheLatest(Error::Tampered(_)))));
        fs::write(&path, "not json").unwrap();
        assert!(matches!(device.unlock(false), Err(UnlockError::NotTheLatest(_))));
    }

    #[test]
    fn a_failed_write_changes_nothing() {
        let (device, _) = device();
        let (mut open, _) = device.unlock(false).unwrap();
        let result = open.change(|draft| {
            draft.vault.put_env(
                draft.env,
                ssp_core::Id::random()?,
                &EnvRecord::Settings(Settings::default()),
            )?;
            Err::<(), _>(Error::invalid("changed my mind"))
        });

        assert!(result.is_err());
        assert!(open.vault().env_records(open.env()).unwrap().is_empty());
        assert_eq!(open.vault().counter(), 3);
    }

    #[test]
    fn a_pin_works_after_the_next_full_unlock_and_dies_after_three_wrong_tries() {
        let (device, _) = device();
        let (mut open, mut quick) = device.unlock(false).unwrap();
        let key = open.confirm_password(&PASSWORD.into(), &device.secret_key).unwrap();
        let record = quick.set_pin(&key, open.env(), &"4821".into()).unwrap();
        open.change_record(|device| device.pin = Some(record)).unwrap();
        drop((open, quick));

        let (_, mut quick) = device.unlock(false).unwrap();
        assert!(quick.open_with_pin(&"0000".into()).is_err());
        let key = quick.open_with_pin(&"4821".into()).unwrap();
        OpenVault::reopen(&device.store, &key).unwrap();

        for _ in 0..MAX_WRONG_PINS {
            assert!(quick.has_pin());
            assert!(quick.open_with_pin(&"0000".into()).is_err());
        }
        assert!(!quick.has_pin());
        assert!(quick.open_with_pin(&"4821".into()).is_err());
    }
}
