//! Creating and unlocking the vault, proofs of presence, and the unlock methods.

use crate::{
    activity::{NewActivity, RunDetail},
    agent::{Agent, State, error},
    clock,
    open::OpenVault,
    session::Connection,
};
use ssp_core::{
    Error, Id, SecretText,
    crypto::{KdfParams, Key, random_bytes},
    files, kit,
    recovery::SecretKey,
    vault::{LockedVault, VaultKey},
};
use ssp_proto::{ErrorCode, ProtoError, types::*};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::Path,
    sync::{MutexGuard, PoisonError},
};

const MIN_PASSWORD_CHARS: usize = 10;
/// Failures in a row before there is a wait.
const FREE_FAILURES: u32 = 5;
const FIRST_WAIT_MS: i64 = 30_000;
const LONGEST_WAIT_MS: i64 = 5 * 60_000;
/// How long after creating the vault the first recovery kit needs no password.
const KIT_WITHOUT_PASSWORD_MS: i64 = 10 * 60_000;

/// What a right master password gives.
pub(crate) struct Verified {
    pub key: VaultKey,
    pub secret_key: SecretKey,
}

fn no_vault() -> ProtoError {
    error(ErrorCode::NoVault, "there is no vault on this device yet")
}

fn needs_password() -> ProtoError {
    error(ErrorCode::NeedsPassword, "enter the master password")
}

pub(crate) fn check_new_password(password: &SecretText) -> Result<(), ProtoError> {
    if password.chars() < MIN_PASSWORD_CHARS {
        return Err(error(
            ErrorCode::Invalid,
            format!("the master password needs at least {MIN_PASSWORD_CHARS} characters"),
        ));
    }

    Ok(())
}

fn check_new_pin(pin: &SecretText) -> Result<(), ProtoError> {
    let text = pin.expose();
    if !(4..=12).contains(&text.len()) || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(error(ErrorCode::Invalid, "a PIN is 4 to 12 digits"));
    }

    Ok(())
}

impl Agent {
    pub(crate) fn gate(&self) -> MutexGuard<'_, ()> {
        self.gate.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn kdf(&self) -> KdfParams {
        self.kdf.unwrap_or_else(KdfParams::tuned)
    }

    /// The secret key of a vault from the key store.
    pub(crate) fn secret_key(&self, vault: &Id) -> Result<SecretKey, ProtoError> {
        let keys = self.keys.lock().unwrap_or_else(PoisonError::into_inner);

        keys.load(vault)
            .map_err(|failure| error(ErrorCode::Device, failure.to_string()))?
            .ok_or_else(|| {
                error(
                    ErrorCode::WrongCredentials,
                    "the secret key of this vault is not on this device; restore from a backup \
                     with the key from your recovery kit",
                )
            })
    }

    /// Stores a secret key and reads it back, so nothing relies on a key that was lost.
    ///
    /// A vault keeps its secret key for life. So a different one for the same id comes from a
    /// forged backup, and storing it would lock the user out of the real vault.
    pub(crate) fn keep_secret_key(&self, vault: &Id, key: &SecretKey) -> Result<(), ProtoError> {
        let keys = self.keys.lock().unwrap_or_else(PoisonError::into_inner);
        let device = |message: String| error(ErrorCode::Device, message);
        if let Ok(Some(kept)) = keys.load(vault)
            && kept.expose() != key.expose()
        {
            return Err(error(
                ErrorCode::Conflict,
                "this device already has another secret key for this vault",
            ));
        }
        keys.save(vault, key).map_err(|failure| device(failure.to_string()))?;

        match keys.load(vault).map_err(|failure| device(failure.to_string()))? {
            Some(kept) if kept.expose() == key.expose() => Ok(()),
            _ => Err(device("the secret key could not be saved".to_owned())),
        }
    }

    /// Refuses a try while the wait after too many failures runs.
    pub(crate) fn check_backoff(&self) -> Result<(), ProtoError> {
        let state = self.state();
        if self.clock.now() >= state.retry_after {
            return Ok(());
        }

        Err(ProtoError {
            retry_at: Some(self.clock.to_wall(state.retry_after)),
            ..error(ErrorCode::TooManyAttempts, "too many wrong passwords, wait a moment")
        })
    }

