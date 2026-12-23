//! One connection and the session it may hold.

use crate::caller::{CallerFacts, CliCheck};
use ssp_core::{Result, SecretText, crypto::random_bytes};
use std::sync::{Mutex, PoisonError};

/// A connection on the socket.
pub(crate) struct Connection {
    /// Unique while the agent runs. Tickets belong to it.
    pub id: u64,
    /// Read once, at `Hello`.
    pub caller: CallerFacts,
    /// Whether the caller is the installed `ssp`. Decided at `Hello` as well.
    pub cli: CliCheck,
    session: Mutex<Option<Session>>,
}

struct Session {
    token: SecretText,
    /// The lock generation it was opened in. A full lock starts a new one.
    generation: u64,
    /// When this connection created the vault, on the boot clock.
    created_vault_at: Option<i64>,
}

impl Connection {
    pub fn new(id: u64, caller: CallerFacts, cli: CliCheck) -> Self {
        Self { id, caller, cli, session: Mutex::new(None) }
    }

    /// Starts a session and gives its token. An earlier session of the connection ends.
    pub fn open_session(
        &self,
        generation: u64,
        created_vault_at: Option<i64>,
    ) -> Result<SecretText> {
        let token = SecretText::new(
            random_bytes::<32>()?.iter().map(|byte| format!("{byte:02x}")).collect(),
        );
        let mut session = self.session.lock().unwrap_or_else(PoisonError::into_inner);
        // A new token does not restart the time for the first recovery kit.
        let created_vault_at = created_vault_at
            .or_else(|| session.as_ref().and_then(|earlier| earlier.created_vault_at));
        *session = Some(Session { token: token.clone(), generation, created_vault_at });

        Ok(token)
    }

    /// Whether the token is this connection's and no full lock happened since. The comparison
    /// takes constant time.
    pub fn holds(&self, token: Option<&SecretText>, generation: u64) -> bool {
        let session = self.session.lock().unwrap_or_else(PoisonError::into_inner);

        match (session.as_ref(), token) {
            (Some(session), Some(token)) => {
                session.token == *token && session.generation == generation
            }
            _ => false,
        }
    }

    /// When this connection created the vault, if it did.
    pub fn created_vault_at(&self) -> Option<i64> {
        let session = self.session.lock().unwrap_or_else(PoisonError::into_inner);
        session.as_ref().and_then(|session| session.created_vault_at)
    }
}
