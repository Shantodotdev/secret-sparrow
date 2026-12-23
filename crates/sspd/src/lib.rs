//! `sspd`, the background agent: the only process that holds unlocked keys.

pub mod caller;
pub mod clock;
pub mod content;
pub mod harden;
pub mod keystore;
pub mod open;
pub mod quick;
pub mod security_key;
pub mod session_events;
