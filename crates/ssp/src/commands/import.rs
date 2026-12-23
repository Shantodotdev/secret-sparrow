//! `ssp import <file>`: offers an env file's values to the agent. No value is ever printed.

use super::{
    env_file,
    init::default_id,
    list, state,
    wait::{Waiting, lost},
};
use crate::{
    agent,
    args::ImportArgs,
    output::{Failure, clip, escape, note, say},
    project::{self, FILE_NAME, Place, shown},
    run,
};
use ssp_core::model::env::{check_key_name, check_project_id, check_stage, check_value};
use ssp_proto::{
    types::ProjectRef,
    types::{EnvImportResult, ImportReply, ImportWait, MaskedKey, NamedValue, OfferImport},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
};

pub fn import(args: ImportArgs) -> Result<u8, Failure> {
    let (Some(file), Some(stage)) = (args.file, args.stage) else {
        return Err(Failure::usage("give a file and --stage"));
    };
    check_stage(&stage)?;
    args.project.as_deref().map_or(Ok(()), check_project_id)?;

    let path = fs::canonicalize(
        file.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(".".as_ref()),
    )
    .ok()
    .zip(file.file_name())
    .map(|(folder, name)| folder.join(name))
    .ok_or_else(|| Failure::new(format!("{} was not found", shown(&file))))?;
    // The project is the one of the file's folder, wherever the command is typed.
    let place = project::locate(path.parent().unwrap_or(&path))?;
    let reference = reference(&place, args.project)?;
    let name = match &reference {
        ProjectRef::Id(id) => id.clone(),
        ProjectRef::Origin(origin) => {
            default_id(&place).unwrap_or_else(|| origin.chars().take(80).collect())
        }
    };

    let (result, names, listed, complete) = agent::block_on(async {
        let mut client = agent::connect().await?;
        run::harden().map_err(|error| Failure::new(escape(&error.to_string())))?;

        let stamp = fs::symlink_metadata(&path).ok().map(|info| state::Stamp::of(&info));
        let (values, complete) = usable_values(env_file::read(&path)?);
        if values.is_empty() {
            return Err(Failure::new("the file has no value that can be imported"));
        }
        // Names with the length of their value, to recognise them in the listing.
        let names: BTreeMap<String, usize> = values
            .iter()
            .map(|value| (value.name.clone(), value.value.expose().chars().count()))
            .collect();

        let what = format!("import of {} keys into {}, {stage}", names.len(), escape(&name));
        let mut waiting = Waiting::new(what);
        let offer =
            OfferImport { project: reference, name: name.clone(), stage: stage.clone(), values };
        let mut reply = client.call(offer).await?;
        let result = loop {
            match reply {
                ImportReply::Stored(result) => break result,
                ImportReply::Waiting(held) => {
                    waiting.pause(held.reason).await;
                    reply = client.call(ImportWait { ticket: held.ticket }).await.map_err(lost)?;
                }
            }
        };

        // Read back at once: it is what `--clean` later compares the vault with.
        let project = Some(ProjectRef::Id(result.project.clone()));
        let listed: Option<Vec<MaskedKey>> =
            list(&mut client, project, Some(stage.clone())).await.ok().map(|listing| {
                let keys = listing.into_iter().flat_map(|project| project.keys);
                keys.filter(|key| key.stage == stage).collect()
            });

        Ok((result, names, listed, complete.then_some(stamp).flatten()))
    })?;

    let EnvImportResult { project, added, changed, unchanged } = result;
    say(&format!("Stored: {added} added, {changed} changed, {unchanged} unchanged."));
    check_project_id(&project)?;

    let target = match &place.file {
        Some(file) => file.path.clone(),
        None => place.root.as_ref().unwrap_or(&place.folder).join(FILE_NAME),
    };
    // Only names that the vault holds. Without a listing, the agent's answer is all there is.
    let stored: BTreeSet<String> = names
        .keys()
        .filter(|name| listed.as_ref().is_none_or(|keys| keys.iter().any(|key| &key.name == *name)))
        .cloned()
        .collect();
    project::add_keys(&target, &project, &stage, &stored)?;
    say(&format!("Listed the key names in {}.", shown(&target)));

    // A file that was not imported as a whole is never offered for deletion.
    match complete {
        Some(stamp) => {
            let keys = proofs(&names, listed.as_deref().unwrap_or_default());
            let provable = !keys.is_empty();
            if !provable {
                note(
                    "ssp: the vault could not be checked after the import, so --clean will not \
                     delete the file",
                );
            }
            let record = state::Imported {
                path: path.clone(),
                project,
                stage: stage.clone(),
                stamp,
                run_ok: false,
                keys,
            };
            if state::record_import(record).is_err() {
                note("ssp: the import could not be recorded, so --clean will not delete the file");
            } else if args.delete && provable {
                say(&format!(
                    "You can delete {} now. To do it after a check, run your program once with \
                     `ssp run --stage {stage} -- <command>`, then `ssp import --clean`.",
                    shown(&path)
                ));
            }
        }
        None => {
            note("ssp: parts of the file were left out, so keep it until you have dealt with them")
        }
    }

    Ok(0)
}

/// The record of every imported key, or nothing when the listing does not show them all.
fn proofs(names: &BTreeMap<String, usize>, listed: &[MaskedKey]) -> Vec<state::Proof> {
    let proofs: Option<Vec<_>> = names
        .iter()
        .map(|(name, length)| {
            listed
                .iter()
                .find(|key| &key.name == name && usize::try_from(key.length) == Ok(*length))
                .map(state::Proof::of)
        })
        .collect();

    proofs.unwrap_or_default()
}

fn reference(place: &Place, asked: Option<String>) -> Result<ProjectRef, Failure> {
    match (&place.file, asked) {
        (Some(file), Some(asked)) if file.project != asked => Err(Failure::new(format!(
            "{} names the project {}, not {asked}",
            shown(&file.path),
            file.project
        ))),
        (None, Some(asked)) => Ok(ProjectRef::Id(asked)),
        _ => place.reference().map_err(|_| {
            Failure::new("there is no .ssp.toml or origin remote here, so give --project")
        }),
    }
}

/// The values that can be stored, and whether that is everything the file holds. A name that
/// appears twice keeps its last value.
fn usable_values(parsed: ssp_core::dotenv::Parsed) -> (Vec<NamedValue>, bool) {
    let mut complete = parsed.skipped_lines.is_empty();
    if !complete {
        let lines: Vec<String> = parsed.skipped_lines.iter().map(u32::to_string).collect();
        note(&format!("ssp: lines that could not be read: {}", clip(&lines.join(", "), 200)));
    }

    let mut values = BTreeMap::new();
    for (name, value) in parsed.values {
        match check_key_name(&name).and_then(|()| check_value(&value)) {
            Ok(()) => {
                values.insert(name, value);
            }
            Err(error) => {
                // A broken line can put part of a value where the name belongs.
                let plain = name.len() <= 40
                    && name.bytes().all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c));
                note(&if plain {
                    format!("ssp: skipped {name}: {}", escape(&error.to_string()))
                } else {
                    "ssp: skipped a line whose name cannot be used".to_owned()
                });
                complete = false;
            }
        }
    }
    let values = values.into_iter().map(|(name, value)| NamedValue { name, value }).collect();

    (values, complete)
}
