//! Messages between `sspd` and its clients, `ssp` and the desktop app.
//!
//! A client connects to the Unix socket, says [`calls::Hello`], and then sends one request at a
//! time. Each frame is a length and a JSON document, see [`frame`]. Every request belongs to one
//! of three rights levels, see [`Right`].

pub mod calls;
pub mod client;
pub mod error;
pub mod frame;
pub mod path;
pub mod types;

pub use calls::{Call, Request, Response, Right};
pub use error::{ErrorCode, ProtoError};
pub use ssp_core::{Id, SecretText};

use serde::{Deserialize, Serialize};

/// Changes when a message changes in a way an older client cannot follow.
pub const PROTOCOL_VERSION: u32 = 1;

/// A request on the wire.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequestFrame {
    /// Chosen by the client and repeated in the answer.
    pub id: u64,
    /// The session token, for requests that need one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<SecretText>,
    /// What is asked.
    pub request: Request,
}

/// An answer on the wire.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResponseFrame {
    /// The id of the request it answers.
    pub id: u64,
    /// The outcome.
    pub result: Result<Response, ProtoError>,
}
