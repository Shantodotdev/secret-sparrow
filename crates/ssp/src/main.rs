//! The `ssp` command. It only uses the socket's plain requests, never asks for the master password
//! and has no command that prints a value.

mod agent;
mod args;
mod commands;
mod hook;
mod mask;
mod output;
mod project;
mod run;
mod shell;

use clap::Parser;
use std::{env, ffi::OsString, process::ExitCode};

fn main() -> ExitCode {
    let raw: Vec<OsString> = env::args_os().collect();
    // Answered before the argument parser, which exits with 2 on a bad argument. For a Claude Code
    // hook that means "block", so a mismatch of versions would block every command.
    if raw.get(1).is_some_and(|word| word == "hook") {
        return ExitCode::from(hook::main(raw.get(2..).unwrap_or_default()));
    }

    match commands::dispatch(args::Cli::parse().command) {
        Ok(code) => ExitCode::from(code),
        Err(failure) => {
            output::note(&format!("ssp: {}", failure.message));
            ExitCode::from(failure.code)
        }
    }
}
