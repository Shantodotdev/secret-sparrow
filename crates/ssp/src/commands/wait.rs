//! Waiting for the user to unlock or approve.

use crate::output::{Failure, note};
use ssp_proto::{ErrorCode, ProtoError, types::WaitReason};
use std::time::{Duration, Instant};

/// The failure of a request that was waiting. A lost connection then means the agent went away
/// with the request.
pub fn lost(error: ProtoError) -> Failure {
    match error.code {
        ErrorCode::Io => Failure::new("The agent stopped or restarted. Run the command again."),
        _ => error.into(),
    }
}

/// Prints each reason once and keeps the polling calm.
///
/// Ctrl+C needs no handling: it ends the process, the socket closes and the agent drops the
/// request.
pub struct Waiting {
    /// What an approval is for, such as `bun dev (lantern-shop, dev)`.
    what: String,
    told: Vec<WaitReason>,
    asked: Instant,
}

impl Waiting {
    pub fn new(what: String) -> Self {
        Self { what, told: Vec::new(), asked: Instant::now() }
    }

    /// Call before asking again.
    pub async fn pause(&mut self, reason: WaitReason) {
        if !self.told.contains(&reason) {
            self.told.push(reason);
            note(&match reason {
                WaitReason::Unlock => "Waiting for you to unlock Secret Sparrow...".to_owned(),
                WaitReason::Approval => {
                    format!("Waiting for approval in Secret Sparrow: {}...", self.what)
                }
            });
        }

        // The agent holds a wait request for a while. This only matters if it answers at once.
        tokio::time::sleep(Duration::from_millis(200).saturating_sub(self.asked.elapsed())).await;
        self.asked = Instant::now();
    }
}
