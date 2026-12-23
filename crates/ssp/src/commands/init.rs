//! `ssp init`: writes `.ssp.toml`.

use super::{here, list};
use crate::{
    agent,
    output::{Failure, note, say},
    project::{self, FILE_NAME, Place, shown},
};
use ssp_core::model::env::{check_key_name, check_project_id, check_stage};
use ssp_proto::{types::KeyListing, types::ProjectRef};
use std::collections::{BTreeMap, BTreeSet};

pub fn init(project: Option<String>, stages: Vec<String>) -> Result<u8, Failure> {
    project.as_deref().map_or(Ok(()), check_project_id)?;
    stages.iter().try_for_each(|stage| check_stage(stage))?;

    let place = here()?;
    if let Some(file) = &place.file {
        return Err(Failure::new(format!("{} is there already", shown(&file.path))));
    }
    let path = place.root.as_ref().unwrap_or(&place.folder).join(FILE_NAME);

    let reference = match &project {
        Some(id) => Some(ProjectRef::Id(id.clone())),
        None => place.origin().map(ProjectRef::Origin),
    };
    let known = reference.and_then(vault_project);

    let id = project
        .or_else(|| known.as_ref().map(|known| known.id.clone()))
        .or_else(|| default_id(&place))
        .ok_or_else(|| Failure::new("give the project an id with --project"))?;
    check_project_id(&id)?;

    let mut names: Vec<String> = stages;
    if names.is_empty() {
        let stored = known.iter().flat_map(|known| &known.stages);
        names = stored.map(|stage| stage.name.clone()).collect();
    }
    if names.is_empty() {
        names.push("dev".to_owned());
    }
    let stages: BTreeMap<String, BTreeSet<String>> = names
        .iter()
        .filter(|stage| check_stage(stage).is_ok())
        .cloned()
        .map(|stage| {
            let keys = known
                .iter()
                .flat_map(|known| &known.keys)
                .filter(|key| key.stage == stage && check_key_name(&key.name).is_ok())
                .map(|key| key.name.clone())
                .collect();
            (stage, keys)
        })
        .collect();

    project::create(&path, &id, &names, &stages)?;
    say(&format!("Wrote {}. Commit it with the repository.", shown(&path)));

    Ok(0)
}

/// The project as the vault knows it. The file can be written without the agent.
fn vault_project(reference: ProjectRef) -> Option<KeyListing> {
    let listing = agent::block_on(async {
        let mut client = agent::connect().await?;
        list(&mut client, Some(reference), None).await
    });

    match listing {
        Ok(listing) => listing.into_iter().next(),
        Err(failure) => {
            note(&format!("ssp: the vault's key names are left out: {}", failure.message));
            None
        }
    }
}

/// An id from the origin's repository name, else from the folder's name.
pub fn default_id(place: &Place) -> Option<String> {
    let folder = place.root.as_ref().unwrap_or(&place.folder);

    place
        .origin()
        .and_then(|origin| origin.rsplit('/').next().and_then(project::slug))
        .or_else(|| folder.file_name().and_then(|name| project::slug(&name.to_string_lossy())))
}
