//! `ssp lock`.

use crate::{
    agent,
    output::{Failure, say},
};
use ssp_proto::types::Lock;

pub fn lock() -> Result<u8, Failure> {
    // An agent that does not run holds no key, so there is nothing to start it for.
    if !agent::is_running()? {
        say("The agent is not running, so nothing is unlocked.");
        return Ok(0);
    }

    agent::block_on(async {
        agent::connect().await?.call(Lock {}).await?;
        Ok(())
    })?;
    say("Locked.");

    Ok(0)
}
