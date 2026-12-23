//! `ssp status`.

use crate::{
    agent,
    output::{self, Failure, clip, say},
};
use ssp_proto::types::{GetStatus, VaultState};

pub fn status(json: bool) -> Result<u8, Failure> {
    let status = agent::block_on(async { Ok(agent::connect().await?.call(GetStatus {}).await?) })?;
    if json {
        output::json(&status)?;
        return Ok(0);
    }

    say(&format!("Agent: running (version {})", clip(&status.version, 40)));
    say(&format!(
        "Vault: {}",
        match status.vault {
            VaultState::Missing => "not created yet",
            VaultState::Damaged => "damaged",
            VaultState::Locked => "locked",
            VaultState::Open => "unlocked for env values",
        }
    ));
    if status.vault == VaultState::Open {
        let personal = if status.personal_open { "unlocked" } else { "locked" };
        say(&format!("Personal items: {personal}"));
    }
    if status.waiting > 0 {
        say(&format!("Waiting for you in the app: {}", status.waiting));
    }

    Ok(0)
}
