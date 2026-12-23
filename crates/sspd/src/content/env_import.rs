//! Storing many env values at once: from an env file in the app, or offered by `ssp import`.

use super::{EnvData, Handled, NewActivity, count, invalid, projects};
use crate::{clock, open::OpenVault};
use ssp_core::{
    Id, SecretText, dotenv,
    files::read_limited,
    model::{
        EnvRecord, EnvSecret, Project, Stage,
        env::{check_key_name, check_project_id, check_stage, check_value},
    },
};
use ssp_proto::{ErrorCode, ProtoError, Response, types::*};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

/// The largest env file or pasted text, in bytes.
const MAX_SOURCE_LEN: u64 = 1 << 20;

/// Values by key name. A name that is given twice keeps its last value, as in an env file.
type Values<'a> = BTreeMap<&'a str, &'a SecretText>;

/// What storing a set of values changes.
#[derive(Default)]
struct Plan<'a> {
    added: Vec<(&'a str, &'a SecretText)>,
    changed: Vec<(&'a str, &'a SecretText, Id, &'a EnvSecret)>,
    unchanged: u32,
}

impl Plan<'_> {
    fn names(&self) -> (BTreeSet<String>, BTreeSet<String>) {
        let added = self.added.iter().map(|(name, _)| (*name).to_owned()).collect();
        let changed = self.changed.iter().map(|(name, ..)| (*name).to_owned()).collect();

        (added, changed)
    }
}

/// Stores values that the user approved. Adds the project and the stage when they are missing.
///
/// Nothing is stored when any name or value is refused. An `origin` that another project has is
/// not saved.
pub fn store_values(
    open: &mut OpenVault,
    project_id: &str,
    project_name: &str,
    origin: Option<&str>,
    stage: &str,
    values: &[NamedValue],
) -> Result<EnvImportResult, ProtoError> {
    let data = EnvData::of(open)?;
    let values = by_name(values);

    let (record, project) = match data.project(project_id) {
        Ok((record, project)) => {
            let missing = project.stage(stage).is_none();
            let mut project = project.clone();
            if missing {
                project.stages.push(Stage::new(stage));
            }
            (*record, missing.then_some(project))
        }
        Err(_) => {
            let origin = origin
                .filter(|origin| !origin.is_empty())
                .filter(|origin| !projects::origin_taken(&data, project_id, origin));
            let project = Project {
                id: project_id.to_owned(),
                name: project_name.to_owned(),
                stages: vec![Stage::new(stage)],
                origin: origin.map(str::to_owned),
                created_at: clock::wall_ms(),
            };
            (Id::random()?, Some(project))
        }
    };

    write(open, &data, project_id, stage, &values, project.map(|project| (record, project)))
}

/// What [`store_values`] would change, for the approval dialog.
///
/// Fails for names and values that could not be stored, so the user is not asked to allow them.
pub fn compare_values(
    open: &OpenVault,
    project_id: &str,
    stage: &str,
    values: &[NamedValue],
) -> Result<ImportApproval, ProtoError> {
    check_project_id(project_id)?;
    check_stage(stage)?;
    let values = by_name(values);
    for (name, value) in &values {
        check_key_name(name)?;
        check_value(value)?;
    }

    let data = EnvData::of(open)?;
    let plan = plan(&data, project_id, stage, &values);
    let (added, changed) = plan.names();

    Ok(ImportApproval {
        added,
        changed,
        unchanged: plan.unchanged,
        new_project: data.project(project_id).is_err(),
        origin: None,
        program: None,
    })
}

pub(super) fn preview(open: &OpenVault, args: &PreviewEnvImport) -> Result<Handled, ProtoError> {
    let data = EnvData::of(open)?;
    data.stage_of(&args.project, &args.stage)?;
    let parsed = dotenv::parse(&read_source(&args.source)?)?;
    let values: Values<'_> =
        parsed.values.iter().map(|(name, value)| (name.as_str(), value)).collect();

    let mut keys = Vec::new();
    let mut seen = BTreeSet::new();
    for (name, _) in &parsed.values {
        let Some(value) = values.get(name.as_str()).filter(|_| seen.insert(name)) else {
            continue;
        };
        let current = find(&data, &args.project, &args.stage, name).map(|(_, secret)| secret);
        let problem = check_key_name(name).and_then(|()| check_value(value)).err();
        keys.push(EnvImportKey {
            name: name.clone(),
            change: match current {
                None => EnvChange::Added,
                Some(secret) if secret.value == **value => EnvChange::Unchanged,
                Some(_) => EnvChange::Changed,
            },
            length: count(value.chars()),
            fingerprint: open.env().fingerprint(value)?,
            current_fingerprint: match current {
                Some(secret) => open.env().fingerprint(&secret.value)?,
                None => None,
            },
            problem: problem.map(|error| error.to_string()),
        });
    }

    let preview = EnvImportPreview { keys, skipped_lines: parsed.skipped_lines };
    Ok(Handled::quiet(Response::PreviewEnvImport(preview)))
}

