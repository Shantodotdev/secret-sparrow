//! `ssp install-hook`.

use crate::{
    hook::settings::{self, State},
    output::{self, Failure, say},
    project::shown,
};
use serde::Serialize;

#[derive(Serialize)]
struct Report<'a> {
    installed: bool,
    settings: &'a str,
    command: Option<&'a str>,
}

pub fn install_hook(remove: bool, status: bool, json: bool) -> Result<u8, Failure> {
    let path = settings::path()?;
    let shown_path = shown(&path);
    let (state, message) = if status {
        let state = settings::status(&path)?;
        let message = match &state {
            State::Installed(_) => format!("The guard hook is installed in {shown_path}."),
            State::Missing => format!("The guard hook is not installed in {shown_path}."),
        };
        (state, message)
    } else if remove {
        let removed = settings::remove(&path)?;
        let message = if removed {
            format!("Removed the guard hook from {shown_path}.")
        } else {
            format!("The guard hook was not in {shown_path}.")
        };
        (State::Missing, message)
    } else {
        let (command, changed) = settings::install(&path)?;
        let message = if changed {
            format!(
                "Added the guard hook to {shown_path}. It catches mistakes only: a program that \
                 gets a value can still leak it."
            )
        } else {
            format!("The guard hook is already in {shown_path}.")
        };
        (State::Installed(command), message)
    };

    if json {
        let command = match &state {
            State::Installed(command) => Some(command.as_str()),
            State::Missing => None,
        };
        output::json(&Report {
            installed: command.is_some(),
            settings: &path.to_string_lossy(),
            command,
        })?;
    } else {
        say(&message);
    }

    Ok(0)
}
