//! An opened vault: sealed items plus the keys that open them.
//!
//! The master password and secret key open the [`VaultKey`]. From it come two separate sets of
//! keys: [`EnvKeys`] and [`PersonalKeys`]. Whoever holds only the first can never open a personal
//! item, because the types and the cryptography both say so. The vault key itself is meant to be
//! dropped as soon as both sets exist.

use crate::{
    Error, Id, Result, SecretText,
    crypto::{KdfParams, Key, Sealed, derive_wrapping_key, random_bytes},
    format::{self, Header, Namespace, ParsedFile, SealedItems},
    model::{EnvRecord, PersonalItem},
    recovery::SecretKey,
    secret::to_secret_json,
};
use serde::{Serialize, de::DeserializeOwned};
use std::{num::NonZero, thread};

/// Plain text is padded to a multiple of this, so a file does not show exact value lengths.
const PADDING: usize = 64;

/// The random key at the top of the hierarchy. Opens both namespaces and allows a password change.
pub struct VaultKey(Key);

/// Everything needed to work with env items and to write the file. Opens no personal item.
pub struct EnvKeys {
    items: Key,
    file: Key,
    fingerprints: Key,
    device: Key,
    activity: Key,
}

/// Opens personal items.
pub struct PersonalKeys {
    items: Key,
    fingerprints: Key,
}

impl VaultKey {
    /// Seals this key for a quick unlock. `quick` comes from a PIN or a security key.
    pub fn seal_for_quick_unlock(&self, vault: &Id, quick: &Key) -> Result<Sealed> {
        quick.wrap(&format::key_context(vault, "quick", None), &self.0)
    }

    /// Opens a key sealed with [`VaultKey::seal_for_quick_unlock`].
    ///
    /// Fails with [`Error::WrongCredentials`] when the PIN or security key is not the right one.
    pub fn open_quick_unlock(vault: &Id, quick: &Key, sealed: &Sealed) -> Result<Self> {
        quick
            .unwrap_key(&format::key_context(vault, "quick", None), sealed)
            .map(Self)
            .map_err(|_| Error::WrongCredentials)
    }
}

impl EnvKeys {
    /// The fingerprint of an env value, or none when the value is short enough to guess.
    pub fn fingerprint(&self, value: &SecretText) -> Result<Option<String>> {
        self.fingerprints.fingerprint(value)
    }

    /// Seals and authenticates what this device remembers about the vault.
    pub const fn device(&self) -> &Key {
        &self.device
    }

    /// Seals the activity log.
    pub const fn activity(&self) -> &Key {
        &self.activity
    }
}

impl PersonalKeys {
    /// The fingerprint of a personal value. It is unrelated to the fingerprint the same value
    /// would have as an env value, so nothing the CLI can see tells the two are equal.
    pub fn fingerprint(&self, value: &SecretText) -> Result<Option<String>> {
        self.fingerprints.fingerprint(value)
    }

    /// A keyed digest that names a combination of texts without showing them, for a lookup table
    /// in memory.
    pub fn digest(&self, parts: &[&str]) -> Result<[u8; 32]> {
        let lengths: Vec<[u8; 8]> =
            parts.iter().map(|part| (part.len() as u64).to_le_bytes()).collect();
        let mut pieces: Vec<&[u8]> = vec![b"digest\0"];
        for (length, part) in lengths.iter().zip(parts) {
            pieces.extend([length.as_slice(), part.as_bytes()]);
        }

        self.fingerprints.authenticate(&pieces)
    }
}

/// A well-formed vault file whose content has not been authenticated.
#[derive(Clone, Debug)]
pub struct LockedVault(ParsedFile);

impl LockedVault {
    /// Reads a vault file. See [`format::parse`] for what is refused.
    pub fn parse(file: &[u8]) -> Result<Self> {
        format::parse(file).map(Self)
    }

    /// The id written in the file, not authenticated.
    pub const fn id(&self) -> Id {
        self.0.header.vault_id
    }

    /// When the file says it was written, not authenticated.
    pub const fn written_at(&self) -> i64 {
        self.0.header.written_at
    }

    /// Opens the vault with the master password and the secret key, then checks the whole file.
    ///
    /// Fails with [`Error::WrongCredentials`] when either is wrong, and with
    /// [`Error::Tampered`] when they are right but the file was changed.
    pub fn unlock(
        &self,
        password: &SecretText,
        secret_key: &SecretKey,
    ) -> Result<(Vault, VaultKey)> {
        let header = &self.0.header;
        let wrapping = derive_wrapping_key(
            password.expose().as_bytes(),
            secret_key.expose(),
            &header.salt,
            header.kdf,
        )?;
        let context =
            format::key_context(&header.vault_id, "vault", Some((&header.kdf, &header.salt)));
        let key = wrapping
            .unwrap_key(&context, &header.vault_key)
            .map(VaultKey)
            .map_err(|_| Error::WrongCredentials)?;

        Ok((self.open(&key)?, key))
    }

