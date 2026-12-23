//! `ssp run` and `ssp shell`.

use super::{
    here, list, state,
    wait::{Waiting, lost},
};
use crate::{
    agent,
    args::RunArgs,
    output::{Failure, clip, escape, note},
    run::{self, RunPlan},
    shell,
};
use ssp_core::model::env::{check_key_name, check_value};
use ssp_proto::{
    client::Client,
    types::ProjectRef,
    types::{GrantedRun, RunEnv, RunReply, RunWait},
};
use std::{
    collections::BTreeSet,
    ffi::OsString,
    path::{Path, PathBuf},
};

/// What is asked of the agent, and how the program is started.
struct Job {
    argv: Vec<OsString>,
    /// The command as the waiting message names it.
    shown: String,
    stage: Option<String>,
    only: Vec<String>,
    allow_missing: bool,
    no_mask: bool,
    file: Option<PathBuf>,
    /// An interactive shell. Leaving it says nothing about whether imported env files still are
    /// needed.
    subshell: bool,
}

pub fn run(args: RunArgs) -> Result<u8, Failure> {
    let shown = args
        .command
        .iter()
        .enumerate()
        .map(|(index, word)| {
            let word = match index {
                0 => Path::new(word).file_name().unwrap_or(word),
                _ => word,
            };
            word.to_string_lossy().into_owned()
        })
        .collect::<Vec<_>>()
        .join(" ");

    execute(Job {
        argv: args.command,
        shown: clip(&shown, 100),
        stage: args.stage,
        only: args.only,
        allow_missing: args.allow_missing,
        no_mask: args.no_mask,
        file: args.file,
        subshell: false,
    })
}

pub fn shell(stage: Option<String>) -> Result<u8, Failure> {
    execute(Job {
        argv: shell::shell_argv(),
        shown: "shell".to_owned(),
        stage,
        only: Vec::new(),
        // A shell is useful without one key, and has no option to say so.
        allow_missing: true,
        no_mask: false,
        file: None,
        subshell: true,
    })
}

/// The runner's error with its exit code, such as 127 for a program that is not found.
fn failed(error: run::RunError) -> Failure {
    let code = u8::try_from(error.exit_code()).unwrap_or(1);
    Failure { code, message: escape(&error.to_string()) }
}

fn execute(mut job: Job) -> Result<u8, Failure> {
    let place = here()?;
    let project = place.reference()?;
    let stage = place.stage(job.stage.as_deref())?;

    let program = job.argv.first_mut().ok_or_else(|| Failure::usage("no command was given"))?;
    *program = run::resolve_program(program).map_err(failed)?.into_os_string();
    // The approval shows the command exactly, so it has to be text.
    let command = job
        .argv
        .iter()
        .map(|word| word.to_str().map(str::to_owned))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| Failure::new("the command holds bytes that are not text"))?;

    job.only.iter().try_for_each(|key| check_key_name(key))?;
    let keys: BTreeSet<String> = if job.only.is_empty() {
        place.file.as_ref().and_then(|file| file.stages.get(&stage).cloned()).unwrap_or_default()
    } else {
        job.only.iter().cloned().collect()
    };

    let request = RunEnv {
        project,
        stage,
        command,
        keys,
        allow_missing: job.allow_missing,
        unmasked: job.no_mask,
    };
    let (run, wanted) = agent::block_on(ask(request, &job))?;
    check_grant(&run, &wanted, job.allow_missing)?;

    let GrantedRun { project, stage, values, unmasked } = run;
    let values: Vec<_> = values
        .into_iter()
        // Never more than was asked for, and nothing that could change which program runs.
        .filter(|value| wanted.is_empty() || wanted.contains(&value.name))
        .filter(|value| {
            let usable = check_key_name(&value.name).is_ok() && check_value(&value.value).is_ok();
            if !usable {
                note("ssp: a key with an unusable name or value was left out");
            }
            usable
        })
        .collect();

    // Masking is off only when the user asked for it and the agent allowed it.
    let masked = !(job.no_mask && unmasked);
    if job.no_mask && masked {
        note("ssp: the agent did not allow unmasked output, so values are masked");
    }

    let given: BTreeSet<String> = values.iter().map(|value| value.name.clone()).collect();
    let mut vars = vec![("SSP_PROJECT".to_owned(), project.clone())];
    if job.subshell {
        vars.push(shell::shell_var(&project, &stage));
    }
    vars.push(("SSP_STAGE".to_owned(), stage.clone()));
    let plan = RunPlan { argv: job.argv, values, masked, env_file: job.file, vars };
    let code = run::run(plan).map_err(failed)?;
    if code == 0 && !job.subshell {
        let deletable = state::record_run(&project, &stage, &given);
        if deletable > 0 {
            note(&format!(
                "ssp: {deletable} imported env files are safe to delete now, run ssp import --clean"
            ));
        }
    }

    Ok(u8::try_from(code).unwrap_or(1))
}

