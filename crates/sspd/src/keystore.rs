//! Where the device secret key is kept: the desktop keyring, or a private file without one.
//!
//! The key alone unlocks nothing, so a keyring that any program of the user can read is fine for
//! it. The file is only there while the keyring could not take the key, and saving to the keyring
//! removes it. So when both copies exist the file is the newer one and is used first.

use dbus_secret_service_keyring_store::Store;
use keyring_core::{Entry, api::CredentialStoreApi};
use ssp_core::{Id, SecretText, files, recovery::SecretKey};
use ssp_proto::types::SecretKeyPlace;
use std::{
    collections::HashMap,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};
use zeroize::Zeroizing;

const SERVICE: &str = "secret-sparrow";
/// Long enough for the user to answer the keyring's own unlock prompt.
const ANSWER_LIMIT: Duration = Duration::from_secs(60);
/// For questions that never make the keyring prompt.
const PROBE_LIMIT: Duration = Duration::from_secs(5);
/// Calls that may still hang in the keyring before new ones are refused at once.
const MAX_WAITING: usize = 4;
const MAX_FILE: u64 = 256;

/// Why the device secret key could not be read or written. It never holds the key.
#[derive(Debug, thiserror::Error)]
pub enum KeyStoreError {
    /// The keyring is locked, refused or did not answer in time.
    #[error("the keyring is locked or did not answer")]
    Keyring,
    /// The key file could not be used.
    #[error("the device key file cannot be used: {0}")]
    File(ssp_core::Error),
    /// The stored text is not a secret key.
    #[error("the stored device key is damaged")]
    Damaged,
}

/// Keeps the device secret key of each vault.
///
/// The calls can block for up to a minute while the keyring asks the user to unlock it, so async
/// code must run them on a blocking thread.
pub trait KeyStore: Send {
    /// The key of this vault, or `None` when none was saved. Fails when the key may exist but
    /// cannot be read.
    fn load(&self, vault: &Id) -> Result<Option<SecretKey>, KeyStoreError>;
    /// Saves the key in the best place that works and removes the copy in the other one.
    fn save(&self, vault: &Id, key: &SecretKey) -> Result<(), KeyStoreError>;
    /// Where the key was last read or written, or where it would go.
    fn place(&self) -> SecretKeyPlace;
}

/// The store that uses the desktop keyring, with key files in `folder` as the fallback.
pub fn open(folder: &Path) -> Box<dyn KeyStore> {
    Box::new(Stored::new(folder, SecretService, ANSWER_LIMIT))
}

/// Why a keyring call gave no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RingError {
    /// No keyring runs.
    Absent,
    /// A keyring runs but is locked, refused or silent.
    Unavailable,
}

/// The three keyring calls the store needs.
trait Ring: Send + Sync + 'static {
    fn read(&self, user: &str) -> Result<Option<Zeroizing<String>>, RingError>;
    fn write(&self, user: &str, text: &str) -> Result<(), RingError>;
    fn remove(&self, user: &str) -> Result<(), RingError>;
}

/// The Secret Service (GNOME Keyring or KWallet). It connects for each call, so a keyring that
/// starts or restarts after the agent is found.
struct SecretService;

impl SecretService {
    fn entry(user: &str) -> Result<Entry, RingError> {
        let config = HashMap::from([("connect-timeout", "5")]);
        let store = Store::new_with_configuration(&config).map_err(|_| RingError::Absent)?;

        store.build(SERVICE, user, None).map_err(|_| RingError::Unavailable)
    }
}

// The keyring errors are dropped, because some of them carry the stored bytes.
impl Ring for SecretService {
    fn read(&self, user: &str) -> Result<Option<Zeroizing<String>>, RingError> {
        match Self::entry(user)?.get_password() {
            Ok(text) => Ok(Some(Zeroizing::new(text))),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(_) => Err(RingError::Unavailable),
        }
    }

    fn write(&self, user: &str, text: &str) -> Result<(), RingError> {
        Self::entry(user)?.set_password(text).map_err(|_| RingError::Unavailable)
    }

