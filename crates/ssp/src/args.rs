//! The command line's arguments.

use clap::{ArgGroup, Args, Parser, Subcommand};
use std::{ffi::OsString, path::PathBuf};

/// Runs programs with a project's env values, without showing them.
#[derive(Parser)]
#[command(
    name = "ssp",
    version,
    after_help = "Exit codes: 0 ok, 1 error, 2 usage, 3 locked, \
    4 denied. `ssp run` and `ssp shell` pass on the program's own code."
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Run a command with the project's env values
    Run(RunArgs),
    /// Open your shell with the project's env values
    Shell {
        /// Stage to use
        #[arg(long)]
        stage: Option<String>,
    },
    /// List keys, masked
    Ls {
        /// Only this stage
        #[arg(long)]
        stage: Option<String>,
        /// Every project, not only this one
        #[arg(long)]
        all: bool,
        #[arg(long)]
        json: bool,
    },
    /// List projects
    Projects {
        #[arg(long)]
        json: bool,
    },
    /// Compare two stages by fingerprint
    Diff {
        first: String,
        second: String,
        #[arg(long)]
        json: bool,
    },
    /// Compare .ssp.toml with the vault
    Check {
        #[arg(long)]
        json: bool,
    },
    /// Write .ssp.toml for this repository
    Init {
        /// Project id
        #[arg(long)]
        project: Option<String>,
        /// Stage to list, once for each
        #[arg(long = "stage")]
        stages: Vec<String>,
    },
    /// Move an env file into the vault
    Import(ImportArgs),
    /// Lock everything
    Lock,
    /// Show whether the vault is locked
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Add the guard hook to Claude Code
    InstallHook {
        /// Take the hook out again
        #[arg(long, conflicts_with = "status")]
        remove: bool,
        /// Only say whether it is installed
        #[arg(long)]
        status: bool,
        #[arg(long)]
        json: bool,
    },
    /// No command prints a value
    #[command(hide = true, aliases = ["reveal", "export", "show"])]
    Get {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        rest: Vec<OsString>,
    },
}

#[derive(Args)]
pub struct RunArgs {
    /// Stage to use
    #[arg(long)]
    pub stage: Option<String>,
    /// Also write the values to a private env file for tools that need one
    #[arg(long, value_name = "PATH")]
    pub file: Option<PathBuf>,
    /// Only these keys
    #[arg(long, value_delimiter = ',', value_name = "KEY")]
    pub only: Vec<String>,
    /// Run even when the vault lacks a key
    #[arg(long)]
    pub allow_missing: bool,
    /// Do not mask values in the output (needs approval)
    #[arg(long)]
    pub no_mask: bool,
    /// The command, after `--`
    #[arg(last = true, required = true, value_name = "COMMAND")]
    pub command: Vec<OsString>,
}

#[derive(Args)]
#[command(group(ArgGroup::new("source").required(true).args(["file", "find", "clean"])))]
pub struct ImportArgs {
    /// The env file
    pub file: Option<PathBuf>,
    /// Stage to store the values in
    #[arg(long, required_unless_present_any = ["find", "clean"])]
    pub stage: Option<String>,
    /// Project id, when there is no .ssp.toml
    #[arg(long)]
    pub project: Option<String>,
    /// Remind me to delete the file once a run works
    #[arg(long, requires = "file")]
    pub delete: bool,
    /// Look for env files in every worktree of this repository
    #[arg(long, value_name = "DIR", num_args = 0..=1)]
    pub find: Option<Option<PathBuf>>,
    /// Delete imported files after a successful run
    #[arg(long)]
    pub clean: bool,
    /// Delete without asking
    #[arg(long, requires = "clean")]
    pub yes: bool,
}