/// Gets the values. Returns them with the keys that were finally asked for.
///
/// The connection closes when this returns, so the program never inherits the socket.
async fn ask(mut request: RunEnv, job: &Job) -> Result<(GrantedRun, BTreeSet<String>), Failure> {
    let mut client = agent::connect().await?;
    // After Hello: the agent reads who we are while the process can still be inspected.
    run::harden().map_err(failed)?;

    drop_missing(&mut client, &mut request, job.allow_missing).await?;
    let wanted = request.keys.clone();
    let what = match &request.project {
        ProjectRef::Id(id) | ProjectRef::Origin(id) => {
            format!("{} ({}, {})", job.shown, clip(id, 80), request.stage)
        }
    };

    let mut waiting = Waiting::new(what);
    let mut reply = client.call(request).await?;
    loop {
        match reply {
            RunReply::Granted(run) => return Ok((run, wanted)),
            RunReply::Waiting(held) => {
                waiting.pause(held.reason).await;
                reply = client.call(RunWait { ticket: held.ticket }).await.map_err(lost)?;
            }
        }
    }
}

/// Finds missing keys before the user is asked to approve anything. A locked vault cannot be
/// listed, and then the agent leaves them out and [`check_grant`] reports them afterwards.
async fn drop_missing(
    client: &mut Client,
    request: &mut RunEnv,
    allow_missing: bool,
) -> Result<(), Failure> {
    if request.keys.is_empty() {
        return Ok(());
    }
    let project = Some(request.project.clone());
    let Ok(listing) = list(client, project, Some(request.stage.clone())).await else {
        return Ok(());
    };
    if listing.is_empty() {
        return Ok(());
    }

    let present: BTreeSet<&str> = listing
        .iter()
        .flat_map(|project| &project.keys)
        .filter(|key| key.stage == request.stage)
        .map(|key| key.name.as_str())
        .collect();
    let missing: Vec<String> =
        request.keys.iter().filter(|key| !present.contains(key.as_str())).cloned().collect();
    report_missing(&missing, allow_missing)?;
    missing.iter().for_each(|key| {
        request.keys.remove(key);
    });
    // An empty list would ask for every key of the stage.
    if request.keys.is_empty() {
        return Err(Failure::new("none of the wanted keys are in the vault"));
    }

    Ok(())
}

fn check_grant(
    run: &GrantedRun,
    wanted: &BTreeSet<String>,
    allow_missing: bool,
) -> Result<(), Failure> {
    let missing: Vec<String> = wanted
        .iter()
        .filter(|key| !run.values.iter().any(|value| &value.name == *key))
        .cloned()
        .collect();

    report_missing(&missing, allow_missing)
}

fn report_missing(missing: &[String], allow_missing: bool) -> Result<(), Failure> {
    if missing.is_empty() {
        return Ok(());
    }
    let names = clip(&missing.join(", "), 500);
    if !allow_missing {
        return Err(Failure::new(format!(
            "the vault lacks: {names}. Add them, or use --allow-missing."
        )));
    }
    note(&format!("ssp: running without: {names}"));

    Ok(())
}
