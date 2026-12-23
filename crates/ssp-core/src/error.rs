//! Errors of the vault. No variant ever carries a secret value.

use std::io;

/// Result of a vault operation.
pub type Result<T> = std::result::Result<T, Error>;

/// Why a vault operation failed.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The master password or the secret key does not open this vault.
    #[error("the master password or secret key is wrong")]
    WrongCredentials,

    /// The file is not a readable vault: truncated, corrupted or not a vault at all.
    #[error("the vault file is damaged: {0}")]
    Damaged(&'static str),

    /// The file parses, but its contents were changed by something that does not hold the keys.
    #[error("the vault file was tampered with: {0}")]
    Tampered(&'static str),

    /// The file was written by a newer version of the format.
    #[error("the vault uses format version {found}, and this version reads up to {supported}")]
    UnsupportedVersion {
        /// The version in the file.
        found: u16,
        /// The newest version this build reads.
        supported: u16,
    },

    /// The vault is older than one this device has already seen.
    #[error("the vault is older than the last one seen here (version {found}, seen {seen})")]
    Rollback {
        /// The counter in the file.
        found: u64,
        /// The highest counter this device has seen.
        seen: u64,
    },

    /// An item with this id is not in the vault.
    #[error("the item does not exist")]
    NotFound,

    /// Input from outside failed validation. The text says what was wrong, never the value.
    #[error("{0}")]
    Invalid(String),

    /// The key derivation cost in a file or request is outside the accepted range.
    #[error("the key derivation cost is outside the accepted range")]
    KdfCost,

    /// A primitive failed for a reason that is not the caller's input.
    #[error("cryptographic operation failed: {0}")]
    Crypto(&'static str),

    /// A file operation failed.
    #[error("{action}: {source}")]
    Io {
        /// What was being done, with the path when it helps.
        action: String,
        /// The system's error.
        source: io::Error,
    },
}

impl Error {
    /// Wraps an I/O error with what was being done.
    pub fn io(action: impl Into<String>, source: io::Error) -> Self {
        Self::Io { action: action.into(), source }
    }

    /// An error for input that failed validation.
    pub fn invalid(reason: impl Into<String>) -> Self {
        Self::Invalid(reason.into())
    }
}
