//! `ssp import --clean`: deletes imported env files that are proven to be in the vault.

use super::{env_file, state};
use crate::{
    agent,
    output::{Failure, escape, note, say},
    project::shown,
    run,
};
use ssp_proto::{
    ErrorCode,
    client::Client,
    types::{ListKeys, ProjectRef},
};
use std::{
    fs,
    io::{BufRead, IsTerminal},
    os::unix::fs::MetadataExt,
};

pub fn clean(yes: bool) -> Result<u8, Failure> {
    let mut record = state::load();
    record.files.retain(|file| fs::symlink_metadata(&file.path).is_ok());
    if record.files.is_empty() {
        say("There are no imported files to delete.");
        return Ok(0);
    }

    let ready = agent::block_on(async {
        let mut client = agent::connect().await?;
        run::harden().map_err(|error| Failure::new(escape(&error.to_string())))?;

        let mut ready = Vec::new();
        for file in &record.files {
            match blocker(&mut client, file).await? {
                None => ready.push(file.path.clone()),
                Some(why) => note(&format!("Keeping {}: {why}.", shown(&file.path))),
            }
        }
        Ok(ready)
    })?;
    if ready.is_empty() {
        say("Nothing can be deleted yet.");
        return Ok(0);
    }

    say("These files are in the vault and a run has worked since:");
    ready.iter().for_each(|path| say(&format!("  {}", shown(path))));
    if !yes && !confirmed()? {
        say("Nothing was deleted.");
        return Ok(0);
    }

    let mut failed = false;
    for path in &ready {
        match ssp_core::files::shred(path) {
            Ok(()) => say(&format!("Deleted {}", shown(path))),
            Err(error) => {
                note(&format!("ssp: {}", escape(&error.to_string())));
                failed = true;
            }
        }
    }
    record.files.retain(|file| fs::symlink_metadata(&file.path).is_ok());
    state::save(&record)?;

    Ok(u8::from(failed))
}

/// Why a file must stay, or nothing when it can go.
async fn blocker(
    client: &mut Client,
    file: &state::Imported,
) -> Result<Option<&'static str>, Failure> {
    let Ok(info) = fs::symlink_metadata(&file.path) else {
        return Ok(Some("it cannot be read"));
    };
    if !info.is_file() || info.nlink() > 1 {
        return Ok(Some("it is a link, so deleting it could destroy another file"));
    }
    if state::Stamp::of(&info) != file.stamp {
        return Ok(Some("it changed after the import"));
    }
    if file.keys.is_empty() {
        return Ok(Some("what the vault held at the import is not recorded, so import it again"));
    }
    if !file.run_ok {
        return Ok(Some("no `ssp run` of its stage with all of its keys has succeeded yet"));
    }
    let Ok(parsed) = env_file::read(&file.path) else {
        return Ok(Some("it cannot be read"));
    };

    let project = Some(ProjectRef::Id(file.project.clone()));
    let listing = match client.call(ListKeys { project, stage: Some(file.stage.clone()) }).await {
        Ok(listing) => listing,
        // Only this file's record points at something that is gone.
        Err(error) if error.code == ErrorCode::NotFound => {
            return Ok(Some("the vault no longer has its project or stage"));
        }
        Err(error) => return Err(error.into()),
    };
    let keys: Vec<state::Proof> = listing
        .iter()
        .flat_map(|project| &project.keys)
        .filter(|key| key.stage == file.stage)
        .map(state::Proof::of)
        .collect();
    // The file has not changed, so the vault holds its values when every key is still the one
    // that was recorded right after the import.
    let stored = parsed.values.iter().all(|(name, _)| {
        let recorded = file.keys.iter().find(|proof| &proof.name == name);
        recorded.is_some_and(|proof| keys.contains(proof))
    });

    Ok((!stored || !parsed.skipped_lines.is_empty()).then_some(
        "the vault no longer holds all of its values, perhaps because another file was imported \
         since",
    ))
}

fn confirmed() -> Result<bool, Failure> {
    if !std::io::stdin().is_terminal() || !std::io::stderr().is_terminal() {
        return Err(Failure::usage("add --yes to delete without a terminal to ask on"));
    }
    note("Delete them? [y/N]");
    let mut answer = String::new();
    std::io::stdin()
        .lock()
        .read_line(&mut answer)
        .map_err(|_| Failure::new("the answer could not be read"))?;

    Ok(matches!(answer.trim(), "y" | "Y" | "yes"))
}