pub(super) fn import(open: &mut OpenVault, args: &ImportEnv) -> Result<Handled, ProtoError> {
    let data = EnvData::of(open)?;
    data.stage_of(&args.project, &args.stage)?;
    let parsed = dotenv::parse(&read_source(&args.source)?)?;
    let values: Values<'_> = parsed
        .values
        .iter()
        .filter(|(name, _)| args.keys.contains(name))
        .map(|(name, value)| (name.as_str(), value))
        .collect();
    // The file may have changed since the preview.
    if values.len() != args.keys.len() {
        return Err(invalid("a chosen key is not in the file"));
    }

    let (added, changed) = plan(&data, &args.project, &args.stage, &values).names();
    let result = write(open, &data, &args.project, &args.stage, &values, None)?;

    let activity = NewActivity {
        project: Some(args.project.clone()),
        stage: Some(args.stage.clone()),
        keys: added.into_iter().chain(changed).collect(),
        ..NewActivity::new(ActivityEvent::Imported)
    };
    Ok(Handled::logged(Response::ImportEnv(result), activity))
}

/// Writes the values, and the project when it changes, in one step.
fn write(
    open: &mut OpenVault,
    data: &EnvData,
    project_id: &str,
    stage: &str,
    values: &Values<'_>,
    project: Option<(Id, Project)>,
) -> Result<EnvImportResult, ProtoError> {
    let plan = plan(data, project_id, stage, values);
    let result = EnvImportResult {
        project: project_id.to_owned(),
        added: count(plan.added.len()),
        changed: count(plan.changed.len()),
        unchanged: plan.unchanged,
    };
    if project.is_none() && plan.added.is_empty() && plan.changed.is_empty() {
        return Ok(result);
    }

    let now = clock::wall_ms();
    let mut records = Vec::new();
    if let Some((id, project)) = project {
        records.push((id, EnvRecord::Project(project)));
    }
    for (name, value) in plan.added {
        let secret = EnvSecret {
            project: project_id.to_owned(),
            stage: stage.to_owned(),
            name: name.to_owned(),
            value: value.clone(),
            note: String::new(),
            created_at: now,
            rotated_at: now,
            updated_at: now,
        };
        records.push((Id::random()?, EnvRecord::Secret(secret)));
    }
    for (_, value, id, old) in plan.changed {
        let secret =
            EnvSecret { value: value.clone(), rotated_at: now, updated_at: now, ..old.clone() };
        records.push((id, EnvRecord::Secret(secret)));
    }

    open.change(|draft| {
        for (id, record) in &records {
            draft.vault.put_env(draft.env, *id, record)?;
        }
        Ok::<_, ProtoError>(())
    })?;

    Ok(result)
}

fn plan<'a>(data: &'a EnvData, project: &str, stage: &str, values: &Values<'a>) -> Plan<'a> {
    let mut plan = Plan::default();
    for (&name, &value) in values {
        match find(data, project, stage, name) {
            None => plan.added.push((name, value)),
            Some((_, secret)) if secret.value == *value => plan.unchanged += 1,
            Some((id, secret)) => plan.changed.push((name, value, *id, secret)),
        }
    }

    plan
}

fn find<'a>(
    data: &'a EnvData,
    project: &str,
    stage: &str,
    name: &str,
) -> Option<&'a (Id, EnvSecret)> {
    data.secrets.iter().find(|(_, secret)| {
        secret.project == project && secret.stage == stage && secret.name == name
    })
}

fn by_name(values: &[NamedValue]) -> Values<'_> {
    values.iter().map(|named| (named.name.as_str(), &named.value)).collect()
}

fn read_source(source: &EnvSource) -> Result<SecretText, ProtoError> {
    match source {
        EnvSource::Text(text) if text.expose().len() as u64 > MAX_SOURCE_LEN => {
            Err(invalid("the text is larger than 1 MiB"))
        }
        EnvSource::Text(text) => Ok(text.clone()),
        EnvSource::File(path) => {
            let data = read_limited(absolute(path)?, MAX_SOURCE_LEN)?;
            std::str::from_utf8(&data)
                .map(SecretText::from)
                .map_err(|_| invalid("the file is not text"))
        }
    }
}

/// A path from a client. The agent's own folder means nothing to the user, so it must be absolute.
pub(super) fn absolute(path: &str) -> Result<&Path, ProtoError> {
    let path = Path::new(path);
    if !path.is_absolute() {
        return Err(ProtoError::new(ErrorCode::Invalid, "the path must be absolute"));
    }

    Ok(path)
}
