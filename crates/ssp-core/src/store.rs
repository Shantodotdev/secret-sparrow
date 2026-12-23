//! The vault file on disk, with its last copies and backups.

use crate::{
    Error, Id, Result,
    crypto::{Key, Sealed},
    files,
    format::MAX_FILE_LEN,
    vault::{EnvKeys, LockedVault},
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

/// How many earlier versions of the vault are kept beside it.
pub const COPIES: usize = 5;

const VAULT_FILE: &str = "vault.ssv";
const DEVICE_FILE: &str = "device.json";
const MAX_DEVICE_FILE_LEN: u64 = 64 * 1024;

/// The folder that holds one vault.
#[derive(Clone, Debug)]
pub struct Store {
    folder: PathBuf,
}

impl Store {
    /// Opens the folder, and creates it when it does not exist.
    pub fn open(folder: impl Into<PathBuf>) -> Result<Self> {
        let folder = folder.into();
        files::private_dir(&folder)?;

        Ok(Self { folder })
    }

    /// The folder itself.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Path of the vault file.
    pub fn vault_path(&self) -> PathBuf {
        self.folder.join(VAULT_FILE)
    }

    /// Reads the vault, or nothing when none was created yet.
    pub fn load(&self) -> Result<Option<LockedVault>> {
        read_optional(&self.vault_path(), MAX_FILE_LEN)?
            .map(|data| LockedVault::parse(&data))
            .transpose()
    }

    /// Replaces the vault in one step, and keeps the version before it as the newest copy.
    ///
    /// The copies move only after the new file is safely on disk, so a full disk cannot push the
    /// earlier versions out.
    pub fn save(&self, file: &[u8]) -> Result<()> {
        let prepared = files::prepare(&self.vault_path(), file)?;
        self.keep_copy()?;
        prepared.replace()
    }

    /// Path of a kept copy. Number 1 is the newest.
    pub fn copy_path(&self, number: usize) -> PathBuf {
        self.folder.join(format!("{VAULT_FILE}.{number}"))
    }

    /// The copies that exist, newest first, with the time each was written.
    ///
    /// The time comes from the header, which is not authenticated until the copy is opened. A
    /// copy that cannot be read is left out.
    pub fn copies(&self) -> Vec<(usize, i64)> {
        (1..=COPIES)
            .filter_map(|number| {
                let data = files::read_limited(&self.copy_path(number), MAX_FILE_LEN).ok()?;
                LockedVault::parse(&data).ok().map(|copy| (number, copy.written_at()))
            })
            .collect()
    }

    /// Reads what this device remembers about its vault.
    pub fn load_device(&self) -> Result<Option<DeviceRecord>> {
        // A record that cannot be read counts as changed, and the unlock asks about it.
        read_optional(&self.folder.join(DEVICE_FILE), MAX_DEVICE_FILE_LEN)?
            .map(|data| {
                serde_json::from_slice(&data)
                    .map_err(|_| Error::Tampered("the device record cannot be read"))
            })
            .transpose()
    }

    /// Replaces the device record.
    pub fn save_device(&self, record: &DeviceRecord) -> Result<()> {
        let data = serde_json::to_vec(record)
            .map_err(|_| Error::invalid("the device record is invalid"))?;
        files::write_atomic(&self.folder.join(DEVICE_FILE), &data)
    }

    /// Shifts the copies by one and links the current file in as the newest.
    fn keep_copy(&self) -> Result<()> {
        let missing_is_fine = |result: std::io::Result<()>| match result {
            Err(error) if error.kind() != ErrorKind::NotFound => {
                Err(Error::io("keep a copy of the vault", error))
            }
            _ => Ok(()),
        };

        missing_is_fine(fs::remove_file(self.copy_path(COPIES)))?;
        for number in (1..COPIES).rev() {
            missing_is_fine(fs::rename(self.copy_path(number), self.copy_path(number + 1)))?;
        }

        // The vault is only ever replaced by a rename, so a hard link keeps the old content.
        missing_is_fine(fs::hard_link(self.vault_path(), self.copy_path(1)))
    }
}

fn read_optional(path: &Path, limit: u64) -> Result<Option<zeroize::Zeroizing<Vec<u8>>>> {
    match files::read_limited(path, limit) {
        Ok(data) => Ok(Some(data)),
        Err(Error::Io { source, .. }) if source.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// What a device remembers about its vault: the highest version it has seen, and how to unlock
/// quickly. Authenticated with a key from the vault, so it can only be checked after an unlock.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeviceRecord {
    /// The vault it belongs to.
    pub vault_id: Id,
    /// The highest version counter seen here.
    pub counter: u64,
    /// The PIN's key, sealed with the device key.
    pub pin: Option<PinRecord>,
    /// The security key's key, sealed with the device key.
    pub security_key: Option<SecurityKeyRecord>,
    /// When "Back up now" last succeeded, in milliseconds since 1970.
    pub last_backup_at: Option<i64>,
    /// When the restore drill was last done, or when the vault was created here.
    pub last_drill_at: Option<i64>,
    /// Authenticates everything above.
    #[serde(with = "crate::crypto::base64_bytes")]
    code: [u8; 32],
}

/// How to check a PIN.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PinRecord {
    /// Salt of the PIN's key derivation.
    #[serde(with = "crate::crypto::base64_bytes")]
    pub salt: [u8; 16],
    /// The derived key, which only an unlocked vault can open.
    pub key: Sealed,
}

/// How to ask a FIDO2 security key for its secret.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SecurityKeyRecord {
    /// The credential made at enrollment.
    #[serde(with = "crate::crypto::base64_bytes")]
    pub credential_id: Vec<u8>,
    /// The salt the key turns into its secret.
    #[serde(with = "crate::crypto::base64_bytes")]
    pub salt: [u8; 32],
    /// The derived key, which only an unlocked vault can open.
    pub key: Sealed,
}