    fn remove(&self, user: &str) -> Result<(), RingError> {
        match Self::entry(user)?.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(_) => Err(RingError::Unavailable),
        }
    }
}

struct Stored<R> {
    folder: PathBuf,
    ring: Arc<R>,
    limit: Duration,
    waiting: Arc<AtomicUsize>,
    place: Mutex<Option<SecretKeyPlace>>,
}

impl<R: Ring> Stored<R> {
    fn new(folder: &Path, ring: R, limit: Duration) -> Self {
        Self {
            folder: folder.to_owned(),
            ring: Arc::new(ring),
            limit,
            waiting: Arc::default(),
            place: Mutex::new(None),
        }
    }

    /// Runs one keyring call on its own thread and gives up after `limit`. A call that hangs keeps
    /// its thread, so only a few may wait at once.
    fn ask<T: Send + 'static>(
        &self,
        limit: Duration,
        call: impl FnOnce(&R) -> Result<T, RingError> + Send + 'static,
    ) -> Result<T, RingError> {
        if self.waiting.fetch_add(1, Ordering::SeqCst) >= MAX_WAITING {
            self.waiting.fetch_sub(1, Ordering::SeqCst);
            return Err(RingError::Unavailable);
        }

        let (sender, receiver) = mpsc::sync_channel(1);
        let (ring, waiting) = (Arc::clone(&self.ring), Arc::clone(&self.waiting));
        let started = thread::Builder::new().name("keyring".into()).spawn(move || {
            let answer = call(&ring);
            waiting.fetch_sub(1, Ordering::SeqCst);
            // Nobody listens any more when the limit has passed.
            let _ = sender.send(answer);
        });
        if started.is_err() {
            self.waiting.fetch_sub(1, Ordering::SeqCst);
            return Err(RingError::Unavailable);
        }

        receiver.recv_timeout(limit).unwrap_or(Err(RingError::Unavailable))
    }

    fn path(&self, vault: &Id) -> PathBuf {
        self.folder.join(format!("device-key-{vault}"))
    }

    fn read_file(&self, vault: &Id) -> Result<Option<SecretKey>, KeyStoreError> {
        let path = self.path(vault);
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            _ => {}
        }

        let data = files::read_limited(&path, MAX_FILE).map_err(KeyStoreError::File)?;
        let text = std::str::from_utf8(&data).map_err(|_| KeyStoreError::Damaged)?;

        parse(text).map(Some)
    }

    fn write_file(&self, vault: &Id, text: &SecretText) -> Result<(), KeyStoreError> {
        files::private_dir(&self.folder).map_err(KeyStoreError::File)?;
        files::write_atomic(&self.path(vault), text.expose().as_bytes())
            .map_err(KeyStoreError::File)?;

        let saved = self.read_file(vault)?.ok_or(KeyStoreError::Damaged)?;
        if saved.to_text() != *text {
            return Err(KeyStoreError::Damaged);
        }

        Ok(())
    }

    /// Writes to the keyring and reads it back.
    fn write_ring(&self, user: &str, text: &SecretText) -> Result<(), RingError> {
        let (user, text) = (user.to_owned(), text.clone());

        self.ask(self.limit, move |ring| {
            ring.write(&user, text.expose())?;
            match ring.read(&user)? {
                Some(saved) if saved.as_str() == text.expose() => Ok(()),
                _ => Err(RingError::Unavailable),
            }
        })
    }

    fn remove_file(&self, vault: &Id, newer: &SecretText) -> Result<(), KeyStoreError> {
        let path = self.path(vault);
        if fs::symlink_metadata(&path).is_err() {
            return Ok(());
        }
        if files::shred(&path).is_ok() || fs::remove_file(&path).is_ok() {
            return Ok(());
        }

        // A file that stays is read first, so it must not keep an old key.
        self.write_file(vault, newer)
    }

    fn remember(&self, place: SecretKeyPlace) {
        *self.place.lock().unwrap_or_else(PoisonError::into_inner) = Some(place);
    }
}

