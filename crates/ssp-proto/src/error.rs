//! Failures as the clients see them.

use serde::{Deserialize, Serialize};
use std::fmt;

/// A failed request. The message is written for the user and never holds a secret.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ProtoError {
    /// What kind of failure it is, for the client to act on.
    pub code: ErrorCode,
    /// One plain sentence.
    pub message: String,
    /// When the client may try again, in milliseconds since 1970.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional, type = "number"))]
    pub retry_at: Option<i64>,
}

/// The kinds of failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum ErrorCode {
    /// No vault has been created on this device.
    NoVault,
    /// A vault already exists.
    VaultExists,
    /// The vault file cannot be read or was changed.
    Damaged,
    /// Everything is locked.
    Locked,
    /// Personal items are locked. The rest is open.
    PersonalLocked,
    /// The request needs an unlock on this connection.
    NeedsSession,
    /// The request needs the PIN, security key or master password again.
    NeedsProof,
    /// The password, PIN, secret key or security key is wrong.
    WrongCredentials,
    /// Too many failed unlocks. `retry_at` says when the next one is accepted.
    TooManyAttempts,
    /// Quick unlock is not available, so the master password is needed.
    NeedsPassword,
    /// The vault or device record is older than, or differs from, the last one seen here. It
    /// opens only after the user accepts it.
    Rollback,
    /// The user denied the request.
    Denied,
    /// Nobody answered in time.
    TimedOut,
    /// The project, key, item, rule or request does not exist.
    NotFound,
    /// Something with that name already exists.
    Conflict,
    /// The input failed validation.
    Invalid,
    /// A security key, keyring or other device is missing or failed.
    Device,
    /// A file could not be read or written.
    Io,
    /// The message is not one this agent understands.
    BadRequest,
    /// The agent failed in a way that is not the caller's fault.
    Internal,
}

impl ProtoError {
    /// An error with a code and a message for the user.
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self { code, message: message.into(), retry_at: None }
    }
}

impl fmt::Display for ProtoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl From<ssp_core::Error> for ProtoError {
    fn from(error: ssp_core::Error) -> Self {
        use ssp_core::Error as Core;
        let code = match &error {
            Core::WrongCredentials => ErrorCode::WrongCredentials,
            Core::Damaged(_)
            | Core::Tampered(_)
            | Core::UnsupportedVersion { .. }
            | Core::KdfCost => ErrorCode::Damaged,
            Core::Rollback { .. } => ErrorCode::Rollback,
            Core::NotFound => ErrorCode::NotFound,
            Core::Invalid(_) => ErrorCode::Invalid,
            Core::Io { .. } => ErrorCode::Io,
            Core::Crypto(_) => ErrorCode::Internal,
        };

        Self::new(code, error.to_string())
    }
}