    /// Checks the whole file with a vault key that is already known, after a quick unlock.
    pub fn open(&self, key: &VaultKey) -> Result<Vault> {
        let file_key = key.0.derive("file")?;
        if !file_key.verify(&[&self.0.covered], &self.0.code)? {
            return Err(Error::Tampered("the authentication code does not match"));
        }

        Ok(Vault { header: self.0.header.clone(), items: self.0.items.clone() })
    }
}

/// An authentic vault. Items stay sealed until they are asked for with the matching keys.
#[derive(Clone)]
pub struct Vault {
    header: Header,
    items: SealedItems,
}

impl Vault {
    /// Creates an empty vault with new random keys.
    pub fn create(
        password: &SecretText,
        secret_key: &SecretKey,
        kdf: KdfParams,
        now: i64,
    ) -> Result<(Self, VaultKey)> {
        let vault_id = Id::random()?;
        let key = VaultKey(Key::random()?);
        let wrap = |purpose: &str| {
            key.0.wrap(&format::key_context(&vault_id, purpose, None), &Key::random()?)
        };

        let mut vault = Self {
            header: Header {
                vault_id,
                counter: 0,
                kdf,
                salt: [0; 16],
                // Replaced by set_password below.
                vault_key: wrap("env")?,
                env_key: wrap("env")?,
                personal_key: wrap("personal")?,
                created_at: now,
                written_at: now,
                items: 0,
            },
            items: SealedItems::new(),
        };
        vault.set_password(&key, password, secret_key, kdf)?;

        Ok((vault, key))
    }

    /// The vault's id.
    pub const fn id(&self) -> Id {
        self.header.vault_id
    }

    /// The version counter, which grows with every write.
    pub const fn counter(&self) -> u64 {
        self.header.counter
    }

    /// When this version was written.
    pub const fn written_at(&self) -> i64 {
        self.header.written_at
    }

    /// The current key derivation cost.
    pub const fn kdf(&self) -> KdfParams {
        self.header.kdf
    }

    /// Number of items in a namespace, known without any key.
    pub fn count(&self, namespace: Namespace) -> usize {
        self.items.keys().filter(|(space, _)| *space == namespace).count()
    }

    /// Opens the keys of the `env` half.
    pub fn env_keys(&self, key: &VaultKey) -> Result<EnvKeys> {
        let context = format::key_context(&self.id(), "env", None);
        Ok(EnvKeys {
            items: key.0.unwrap_key(&context, &self.header.env_key)?,
            file: key.0.derive("file")?,
            fingerprints: key.0.derive("env fingerprint")?,
            device: key.0.derive("device")?,
            activity: key.0.derive("activity")?,
        })
    }

    /// Opens the keys of the `personal` half.
    pub fn personal_keys(&self, key: &VaultKey) -> Result<PersonalKeys> {
        let context = format::key_context(&self.id(), "personal", None);
        Ok(PersonalKeys {
            items: key.0.unwrap_key(&context, &self.header.personal_key)?,
            fingerprints: key.0.derive("personal fingerprint")?,
        })
    }

    /// Seals the vault key under a new master password. Items are not touched.
    pub fn set_password(
        &mut self,
        key: &VaultKey,
        password: &SecretText,
        secret_key: &SecretKey,
        kdf: KdfParams,
    ) -> Result<()> {
        let salt = random_bytes()?;
        let wrapping =
            derive_wrapping_key(password.expose().as_bytes(), secret_key.expose(), &salt, kdf)?;
        let context = format::key_context(&self.id(), "vault", Some((&kdf, &salt)));

        self.header.vault_key = wrapping.wrap(&context, &key.0)?;
        self.header.kdf = kdf;
        self.header.salt = salt;

        Ok(())
    }

    /// Opens every env record.
    pub fn env_records(&self, keys: &EnvKeys) -> Result<Vec<(Id, EnvRecord)>> {
        self.open_all(Namespace::Env, &keys.items)
    }

    /// Opens one env record.
    pub fn env_record(&self, keys: &EnvKeys, id: Id) -> Result<EnvRecord> {
        self.open_item(Namespace::Env, &keys.items, id)
    }

    /// Adds or replaces an env record after validating it.
    pub fn put_env(&mut self, keys: &EnvKeys, id: Id, record: &EnvRecord) -> Result<()> {
        record.validate()?;
        self.seal_item(Namespace::Env, &keys.items, id, record)
    }

    /// Opens every personal item.
    pub fn personal_items(&self, keys: &PersonalKeys) -> Result<Vec<(Id, PersonalItem)>> {
        self.open_all(Namespace::Personal, &keys.items)
    }

    /// Opens one personal item.
    pub fn personal_item(&self, keys: &PersonalKeys, id: Id) -> Result<PersonalItem> {
        self.open_item(Namespace::Personal, &keys.items, id)
    }

    /// Adds or replaces a personal item after validating it.
    pub fn put_personal(&mut self, keys: &PersonalKeys, id: Id, item: &PersonalItem) -> Result<()> {
        item.validate()?;
        self.seal_item(Namespace::Personal, &keys.items, id, item)
    }