fn parse(text: &str) -> Result<SecretKey, KeyStoreError> {
    SecretKey::from_text(text).map_err(|_| KeyStoreError::Damaged)
}

impl<R: Ring> KeyStore for Stored<R> {
    fn load(&self, vault: &Id) -> Result<Option<SecretKey>, KeyStoreError> {
        let from_file = self.read_file(vault);
        if let Ok(Some(key)) = from_file {
            self.remember(SecretKeyPlace::File);
            return Ok(Some(key));
        }

        let user = vault.to_string();
        match self.ask(self.limit, move |ring| ring.read(&user)) {
            Ok(Some(text)) => {
                let key = parse(&text)?;
                self.remember(SecretKeyPlace::Keyring);
                Ok(Some(key))
            }
            Ok(None) | Err(RingError::Absent) => from_file,
            Err(RingError::Unavailable) => Err(KeyStoreError::Keyring),
        }
    }

    fn save(&self, vault: &Id, key: &SecretKey) -> Result<(), KeyStoreError> {
        let text = key.to_text();
        let user = vault.to_string();

        let written = self.write_ring(&user, &text);
        if written.is_ok() {
            self.remove_file(vault, &text)?;
            self.remember(SecretKeyPlace::Keyring);
            return Ok(());
        }

        self.write_file(vault, &text)?;
        self.remember(SecretKeyPlace::File);
        // Best effort: the file is read first, so a copy left in the keyring does no harm.
        if written != Err(RingError::Absent) {
            let _ = self.ask(PROBE_LIMIT.min(self.limit), move |ring| ring.remove(&user));
        }

        Ok(())
    }

    fn place(&self) -> SecretKeyPlace {
        if let Some(place) = *self.place.lock().unwrap_or_else(PoisonError::into_inner) {
            return place;
        }

        // Asking for an entry that does not exist never makes the keyring prompt.
        let probe = self.ask(PROBE_LIMIT.min(self.limit), |ring| ring.read("probe"));
        let place = if probe.is_ok() { SecretKeyPlace::Keyring } else { SecretKeyPlace::File };
        self.remember(place);

        place
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        os::unix::fs::{PermissionsExt, symlink},
        time::Instant,
    };

    #[derive(Clone, Copy, Default, PartialEq)]
    enum Mode {
        #[default]
        Works,
        Absent,
        Locked,
        Hangs,
        /// Accepts a write and then loses it.
        Forgets,
    }

    #[derive(Clone, Default)]
    struct Fake(Arc<Mutex<(Mode, HashMap<String, String>)>>);

    impl Fake {
        fn set(&self, mode: Mode) {
            self.0.lock().unwrap().0 = mode;
        }

        fn entries(&self) -> usize {
            self.0.lock().unwrap().1.len()
        }

        fn answer(&self) -> Result<Mode, RingError> {
            let mode = self.0.lock().unwrap().0;
            match mode {
                Mode::Absent => Err(RingError::Absent),
                Mode::Locked => Err(RingError::Unavailable),
                Mode::Hangs => {
                    thread::sleep(Duration::from_secs(600));
                    Err(RingError::Unavailable)
                }
                mode => Ok(mode),
            }
        }
    }

    impl Ring for Fake {
        fn read(&self, user: &str) -> Result<Option<Zeroizing<String>>, RingError> {
            self.answer()?;
            Ok(self.0.lock().unwrap().1.get(user).cloned().map(Zeroizing::new))
        }

        fn write(&self, user: &str, text: &str) -> Result<(), RingError> {
            if self.answer()? != Mode::Forgets {
                self.0.lock().unwrap().1.insert(user.into(), text.into());
            }
            Ok(())
        }

        fn remove(&self, user: &str) -> Result<(), RingError> {
            self.answer()?;
            self.0.lock().unwrap().1.remove(user);
            Ok(())
        }
    }

    fn setup() -> (tempfile::TempDir, Fake, Stored<Fake>, Id) {
        let folder = tempfile::tempdir().unwrap();
        let ring = Fake::default();
        let store = Stored::new(folder.path(), ring.clone(), Duration::from_millis(200));

        (folder, ring, store, Id::random().unwrap())
    }

