//! Waiting for the user to unlock or approve.

use crate::output::note;
use ssp_proto::types::WaitReason;
use std::time::{Duration, Instant};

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
