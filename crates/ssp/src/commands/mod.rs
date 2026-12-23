//! One file per command.

mod check;
mod diff;
mod env_file;
mod import;
mod import_clean;
mod import_find;
mod init;
mod install_hook;
mod lock;
mod ls;
mod projects;
mod run;
mod state;
mod status;
mod wait;

use crate::{
    args::Command,
    output::Failure,
    project::{self, Place},
};
use ssp_proto::{client::Client, types::KeyListing, types::ListKeys, types::ProjectRef};

/// Runs a command and returns its exit code.
pub fn dispatch(command: Command) -> Result<u8, Failure> {
    match command {
        Command::Run(args) => run::run(args),
        Command::Shell { stage } => run::shell(stage),
        Command::Ls { stage, all, json } => ls::ls(stage, all, json),
        Command::Projects { json } => projects::projects(json),
        Command::Diff { first, second, json } => diff::diff(&first, &second, json),
        Command::Check { json } => check::check(json),
        Command::Init { project, stages } => init::init(project, stages),
        Command::Import(args) if args.clean => import_clean::clean(args.yes),
        Command::Import(args) => match args.find {
            Some(folder) => import_find::find(folder),
            None => import::import(args),
        },
        Command::Lock => lock::lock(),
        Command::Status { json } => status::status(json),
        Command::InstallHook { remove, status, json } => {
            install_hook::install_hook(remove, status, json)
        }
        Command::Get { .. } => Err(Failure::usage(
            "ssp has no command that shows a value. Use `ssp run -- <command>` to give the values \
             to a program, and `ssp ls` to see the key names.",
        )),
    }
}

/// The place of the current folder.
fn here() -> Result<Place, Failure> {
    let folder =
        std::env::current_dir().map_err(|_| Failure::new("the current folder cannot be read"))?;

    project::locate(&folder)
}

/// Masked keys of one project, or of all.
async fn list(
    client: &mut Client,
    project: Option<ProjectRef>,
    stage: Option<String>,
) -> Result<Vec<KeyListing>, Failure> {
    Ok(client.call(ListKeys { project, stage }).await?)
}