    fn loaded(store: &impl KeyStore, vault: &Id) -> Option<[u8; 16]> {
        store.load(vault).unwrap().map(|key| *key.expose())
    }

    #[test]
    fn a_key_saved_without_a_keyring_is_found_once_one_runs_and_then_moves() {
        let (folder, ring, store, vault) = setup();
        let key = SecretKey::random().unwrap();
        ring.set(Mode::Absent);

        store.save(&vault, &key).unwrap();
        let file = folder.path().join(format!("device-key-{vault}"));
        assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        assert!(store.place() == SecretKeyPlace::File);
        assert_eq!(loaded(&store, &vault), Some(*key.expose()));

        ring.set(Mode::Works);
        assert_eq!(loaded(&store, &vault), Some(*key.expose()));

        store.save(&vault, &key).unwrap();
        assert!(!file.exists());
        assert!(store.place() == SecretKeyPlace::Keyring);
        assert_eq!(loaded(&store, &vault), Some(*key.expose()));
    }

    #[test]
    fn an_old_keyring_copy_never_wins_over_a_newer_file() {
        let (_folder, ring, store, vault) = setup();
        let (old, new) = (SecretKey::random().unwrap(), SecretKey::random().unwrap());
        store.save(&vault, &old).unwrap();

        ring.set(Mode::Locked);
        store.save(&vault, &new).unwrap();
        ring.set(Mode::Works);

        assert_eq!(ring.entries(), 1);
        assert_eq!(loaded(&store, &vault), Some(*new.expose()));
    }

    #[test]
    fn the_file_is_kept_until_the_keyring_returns_the_key() {
        let (folder, ring, store, vault) = setup();
        let key = SecretKey::random().unwrap();
        ring.set(Mode::Forgets);

        store.save(&vault, &key).unwrap();

        assert!(folder.path().join(format!("device-key-{vault}")).exists());
        assert_eq!(loaded(&store, &vault), Some(*key.expose()));
    }

    #[test]
    fn a_silent_keyring_does_not_hang_the_caller() {
        let (_folder, ring, store, vault) = setup();
        ring.set(Mode::Hangs);
        let start = Instant::now();

        for _ in 0..10 {
            assert!(matches!(store.load(&vault), Err(KeyStoreError::Keyring)));
        }
        let key = SecretKey::random().unwrap();
        store.save(&vault, &key).unwrap();

        assert!(start.elapsed() < Duration::from_secs(5));
        assert_eq!(loaded(&store, &vault), Some(*key.expose()));
    }

    #[test]
    fn a_missing_key_differs_from_one_that_cannot_be_read() {
        let (folder, ring, store, vault) = setup();
        assert!(store.load(&vault).unwrap().is_none());
        ring.set(Mode::Absent);
        assert!(store.load(&vault).unwrap().is_none());
        ring.set(Mode::Locked);
        assert!(store.load(&vault).is_err());

        ring.set(Mode::Works);
        let other = folder.path().join("other");
        fs::write(&other, SecretKey::random().unwrap().to_text().expose()).unwrap();
        symlink(&other, folder.path().join(format!("device-key-{vault}"))).unwrap();
        assert!(store.load(&vault).is_err());
    }

    #[test]
    #[ignore = "needs a running keyring"]
    fn the_real_keyring_takes_and_returns_a_key() {
        let folder = tempfile::tempdir().unwrap();
        let (store, vault) = (open(folder.path()), Id::random().unwrap());
        let (first, second) = (SecretKey::random().unwrap(), SecretKey::random().unwrap());
        assert!(store.load(&vault).unwrap().is_none());

        store.save(&vault, &first).unwrap();
        store.save(&vault, &second).unwrap();

        assert!(store.place() == SecretKeyPlace::Keyring);
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
        assert_eq!(store.load(&vault).unwrap().unwrap().expose(), second.expose());
        SecretService.remove(&vault.to_string()).unwrap();
        assert!(store.load(&vault).unwrap().is_none());
    }
}
