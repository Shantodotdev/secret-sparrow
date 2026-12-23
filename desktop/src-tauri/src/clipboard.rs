//! The clipboard: values are put there by this process, marked as sensitive, and taken away
//! again while it still holds them.

use arboard::SetExtLinux;
use sha2::{Digest, Sha256};
use ssp_proto::{ErrorCode, ProtoError, SecretText};
use std::{
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use zeroize::Zeroizing;

/// The part of the system's clipboard that is used.
pub trait Board: Send {
    /// Puts text there and asks clipboard managers not to keep it.
    fn put(&mut self, text: &str) -> Result<(), ()>;
    /// The text there now, if there is any.
    fn read(&mut self) -> Option<Zeroizing<String>>;
    /// Empties the clipboard.
    fn empty(&mut self) -> Result<(), ()>;
}

/// The system's clipboard. It is opened on first use and then kept, because on X11 the content
/// lives only as long as its owner.
#[derive(Default)]
pub struct SystemBoard(Option<arboard::Clipboard>);

impl SystemBoard {
    fn open(&mut self) -> Result<&mut arboard::Clipboard, ()> {
        if self.0.is_none() {
            self.0 = Some(arboard::Clipboard::new().map_err(drop)?);
        }

        self.0.as_mut().ok_or(())
    }
}

impl Board for SystemBoard {
    fn put(&mut self, text: &str) -> Result<(), ()> {
        self.open()?.set().exclude_from_history().text(text).map_err(drop)
    }

    fn read(&mut self) -> Option<Zeroizing<String>> {
        self.open().ok()?.get_text().ok().map(Zeroizing::new)
    }

    fn empty(&mut self) -> Result<(), ()> {
        self.open()?.clear().map_err(drop)
    }
}

type Fingerprint = [u8; 32];

struct State<B> {
    board: B,
    /// Hash of the value we put there, and which copy it was.
    held: Option<(Fingerprint, u64)>,
    copies: u64,
}

/// Remembers what was copied, so only that is ever cleared.
pub struct Copier<B = SystemBoard> {
    state: Mutex<State<B>>,
}

impl<B: Board + Default> Default for Copier<B> {
    fn default() -> Self {
        Self::new(B::default())
    }
}

impl<B: Board> Copier<B> {
    /// A copier on a clipboard.
    pub fn new(board: B) -> Self {
        Self { state: Mutex::new(State { board, held: None, copies: 0 }) }
    }

    /// Copies a value and returns the number of this copy.
    pub fn copy(&self, value: &SecretText) -> Result<u64, ProtoError> {
        let mut state = self.lock();
        state
            .board
            .put(value.expose())
            .map_err(|()| ProtoError::new(ErrorCode::Device, "the clipboard could not be used"))?;
        state.copies += 1;
        state.held = Some((hash(value.expose()), state.copies));

        Ok(state.copies)
    }

    /// Clears our value, unless a later copy of ours replaced the one numbered `copy`.
    pub fn expire(&self, copy: u64) {
        let mut state = self.lock();
        if state.held.is_some_and(|(_, held)| held == copy) {
            clear(&mut state);
        }
    }

    /// Clears whatever of ours is still there.
    pub fn clear(&self) {
        clear(&mut self.lock());
    }

    fn lock(&self) -> MutexGuard<'_, State<B>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl<B: Board + 'static> Copier<B> {
    /// Copies a value, clears it after `seconds`, and returns when that is, in milliseconds
    /// since 1970.
    pub fn copy_for(
        self: &std::sync::Arc<Self>,
        value: &SecretText,
        seconds: u32,
    ) -> Result<i64, ProtoError> {
        let copy = self.copy(value)?;
        let lifetime = Duration::from_secs(seconds.into());

        let copier = self.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(lifetime).await;
            copier.expire(copy);
        });

        let ends = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default() + lifetime;
        Ok(i64::try_from(ends.as_millis()).unwrap_or(i64::MAX))
    }
}

/// Leaves the clipboard alone when the user copied something else since.
fn clear<B: Board>(state: &mut State<B>) {
    let Some((ours, _)) = state.held else { return };
    let still_there = state.board.read().is_some_and(|text| hash(&text) == ours);
    // A failed clear is kept, so the next lock or quit tries again.
    if !still_there || state.board.empty().is_ok() {
        state.held = None;
    }
}

fn hash(text: &str) -> Fingerprint {
    Sha256::digest(text.as_bytes()).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake(Option<String>);

    impl Board for Fake {
        fn put(&mut self, text: &str) -> Result<(), ()> {
            self.0 = Some(text.to_owned());
            Ok(())
        }

        fn read(&mut self) -> Option<Zeroizing<String>> {
            self.0.clone().map(Zeroizing::new)
        }

        fn empty(&mut self) -> Result<(), ()> {
            self.0 = None;
            Ok(())
        }
    }

    fn content(copier: &Copier<Fake>) -> Option<String> {
        copier.lock().board.0.clone()
    }

    #[test]
    fn our_value_is_cleared() {
        let copier = Copier::new(Fake::default());
        let copy = copier.copy(&"invented-value".into()).unwrap();

        copier.expire(copy);

        assert_eq!(content(&copier), None);
    }

    #[test]
    fn something_the_user_copied_later_stays() {
        let copier = Copier::new(Fake::default());
        let copy = copier.copy(&"invented-value".into()).unwrap();
        copier.lock().board.0 = Some("a shopping list".into());

        copier.expire(copy);
        copier.clear();

        assert_eq!(content(&copier).as_deref(), Some("a shopping list"));
    }

    #[test]
    fn an_old_timer_does_not_cut_a_newer_copy_short() {
        let copier = Copier::new(Fake::default());
        let first = copier.copy(&"invented-first".into()).unwrap();
        copier.copy(&"invented-second".into()).unwrap();

        copier.expire(first);
        assert_eq!(content(&copier).as_deref(), Some("invented-second"));

        copier.clear();
        assert_eq!(content(&copier), None);
    }
}