    /// Counts a wrong password. A right one does not end the count here, because it may belong to
    /// a file that a hostile program brought along.
    pub(crate) fn count_failure<T>(&self, result: ssp_core::Result<T>) -> Result<T, ProtoError> {
        let mut state = self.state();
        match result {
            Ok(value) => Ok(value),
            Err(Error::WrongCredentials) => {
                state.failures = state.failures.saturating_add(1);
                if state.failures >= FREE_FAILURES {
                    let doublings = (state.failures - FREE_FAILURES).min(8);
                    let wait = (FIRST_WAIT_MS << doublings).min(LONGEST_WAIT_MS);
                    state.retry_after = self.clock.now().saturating_add(wait);
                }
                self.record_failed_unlock(&mut state, "wrong master password");
                Err(Error::WrongCredentials.into())
            }
            Err(other) => Err(other.into()),
        }
    }

    fn record_failed_unlock(&self, state: &mut State, what: &str) {
        let entry = NewActivity {
            detail: Some(what.to_owned()),
            ..NewActivity::new(ActivityEvent::UnlockFailed)
        };
        self.record(state, entry, RunDetail::default());
        self.bump();
    }

    /// Checks the master password. The state stays free while the key is derived.
    pub(crate) fn verify_password(&self, password: &SecretText) -> Result<Verified, ProtoError> {
        let _gate = self.gate();
        self.check_backoff()?;
        let locked = self.store.load()?.ok_or_else(no_vault)?;
        let secret_key = self.secret_key(&locked.id())?;

        let result = locked.unlock(password, &secret_key).map(|(_, key)| key);
        let key = self.count_failure(result)?;
        let mut state = self.state();
        state.failures = 0;
        state.retry_after = 0;

        Ok(Verified { key, secret_key })
    }

    fn open_session(
        &self,
        connection: &Connection,
        state: &State,
        created_vault_at: Option<i64>,
    ) -> Result<Session, ProtoError> {
        let token = connection.open_session(state.generation, created_vault_at)?;

        Ok(Session { token })
    }

    /// The state, if no full lock happened since `generation` was read. A screen that locked
    /// while a key was derived or a touch was awaited stays locked.
    fn state_since(&self, generation: u64) -> Result<MutexGuard<'_, State>, ProtoError> {
        let state = self.state();
        if state.generation != generation {
            return Err(error(ErrorCode::Locked, "the vault was locked in the meantime"));
        }

