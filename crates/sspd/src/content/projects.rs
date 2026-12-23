//! Projects and their stages.

use super::{EnvData, Handled, NewActivity, ProjectRun, conflict, count, keys};
use crate::{clock, open::OpenVault};
use ssp_core::{
    Id,
    format::Namespace,
    model::{EnvRecord, Project, Stage, env::is_production},
};
use ssp_proto::{ProtoError, Response, types::*};
use std::collections::BTreeSet;

/// How many recent runs a project shows.
const MAX_RUNS: usize = 20;

/// Finds a project by its id or by the URL of its `origin` remote.
pub fn find_project(
    open: &OpenVault,
    reference: &ProjectRef,
) -> Result<Option<(Id, Project)>, ProtoError> {
    let data = EnvData::of(open)?;
    let mut matches = data.projects.into_iter().filter(|(_, project)| match reference {
        ProjectRef::Id(id) => project.id == *id,
        ProjectRef::Origin(origin) => !origin.is_empty() && project.origin.as_ref() == Some(origin),
    });
    let found = matches.next();
    // Picking one of two would hand out the values of a project the caller may not mean.
    if matches.next().is_some() {
        return Err(conflict("more than one project matches"));
    }

    Ok(found)
}

pub(super) fn list(open: &OpenVault) -> Result<Vec<ProjectSummary>, ProtoError> {
    let data = EnvData::of(open)?;
    let mut list: Vec<_> =
        data.projects.iter().map(|(_, project)| summary(project, &data)).collect();
    list.sort_by_cached_key(|project| (project.name.to_lowercase(), project.id.clone()));

    Ok(list)
}

pub(super) fn detail(
    open: &OpenVault,
    id: &str,
    runs: &[ProjectRun],
) -> Result<ProjectDetail, ProtoError> {
    let data = EnvData::of(open)?;
    let (_, project) = data.project(id)?;
    let keys = keys::masked_list(open.env(), project, data.secrets_of(id), None)?;

    let mut recent: Vec<_> =
        runs.iter().filter(|run| run.project == id).map(|run| run.run.clone()).collect();
    recent.sort_by_key(|run| std::cmp::Reverse(run.at));
    recent.truncate(MAX_RUNS);

    let ProjectSummary { id, name, origin, stages, created_at } = summary(project, &data);
    Ok(ProjectDetail { id, name, origin, stages, keys, runs: recent, created_at })
}

pub(super) fn add(open: &mut OpenVault, args: AddProject) -> Result<Handled, ProtoError> {
    let data = EnvData::of(open)?;
    if data.project(&args.id).is_ok() {
        return Err(conflict("a project with this id exists"));
    }
    let origin = args.origin.filter(|origin| !origin.is_empty());
    check_origin_free(&data, &args.id, origin.as_deref())?;

    let project = Project {
        id: args.id,
        name: args.name,
        stages: args.stages.into_iter().map(Stage::new).collect(),
        origin,
        created_at: clock::wall_ms(),
    };
    put_new(open, &project)?;

    let reply = summary(&project, &data);
    Ok(Handled::logged(Response::AddProject(reply), changed(&project, BTreeSet::new())))
}

pub(super) fn update(open: &mut OpenVault, args: UpdateProject) -> Result<Handled, ProtoError> {
    let data = EnvData::of(open)?;
    let (record, previous) = data.project(&args.id)?;
    let origin = args.origin.filter(|origin| !origin.is_empty());
    check_origin_free(&data, &args.id, origin.as_deref())?;

    let mut stages = args.stages;
    for stage in &mut stages {
        stage.protected |= is_production(&stage.name);
    }
    let project = Project {
        id: previous.id.clone(),
        name: args.name,
        stages,
        origin,
        created_at: previous.created_at,
    };

    let dropped = |stage: &str| project.stage(stage).is_none();
    let secrets: Vec<_> =
        data.secrets_of(&project.id).filter(|(_, secret)| dropped(&secret.stage)).collect();
    // A rule of a stage that is now protected goes too, so it cannot come back to life when the
    // protection is lowered again.
    let rules: Vec<_> = data
        .rules
        .iter()
        .filter(|(_, rule)| rule.project == project.id)
        .filter(|(_, rule)| project.stage(&rule.stage).is_none_or(|stage| stage.protected))
        .collect();
    let gone = secrets.iter().map(|(id, _)| *id).chain(rules.iter().map(|(id, _)| *id));
    let names = secrets.iter().map(|(_, secret)| secret.name.clone()).collect();

    open.change(|draft| {
        for id in gone {
            draft.vault.remove(Namespace::Env, id)?;
        }
        draft.vault.put_env(draft.env, *record, &EnvRecord::Project(project.clone()))?;
        Ok::<_, ProtoError>(())
    })?;

    Ok(Handled::logged(Response::UpdateProject(Done {}), changed(&project, names)))
}

pub(super) fn delete(open: &mut OpenVault, id: &str) -> Result<Handled, ProtoError> {
    let data = EnvData::of(open)?;
    let (record, project) = data.project(id)?;
    let secrets: Vec<_> = data.secrets_of(id).collect();
    let rules = data.rules.iter().filter(|(_, rule)| rule.project == id);
    let gone: Vec<Id> = secrets
        .iter()
        .map(|(id, _)| *id)
        .chain(rules.map(|(id, _)| *id))
        .chain([*record])
        .collect();
    let names = secrets.iter().map(|(_, secret)| secret.name.clone()).collect();

    open.change(|draft| {
        for id in gone {
            draft.vault.remove(Namespace::Env, id)?;
        }
        Ok::<_, ProtoError>(())
    })?;

    Ok(Handled::logged(Response::DeleteProject(Done {}), changed(project, names)))
}

fn put_new(open: &mut OpenVault, project: &Project) -> Result<(), ProtoError> {
    let id = Id::random()?;
    let record = EnvRecord::Project(project.clone());

    open.change(|draft| Ok(draft.vault.put_env(draft.env, id, &record)?))
}

/// One repository belongs to one project, or finding a project by its origin would be a guess.
fn check_origin_free(data: &EnvData, id: &str, origin: Option<&str>) -> Result<(), ProtoError> {
    if origin.is_some_and(|origin| origin_taken(data, id, origin)) {
        return Err(conflict("another project has this origin"));
    }

    Ok(())
}

pub(super) fn origin_taken(data: &EnvData, id: &str, origin: &str) -> bool {
    data.projects.iter().any(|(_, other)| other.id != id && other.origin.as_deref() == Some(origin))
}

fn summary(project: &Project, data: &EnvData) -> ProjectSummary {
    let stages = project.stages.iter().map(|stage| {
        let keys = data.secrets_of(&project.id).filter(|(_, secret)| secret.stage == stage.name);
        StageSummary {
            name: stage.name.clone(),
            protected: stage.protected,
            keys: count(keys.count()),
        }
    });

    ProjectSummary {
        id: project.id.clone(),
        name: project.name.clone(),
        origin: project.origin.clone(),
        stages: stages.collect(),
        created_at: project.created_at,
    }
}

fn changed(project: &Project, keys: BTreeSet<String>) -> NewActivity {
    NewActivity {
        project: Some(project.id.clone()),
        keys,
        detail: Some(project.name.clone()),
        ..NewActivity::new(ActivityEvent::ProjectChanged)
    }
}
