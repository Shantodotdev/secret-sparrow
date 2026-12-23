//! The desktop app: a thin layer between the page and `sspd`. The page can only call the
//! commands in [`command_names`], and never holds the session token.

mod agent;
mod autostart;
mod clipboard;
/// The names of the commands the page can call.
pub mod command_names;
mod commands;
#[cfg(test)]
mod contract_tests;
mod hook;
mod shell;
mod tray;
mod window;

use std::process::ExitCode;

/// Runs the app until the user quits.
pub fn run() -> ExitCode {
    // Before anything that could hold a secret. The web view's own processes are started
    // later and are not covered.
    if cfg!(not(debug_assertions))
        && let Err(error) = secmem_proc::harden_process()
    {
        eprintln!("secret-sparrow: the process could not be protected: {error}");
        return ExitCode::FAILURE;
    }

    match shell::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("secret-sparrow: {error}");
            ExitCode::FAILURE
        }
    }
}