        Ok(state)
    }

    pub(crate) fn create_vault(
        &self,
        connection: &Connection,
        args: CreateVault,
    ) -> Result<Session, ProtoError> {
        check_new_password(&args.password)?;
        let _gate = self.gate();
        let kdf = self.kdf();
        let secret_key = SecretKey::random()?;

        let mut state = self.state();
        if self.file_state() != VaultState::Missing {
            return Err(error(ErrorCode::VaultExists, "a vault already exists"));
        }
        let (open, quick) =
            OpenVault::create_keeping(&self.store, &args.password, &secret_key, kdf, |id| {
                self.keep_secret_key(id, &secret_key)
            })?;
        self.drop_held(&mut state);
        self.apply_open(&mut state, open, Some(quick))?;

        self.open_session(connection, &state, Some(self.clock.now()))
    }

    pub(crate) fn unlock(
        &self,
        connection: &Connection,
        args: Unlock,
    ) -> Result<Session, ProtoError> {
        let generation = self.state().generation;
        let verified = self.verify_password(&args.password)?;

        let mut state = self.state_since(generation)?;
        let (open, quick) =
            OpenVault::finish_unlock(&self.store, &verified.key, args.accept_rollback)?;
        self.apply_open(&mut state, open, Some(quick))?;

        self.open_session(connection, &state, None)
    }

    pub(crate) fn unlock_pin(
        &self,
        connection: &Connection,
        args: UnlockPin,
    ) -> Result<Session, ProtoError> {
        let mut state = self.state();
        let key = self.try_pin(&mut state, &args.pin)?;
        let open = OpenVault::reopen(&self.store, &key)?;
        self.apply_open(&mut state, open, None)?;

        self.open_session(connection, &state, None)
    }

    /// One try with the PIN, inside the window. Wrong ones count toward the three tries.
    fn try_pin(&self, state: &mut State, pin: &SecretText) -> Result<VaultKey, ProtoError> {
        let hours = state.settings.quick_unlock_hours;
        let now = self.clock.now();
        let quick = state
            .quick
            .as_mut()
            .filter(|quick| now < quick.ends_at(hours) && quick.has_pin())
            .ok_or_else(needs_password)?;

        match quick.open_with_pin(pin) {
            Ok(key) => Ok(key),
            Err(failure) => {
                let gone = !quick.has_pin();
                self.record_failed_unlock(state, "wrong PIN");
                if gone {
                    return Err(error(
                        ErrorCode::NeedsPassword,
                        "three wrong PINs, enter the master password",
                    ));
                }
                Err(failure.into())
            }
        }
    }

    pub(crate) fn unlock_security_key(
        &self,
        connection: &Connection,
        args: UnlockSecurityKey,
    ) -> Result<Session, ProtoError> {
        let generation = self.state().generation;
        let secret = self.touch_security_key(args.key_pin.as_ref())?;

        let mut state = self.state_since(generation)?;
        let key = self.try_security_key(&mut state, &secret)?;
        let open = OpenVault::reopen(&self.store, &key)?;
        self.apply_open(&mut state, open, None)?;

        self.open_session(connection, &state, None)
    }

    /// Asks the enrolled security key for its secret. The state stays free during the touch.
    fn touch_security_key(&self, key_pin: Option<&SecretText>) -> Result<Key, ProtoError> {
        let (credential, salt) = {
            let state = self.state();
            let hours = state.settings.quick_unlock_hours;
            let record = state
                .quick
                .as_ref()
                .filter(|quick| self.clock.now() < quick.ends_at(hours))
                .and_then(|quick| quick.security_key())
                .ok_or_else(needs_password)?;
            (record.credential_id.clone(), record.salt)
        };

        self.security_key
            .secret(&credential, &salt, key_pin)
            .map_err(|failure| error(ErrorCode::Device, failure.to_string()))
    }

    fn try_security_key(&self, state: &mut State, secret: &Key) -> Result<VaultKey, ProtoError> {
        let quick = state.quick.as_ref().ok_or_else(needs_password)?;
        let result = quick.open_with_security_key(secret);
        if result.is_err() {
            self.record_failed_unlock(state, "wrong security key");
        }

        Ok(result?)
    }

    /// Checks that the user is present, for an action that needs more than an open session.
    pub(crate) fn check_proof(
        &self,
        connection: &Connection,
        token: Option<&SecretText>,
        proof: &Proof,
    ) -> Result<(), ProtoError> {
        let generation = self.session_state(connection, token)?.generation;
        match proof {
            Proof::Password(password) => drop(self.verify_password(password)?),
            Proof::Pin(pin) => {
                let mut state = self.state_since(generation)?;
                drop(self.try_pin(&mut state, pin)?);
            }
            Proof::SecurityKey(key_pin) => {
                let secret = self.touch_security_key(key_pin.as_ref())?;
                let mut state = self.state_since(generation)?;
                drop(self.try_security_key(&mut state, &secret)?);
            }
        }

        self.session_state(connection, token).map(drop)
    }

    fn settings_changed(&self, state: &mut State, what: &str) {
        let entry = NewActivity {
            detail: Some(what.to_owned()),
            ..NewActivity::new(ActivityEvent::SettingsChanged)
        };
        self.record(state, entry, RunDetail::default());
        self.bump();
    }

    pub(crate) fn change_password(
        &self,
        connection: &Connection,
        token: Option<&SecretText>,
        args: ChangePassword,
    ) -> Result<(), ProtoError> {
        check_new_password(&args.new)?;
        let verified = self.verify_password(&args.current)?;
        let kdf = self.kdf();

        let mut state = self.session_state(connection, token)?;
        state.open_mut()?.change(|draft| {
            draft
                .vault
                .set_password(&verified.key, &args.new, &verified.secret_key, kdf)
                .map_err(ProtoError::from)
        })?;
        self.settings_changed(&mut state, "master password");

        Ok(())
    }

    pub(crate) fn set_pin(
        &self,
        connection: &Connection,
        token: Option<&SecretText>,
        args: SetPin,
    ) -> Result<(), ProtoError> {
        check_new_pin(&args.pin)?;
        let verified = self.verify_password(&args.password)?;

        let mut state = self.session_state(connection, token)?;
        let State { open, quick, .. } = &mut *state;
        let open = open.as_mut().ok_or_else(needs_password)?;
        let quick = quick.as_mut().ok_or_else(needs_password)?;
        let record = quick.set_pin(&verified.key, open.env(), &args.pin)?;
        if let Err(failure) = open.change_record(|device| device.pin = Some(record)) {
            quick.remove_pin();
            return Err(failure.into());
        }
        self.settings_changed(&mut state, "PIN set");

        Ok(())
    }

    pub(crate) fn remove_pin(&self, state: &mut State) -> Result<(), ProtoError> {
        state.open_mut()?.change_record(|device| device.pin = None)?;
        if let Some(quick) = &mut state.quick {
            quick.remove_pin();
        }
        self.settings_changed(state, "PIN removed");

        Ok(())
    }

    pub(crate) fn add_security_key(
        &self,
        connection: &Connection,
        token: Option<&SecretText>,
        args: AddSecurityKey,
    ) -> Result<(), ProtoError> {
        let verified = self.verify_password(&args.password)?;
        let device = |failure: crate::security_key::SecurityKeyError| {
            error(ErrorCode::Device, failure.to_string())
        };
        let key_pin = args.key_pin.as_ref();
        let credential = self.security_key.enroll(key_pin).map_err(device)?;
        let salt = random_bytes::<32>()?;
        let secret = self.security_key.secret(&credential, &salt, key_pin).map_err(device)?;

        let mut state = self.session_state(connection, token)?;
        let State { open, quick, .. } = &mut *state;
        let open = open.as_mut().ok_or_else(needs_password)?;
        let quick = quick.as_mut().ok_or_else(needs_password)?;
        let record =
            quick.set_security_key(&verified.key, open.env(), credential, salt, &secret)?;
        if let Err(failure) = open.change_record(|device| device.security_key = Some(record)) {
            quick.remove_security_key();
            return Err(failure.into());
        }
        self.settings_changed(&mut state, "security key added");

        Ok(())
    }

    pub(crate) fn remove_security_key(&self, state: &mut State) -> Result<(), ProtoError> {
        state.open_mut()?.change_record(|device| device.security_key = None)?;
        if let Some(quick) = &mut state.quick {
            quick.remove_security_key();
        }
        self.settings_changed(state, "security key removed");

        Ok(())
    }

    pub(crate) fn save_recovery_kit(
        &self,
        connection: &Connection,
        token: Option<&SecretText>,
        args: SaveRecoveryKit,
    ) -> Result<(), ProtoError> {
        let path = Path::new(&args.path);
        if !path.is_absolute() {
            return Err(error(ErrorCode::Invalid, "the path must be absolute"));
        }
        let just_created = connection
            .created_vault_at()
            .is_some_and(|at| self.clock.now().saturating_sub(at) < KIT_WITHOUT_PASSWORD_MS);
        let secret_key = match &args.password {
            Some(password) => self.verify_password(password)?.secret_key,
            None if just_created => {
                let id = self.session_state(connection, token)?.open()?.vault().id();
                self.secret_key(&id)?
            }
            None => return Err(error(ErrorCode::NeedsProof, "enter the master password")),
        };

        let pdf = kit::recovery_kit_pdf(&secret_key, clock::wall_ms())?;
        let mut state = self.session_state(connection, token)?;
        write_new_file(path, &pdf)?;
        self.settings_changed(&mut state, "recovery kit saved");

        Ok(())
    }

    pub(crate) fn restore_backup(
        &self,
        connection: &Connection,
        token: Option<&SecretText>,
        args: RestoreBackup,
    ) -> Result<Session, ProtoError> {
        let generation = self.state().generation;
        self.check_may_restore(connection, token)?;
        let path = Path::new(&args.path);
        if !path.is_absolute() {
            return Err(error(ErrorCode::Invalid, "the path must be absolute"));
        }
        let backup =
            LockedVault::parse(&files::read_limited(path, ssp_core::format::MAX_FILE_LEN)?)?;
        let secret_key = SecretKey::from_text(args.secret_key.expose())?;

        let _gate = self.gate();
        self.check_backoff()?;
        // Nothing is replaced, and no key is stored, unless the backup really opens.
        self.count_failure(backup.unlock(&args.password, &secret_key).map(drop))?;

        // Checked again, because the vault may have been opened while the key was derived.
        self.check_may_restore(connection, token)?;
        self.keep_secret_key(&backup.id(), &secret_key)?;
        let mut state = self.state_since(generation)?;
        self.keep_replaced_file()?;
        self.wipe(&mut state, "restoring a backup");
        let (open, quick) = OpenVault::restore(&self.store, &backup, &args.password, &secret_key)?;
        self.drop_held(&mut state);
        self.apply_open(&mut state, open, Some(quick))?;
        self.record(&mut state, NewActivity::new(ActivityEvent::Restored), RunDetail::default());

        self.open_session(connection, &state, None)
    }

    /// While the vault is open, only its session may replace it.
    ///
    /// While it is locked anyone may who has a backup with its password and secret key. Otherwise
    /// a vault that was tampered with, or whose secret key was lost, would block its own repair.
    /// It gives a hostile program nothing: it could overwrite the file anyway, the file that is
    /// replaced is kept, and so is its secret key. Requests that were waiting for the user's own
    /// vault end, so the restored one cannot answer them.
    fn check_may_restore(
        &self,
        connection: &Connection,
        token: Option<&SecretText>,
    ) -> Result<(), ProtoError> {
        if self.state().open.is_some() {
            drop(self.session_state(connection, token)?);
        }

        Ok(())
    }

    /// Keeps the vault file that a backup replaces, where later saves cannot push it out.
    fn keep_replaced_file(&self) -> Result<(), ProtoError> {
        let kept = self.store.folder().join(format!("vault.ssv.replaced-{}", clock::wall_ms()));

        match fs::hard_link(self.store.vault_path(), kept) {
            Err(failure) if failure.kind() != std::io::ErrorKind::NotFound => {
                Err(Error::io("keep the replaced vault", failure).into())
            }
            _ => Ok(()),
        }
    }
}

/// Writes a private file that must not exist yet.
fn write_new_file(path: &Path, data: &[u8]) -> Result<(), ProtoError> {
    let failed = |failure: std::io::Error| {
        ProtoError::from(Error::io(format!("write {}", path.display()), failure))
    };
    let mut file = OpenOptions::new()
        .write(true)
        // Fails on any existing name, symlinks included.
        .create_new(true)
        .mode(0o600)
        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_CLOEXEC)
        .open(path)
        .map_err(failed)?;

    file.write_all(data).and_then(|()| file.sync_all()).map_err(|failure| {
        drop(fs::remove_file(path));
        failed(failure)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weak_new_credentials_are_refused() {
        assert!(check_new_password(&"ninechars".into()).is_err());
        assert!(check_new_password(&"ten  chars".into()).is_ok());
        for pin in ["123", "1234567890123", "12a4", "１２３４"] {
            assert!(check_new_pin(&pin.into()).is_err(), "{pin}");
        }
        assert!(check_new_pin(&"4821".into()).is_ok());
    }
}
