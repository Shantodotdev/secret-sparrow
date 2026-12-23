//! The vault of Secret Sparrow: its file format, cryptography and item model.
//!
//! This crate is the only code that reads or writes the vault format or touches cryptography. It
//! has no network, user interface or async dependencies, and does no I/O beyond files.

pub mod crypto;
pub mod error;
pub mod export;
pub mod files;
pub mod format;
pub mod id;
pub mod import;
pub mod model;
pub mod recovery;
pub mod secret;
pub mod store;
pub mod vault;

pub use error::{Error, Result};
pub use id::Id;
pub use secret::SecretText;
