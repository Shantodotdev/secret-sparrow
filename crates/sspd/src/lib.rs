//! `sspd`, the background agent: the only process that holds unlocked keys.

mod activity;
mod agent;
mod approvals;
mod backup;
pub mod caller;
pub mod clock;
pub mod config;
pub mod content;
pub mod harden;
pub mod keystore;
pub mod open;
pub mod quick;
mod rules;
pub mod security_key;
pub mod server;
mod session;
pub mod session_events;
mod unlock;