    /// Removes an item. Fails when it does not exist.
    pub fn remove(&mut self, namespace: Namespace, id: Id) -> Result<()> {
        self.items.remove(&(namespace, id)).map(drop).ok_or(Error::NotFound)
    }

    /// Writes the next version of the file. The counter ends above both its own value and
    /// `seen`, the highest counter this device knows.
    pub fn to_file(&mut self, keys: &EnvKeys, seen: u64, now: i64) -> Result<Vec<u8>> {
        self.header.counter = self
            .header
            .counter
            .max(seen)
            .checked_add(1)
            .ok_or_else(|| Error::invalid("the version counter is exhausted"))?;
        self.header.written_at = now;

        format::serialize(&self.header, &self.items, |file| keys.file.authenticate(&[file]))
    }

    fn open_item<T: DeserializeOwned>(&self, space: Namespace, key: &Key, id: Id) -> Result<T> {
        let sealed = self.items.get(&(space, id)).ok_or(Error::NotFound)?;
        let plain = key.open(&format::item_context(&self.id(), space, &id), sealed)?;

        read_plain(&plain)
    }

    /// Opens every item of a namespace. A large vault is spread over the processors.
    fn open_all<T: DeserializeOwned + Send>(
        &self,
        space: Namespace,
        key: &Key,
    ) -> Result<Vec<(Id, T)>> {
        const WORTH_A_THREAD: usize = 250;

        let items: Vec<(Id, &Sealed)> = self
            .items
            .range((space, Id::from_bytes([0; 16]))..=(space, Id::from_bytes([0xff; 16])))
            .map(|((_, id), sealed)| (*id, sealed))
            .collect();
        let opener = key.opener();
        let open = |(id, sealed): &(Id, &Sealed)| {
            let plain = opener.open(&format::item_context(&self.id(), space, id), sealed)?;
            Ok((*id, read_plain(&plain)?))
        };

        let processors = thread::available_parallelism().map_or(1, NonZero::get);
        let share = items.len().div_ceil(processors).max(WORTH_A_THREAD);
        if items.len() <= share {
            return items.iter().map(open).collect();
        }
        thread::scope(|scope| {
            let workers: Vec<_> = items
                .chunks(share)
                .map(|chunk| {
                    scope.spawn(move || chunk.iter().map(open).collect::<Result<Vec<_>>>())
                })
                .collect();
            let mut all = Vec::with_capacity(items.len());
            for worker in workers {
                all.extend(worker.join().map_err(|_| Error::Crypto("opening items failed"))??);
            }
            Ok(all)
        })
    }

    fn seal_item<T: Serialize>(
        &mut self,
        space: Namespace,
        key: &Key,
        id: Id,
        item: &T,
    ) -> Result<()> {
        let mut plain = to_secret_json(item)?;
        let padded = plain.len().next_multiple_of(PADDING);
        if padded > plain.capacity() {
            let mut larger = zeroize::Zeroizing::new(Vec::with_capacity(padded));
            larger.extend_from_slice(&plain);
            plain = larger;
        }
        // Trailing spaces are valid JSON, so nothing has to be stripped when reading.
        plain.resize(padded, b' ');

        let sealed = key.seal(&format::item_context(&self.id(), space, &id), &plain)?;
        self.items.insert((space, id), sealed);

        Ok(())
    }
}

/// The error text of `serde_json` could quote the value, so it is dropped.
fn read_plain<T: DeserializeOwned>(plain: &[u8]) -> Result<T> {
    serde_json::from_slice(plain).map_err(|_| Error::Damaged("an item cannot be read"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Settings;

    /// Swapping two sealed items inside one vault must fail even without the file's code, for
    /// example if a bug ever skipped it.
    #[test]
    fn swapped_items_do_not_open() {
        let secret_key = SecretKey::random().unwrap();
        let (mut vault, key) =
            Vault::create(&"invented".into(), &secret_key, KdfParams::MINIMUM, 0).unwrap();
        let env = vault.env_keys(&key).unwrap();
        let ids = [Id::random().unwrap(), Id::random().unwrap()];
        for id in ids {
            vault.put_env(&env, id, &EnvRecord::Settings(Settings::default())).unwrap();
        }

        let [first, second] = ids.map(|id| vault.items[&(Namespace::Env, id)].clone());
        vault.items.insert((Namespace::Env, ids[0]), second);
        vault.items.insert((Namespace::Env, ids[1]), first.clone());
        for id in ids {
            assert!(matches!(vault.env_record(&env, id), Err(Error::Tampered(_))));
        }

        // Moving an env item to the personal half fails with either half's key.
        vault.items.insert((Namespace::Personal, ids[0]), first);
        let personal = vault.personal_keys(&key).unwrap();
        assert!(vault.personal_item(&personal, ids[0]).is_err());
        let env_key_on_personal: Result<EnvRecord> =
            vault.open_item(Namespace::Personal, &env.items, ids[0]);
        assert!(env_key_on_personal.is_err());
    }
}