impl DeviceRecord {
    /// A record for a vault this device has not seen before.
    pub const fn new(vault_id: Id) -> Self {
        Self {
            vault_id,
            counter: 0,
            pin: None,
            security_key: None,
            last_backup_at: None,
            last_drill_at: None,
            code: [0; 32],
        }
    }

    /// Computes the authentication code. Call it after every change, before saving.
    pub fn sign(&mut self, keys: &EnvKeys) -> Result<()> {
        self.code = keys.device().authenticate(&[&self.signed_bytes()?])?;
        Ok(())
    }

    /// Checks the authentication code.
    pub fn verify(&self, keys: &EnvKeys) -> Result<()> {
        if keys.device().verify(&[&self.signed_bytes()?], &self.code)? {
            Ok(())
        } else {
            Err(Error::Tampered("the device record does not match the vault"))
        }
    }

    fn signed_bytes(&self) -> Result<Vec<u8>> {
        serde_json::to_vec(&Self { code: [0; 32], ..self.clone() })
            .map_err(|_| Error::invalid("the device record is invalid"))
    }
}

/// Seals a quick unlock key into the device record, so it survives a restart but can only be
/// used after the next full unlock.
pub fn seal_quick_key(keys: &EnvKeys, vault: &Id, quick: &Key) -> Result<Sealed> {
    keys.device().wrap(&crate::format::key_context(vault, "quick record", None), quick)
}

/// Opens a key sealed with [`seal_quick_key`].
pub fn open_quick_key(keys: &EnvKeys, vault: &Id, sealed: &Sealed) -> Result<Key> {
    keys.device().unwrap_key(&crate::format::key_context(vault, "quick record", None), sealed)
}

/// Checks a vault's counter against the highest one this device has seen.
pub fn check_rollback(found: u64, seen: u64) -> Result<()> {
    if found < seen { Err(Error::Rollback { found, seen }) } else { Ok(()) }
}

/// Derives the key a PIN gives. Its strength comes from the vault key being sealed with it only
/// in the agent's guarded memory, and from the limit of three tries.
pub fn pin_key(pin: &crate::SecretText, salt: &[u8; 16]) -> Result<Key> {
    crate::crypto::derive_wrapping_key(
        pin.expose().as_bytes(),
        b"secret-sparrow pin",
        salt,
        crate::crypto::KdfParams::MINIMUM,
    )
}
