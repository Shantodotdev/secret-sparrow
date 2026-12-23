//! Quick unlock with a PIN or a security key.
//!
//! A full unlock leaves a copy of the vault key here, sealed twice: with the key that the PIN or
//! security key gives, and with a random key in guarded memory. It exists only in this process,
//! so a restart always needs the master password, and memory that was swapped out or dumped
//! cannot be attacked by trying every PIN.

use crate::clock;
use ssp_core::{
    Error, Id, Result, SecretText,
    crypto::{Key, Sealed},
    store::{self, DeviceRecord, PinRecord, SecurityKeyRecord},
    vault::{EnvKeys, VaultKey},
};

/// How many wrong PINs in a row drop the PIN until the next full unlock.
pub const MAX_WRONG_PINS: u32 = 3;

/// The quick unlock methods that work right now.
pub struct QuickUnlock {
    vault: Id,
    guard: Key,
    pin: Option<(PinRecord, Sealed)>,
    security_key: Option<(SecurityKeyRecord, Sealed)>,
    wrong_pins: u32,
    started_at: i64,
}

impl QuickUnlock {
    /// Prepares the methods enrolled on this device, right after a full unlock.
    pub fn start(key: &VaultKey, vault: Id, env: &EnvKeys, record: &DeviceRecord) -> Result<Self> {
        let mut quick = Self {
            vault,
            guard: Key::random()?,
            pin: None,
            security_key: None,
            wrong_pins: 0,
            started_at: clock::boot_ms(),
        };
        if let Some(pin) = &record.pin {
            let method = store::open_quick_key(env, &vault, &pin.key)?;
            quick.pin = Some((pin.clone(), quick.seal(key, &method)?));
        }
        if let Some(enrolled) = &record.security_key {
            let method = store::open_quick_key(env, &vault, &enrolled.key)?;
            quick.security_key = Some((enrolled.clone(), quick.seal(key, &method)?));
        }

        Ok(quick)
    }

    /// Whether the window after the full unlock is still open.
    pub fn in_window(&self, hours: u32) -> bool {
        clock::boot_ms() < self.ends_at(hours)
    }

    /// When the window ends, on the boot clock.
    pub fn ends_at(&self, hours: u32) -> i64 {
        self.started_at.saturating_add(i64::from(hours) * 3_600_000)
    }

    /// Whether a PIN can be used, apart from the window.
    pub const fn has_pin(&self) -> bool {
        self.pin.is_some()
    }

    /// The enrolled security key, when it can be used, apart from the window.
    pub fn security_key(&self) -> Option<&SecurityKeyRecord> {
        self.security_key.as_ref().map(|(record, _)| record)
    }

    /// Takes one try with a PIN. The third wrong one in a row drops the PIN.
    ///
    /// The try is counted before the PIN is checked, so stopping the check does not win a try.
    pub fn open_with_pin(&mut self, pin: &SecretText) -> Result<VaultKey> {
        let (record, sealed) = self.pin.as_ref().ok_or(Error::WrongCredentials)?;
        self.wrong_pins += 1;
        let result = store::pin_key(pin, &record.salt).and_then(|key| self.open(&key, sealed));

        if result.is_ok() {
            self.wrong_pins = 0;
        } else if self.wrong_pins >= MAX_WRONG_PINS {
            self.pin = None;
        }

        result
    }

    /// Opens the vault key with the key a security key gave.
    pub fn open_with_security_key(&self, key: &Key) -> Result<VaultKey> {
        let (_, sealed) = self.security_key.as_ref().ok_or(Error::WrongCredentials)?;
        self.open(key, sealed)
    }

    /// Makes a new PIN usable now, and gives the record to save.
    pub fn set_pin(
        &mut self,
        key: &VaultKey,
        env: &EnvKeys,
        pin: &SecretText,
    ) -> Result<PinRecord> {
        let salt = ssp_core::crypto::random_bytes()?;
        let method = store::pin_key(pin, &salt)?;
        let record = PinRecord { salt, key: store::seal_quick_key(env, &self.vault, &method)? };

        self.pin = Some((record.clone(), self.seal(key, &method)?));
        self.wrong_pins = 0;

        Ok(record)
    }

    /// Makes a new security key usable now, and gives the record to save.
    pub fn set_security_key(
        &mut self,
        key: &VaultKey,
        env: &EnvKeys,
        credential_id: Vec<u8>,
        salt: [u8; 32],
        method: &Key,
    ) -> Result<SecurityKeyRecord> {
        let sealed = store::seal_quick_key(env, &self.vault, method)?;
        let record = SecurityKeyRecord { credential_id, salt, key: sealed };
        self.security_key = Some((record.clone(), self.seal(key, method)?));

        Ok(record)
    }

    /// Forgets the PIN.
    pub fn remove_pin(&mut self) {
        self.pin = None;
    }

    /// Forgets the security key.
    pub fn remove_security_key(&mut self) {
        self.security_key = None;
    }

    fn seal(&self, key: &VaultKey, method: &Key) -> Result<Sealed> {
        let inner = key.seal_for_quick_unlock(&self.vault, method)?;
        let bytes = [inner.nonce.as_slice(), &inner.data].concat();

        self.guard.seal(b"quick unlock", &bytes)
    }

    fn open(&self, method: &Key, sealed: &Sealed) -> Result<VaultKey> {
        let bytes = self.guard.open(b"quick unlock", sealed)?;
        let (nonce, data) =
            bytes.split_first_chunk().ok_or(Error::Crypto("the quick unlock copy is broken"))?;

        VaultKey::open_quick_unlock(
            &self.vault,
            method,
            &Sealed { nonce: *nonce, data: data.to_vec() },
        )
    }
}
