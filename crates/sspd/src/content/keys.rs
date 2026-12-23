//! The env values of a project.

use super::{EnvData, Handled, NewActivity, conflict, count, find_project, not_found};
use crate::{clock, open::OpenVault};
use ssp_core::{
    Id,
    format::Namespace,
    model::{EnvRecord, EnvSecret, Project},
    prefix::known_prefix,
    vault::EnvKeys,
};
use ssp_proto::{ProtoError, Response, types::*};
use std::collections::BTreeSet;

/// Projects with their keys, masked. A project or stage that is asked for by name and does not
/// exist is [`ssp_proto::ErrorCode::NotFound`].
pub fn list_keys(open: &OpenVault, args: ListKeys) -> Result<Vec<KeyListing>, ProtoError> {
    let wanted = match &args.project {
        Some(reference) => {
            let found = find_project(open, reference)?;
            Some(found.ok_or_else(|| not_found("there is no such project"))?.1.id)
        }
        None => None,
    };
    let data = EnvData::of(open)?;
    let stage = args.stage.as_deref();
    if let (Some(project), Some(stage)) = (&wanted, stage) {
        data.stage_of(project, stage)?;
    }

    let mut listings = Vec::new();
    for (_, project) in &data.projects {
        if wanted.as_ref().is_some_and(|id| *id != project.id) {
            continue;
        }
        let keys = masked_list(open.env(), project, data.secrets_of(&project.id), stage)?;
        listings.push(KeyListing {
            id: project.id.clone(),
            name: project.name.clone(),
            stages: project.stages.clone(),
            keys,
        });
    }
    listings.sort_by_cached_key(|listing| (listing.name.to_lowercase(), listing.id.clone()));

    Ok(listings)
}

/// The values of one stage, sorted by name. This is what a run is given, so the caller must have
/// checked that it is approved.
pub fn stage_values(
    open: &OpenVault,
    project_id: &str,
    stage: &str,
) -> Result<Vec<(Id, EnvSecret)>, ProtoError> {
    let data = EnvData::of(open)?;
    data.stage_of(project_id, stage)?;

    let mut values: Vec<_> = data
        .secrets
        .into_iter()
        .filter(|(_, secret)| secret.project == project_id && secret.stage == stage)
        .collect();
    values.sort_by(|(_, a), (_, b)| a.name.cmp(&b.name));

    Ok(values)
}

/// The keys of a project, in the order of its stages and then by name.
pub(super) fn masked_list<'a>(
    env: &EnvKeys,
    project: &Project,
    secrets: impl Iterator<Item = &'a (Id, EnvSecret)>,
    stage: Option<&str>,
) -> Result<Vec<MaskedKey>, ProtoError> {
    let mut chosen: Vec<_> =
        secrets.filter(|(_, secret)| stage.is_none_or(|stage| secret.stage == stage)).collect();
    chosen.sort_by_cached_key(|(_, secret)| {
        let order = project.stages.iter().position(|stage| stage.name == secret.stage);
        (order.unwrap_or(usize::MAX), secret.name.clone())
    });

    chosen.into_iter().map(|(id, secret)| masked(env, *id, secret)).collect()
}

fn masked(env: &EnvKeys, id: Id, secret: &EnvSecret) -> Result<MaskedKey, ProtoError> {
    Ok(MaskedKey {
        id,
        stage: secret.stage.clone(),
        name: secret.name.clone(),
        prefix: known_prefix(&secret.value).map(str::to_owned),
        length: count(secret.value.chars()),
        fingerprint: env.fingerprint(&secret.value)?,
        note: secret.note.clone(),
        created_at: secret.created_at,
        rotated_at: secret.rotated_at,
        updated_at: secret.updated_at,
    })
}

pub(super) fn save(open: &mut OpenVault, args: SaveKey) -> Result<Handled, ProtoError> {
    let data = EnvData::of(open)?;
    data.stage_of(&args.project, &args.stage)?;
    let previous = data
        .secrets_of(&args.project)
        .find(|(_, secret)| secret.stage == args.stage && secret.name == args.name);
    if args.create && previous.is_some() {
        return Err(conflict("the key exists already"));
    }

    let now = clock::wall_ms();
    let (id, secret, event) = match (previous, args.value) {
        (Some((id, old)), value) => {
            let mut secret = old.clone();
            let rotated = value.as_ref().is_some_and(|value| *value != old.value);
            if let Some(value) = value.filter(|_| rotated) {
                secret.value = value;
                secret.rotated_at = now;
            }
            secret.note = args.note;
            if !rotated && secret.note == old.note {
                return Ok(Handled::quiet(Response::SaveKey(Done {})));
            }
            secret.updated_at = now;
            (*id, secret, rotated.then_some(ActivityEvent::KeyRotated))
        }
        (None, Some(value)) => {
            let secret = EnvSecret {
                project: args.project,
                stage: args.stage,
                name: args.name,
                value,
                note: args.note,
                created_at: now,
                rotated_at: now,
                updated_at: now,
            };
            (Id::random()?, secret, Some(ActivityEvent::KeyAdded))
        }
        (None, None) => return Err(not_found("there is no such key")),
    };

    let activity = event.map(|event| about(event, &secret));
    let record = EnvRecord::Secret(secret);
    open.change(|draft| Ok::<_, ProtoError>(draft.vault.put_env(draft.env, id, &record)?))?;

    Ok(Handled { response: Response::SaveKey(Done {}), activity })
}

pub(super) fn delete(open: &mut OpenVault, id: Id) -> Result<Handled, ProtoError> {
    let secret = secret(open, id)?;
    open.change(|draft| Ok::<_, ProtoError>(draft.vault.remove(Namespace::Env, id)?))?;

    let activity = about(ActivityEvent::KeyDeleted, &secret);
    Ok(Handled::logged(Response::DeleteKey(Done {}), activity))
}

pub(super) fn reveal(open: &OpenVault, id: Id) -> Result<Handled, ProtoError> {
    let secret = secret(open, id)?;
    let activity = about(ActivityEvent::Revealed, &secret);

    Ok(Handled::logged(Response::RevealKey(Revealed { value: secret.value }), activity))
}

/// The env value with this id. Other env records, such as projects, are not keys.
fn secret(open: &OpenVault, id: Id) -> Result<EnvSecret, ProtoError> {
    match open.vault().env_record(open.env(), id) {
        Ok(EnvRecord::Secret(secret)) => Ok(secret),
        Ok(_) | Err(ssp_core::Error::NotFound) => Err(not_found("there is no such key")),
        Err(error) => Err(error.into()),
    }
}

fn about(event: ActivityEvent, secret: &EnvSecret) -> NewActivity {
    NewActivity {
        project: Some(secret.project.clone()),
        stage: Some(secret.stage.clone()),
        keys: BTreeSet::from([secret.name.clone()]),
        ..NewActivity::new(event)
    }
}
