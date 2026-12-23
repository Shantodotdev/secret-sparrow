//! Reads and changes what the vault holds: projects, env values and personal items.
//!
//! The server checks rights and proofs before it calls in here. Every change goes through
//! [`OpenVault::change`], and no answer holds a value unless the request asked to reveal one.

mod env_import;
mod items;
mod keys;
mod projects;
mod report;
mod transfer;

#[cfg(test)]
mod tests;

pub use env_import::{compare_values, store_values};
pub use keys::{list_keys, stage_values};
pub use projects::find_project;
pub use report::{generate, strength};

use crate::open::OpenVault;
use ssp_core::{
    Id,
    format::Namespace,
    model::{EnvRecord, EnvSecret, Project, Rule},
    vault::{EnvKeys, Vault},
};
use ssp_proto::{ErrorCode, ProtoError, Request, Response, types::*};
use std::collections::BTreeSet;

/// Something to add to the activity log. It holds names only, never a value.
#[derive(Debug)]
pub struct NewActivity {
    /// What happened.
    pub event: ActivityEvent,
    /// Id of the project it concerns.
    pub project: Option<String>,
    /// Name of the stage it concerns.
    pub stage: Option<String>,
    /// Names of the keys involved.
    pub keys: BTreeSet<String>,
    /// The name of what changed.
    pub detail: Option<String>,
}

impl NewActivity {
    fn new(event: ActivityEvent) -> Self {
        Self { event, project: None, stage: None, keys: BTreeSet::new(), detail: None }
    }
}

/// The answer to a request, and what to log about it.
#[derive(Debug)]
pub struct Handled {
    /// The answer.
    pub response: Response,
    /// The log entry, when the request is worth one.
    pub activity: Option<NewActivity>,
}

impl Handled {
    fn quiet(response: Response) -> Self {
        Self { response, activity: None }
    }

    fn logged(response: Response, activity: NewActivity) -> Self {
        Self { response, activity: Some(activity) }
    }
}

/// A run that was given values, with the project it was for.
#[derive(Clone, Debug)]
pub struct ProjectRun {
    /// Id of the project.
    pub project: String,
    /// The run.
    pub run: RunRecord,
}

/// The numbers on the home screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counts {
    /// Number of projects.
    pub projects: u32,
    /// Number of env values.
    pub env_keys: u32,
    /// Number of personal items.
    pub items: u32,
    /// Items with a weak password. None while personal items are locked.
    pub weak: Option<u32>,
    /// Items that share a password with another. None while personal items are locked.
    pub reused: Option<u32>,
}

/// Counts what the vault holds. Works while personal items are locked.
pub fn counts(open: &OpenVault) -> Result<Counts, ProtoError> {
    let data = EnvData::of(open)?;
    let (weak, reused) = match open.personal() {
        Ok(_) => {
            let (weak, reused) = password_counts(open)?;
            (Some(weak), Some(reused))
        }
        Err(_) => (None, None),
    };

    Ok(Counts {
        projects: count(data.projects.len()),
        env_keys: count(data.secrets.len()),
        items: count(open.vault().count(Namespace::Personal)),
        weak,
        reused,
    })
}

/// How many items have a weak password, and how many share one.
fn password_counts(open: &OpenVault) -> Result<(u32, u32), ProtoError> {
    let report = report::build(open)?;
    let shared: BTreeSet<Id> = report.reused.iter().flatten().map(|item| item.id).collect();

    Ok((count(report.weak.len()), count(shared.len())))
}

/// Answers a request about the vault's content.
///
/// Fails with [`ErrorCode::BadRequest`] for a request that is not about content, and with
/// [`ErrorCode::PersonalLocked`] for a personal request while that half is locked.
pub fn handle(
    request: Request,
    open: &mut OpenVault,
    runs: &[ProjectRun],
) -> Result<Handled, ProtoError> {
    match request {
        Request::Projects(_) => Ok(Handled::quiet(Response::Projects(projects::list(open)?))),
        Request::Project(args) => {
            Ok(Handled::quiet(Response::Project(projects::detail(open, &args.id, runs)?)))
        }
        Request::AddProject(args) => projects::add(open, args),
        Request::UpdateProject(args) => projects::update(open, args),
        Request::DeleteProject(args) => projects::delete(open, &args.id),
        Request::SaveKey(args) => keys::save(open, args),
        Request::DeleteKey(args) => keys::delete(open, args.id),
        Request::RevealKey(args) => keys::reveal(open, args.id),
        Request::PreviewEnvImport(args) => env_import::preview(open, &args),
        Request::ImportEnv(args) => env_import::import(open, &args),

        Request::Items(_) => items::list(open),
        Request::Item(args) => items::detail(open, args.id),
        Request::SaveItem(args) => items::save(open, args),
        Request::DeleteItem(args) => items::delete(open, args.id),
        Request::SetFavorite(args) => items::set_favorite(open, args.id, args.favorite),
        Request::RevealField(args) => items::reveal_field(open, args.id, &args.field),
        Request::RevealPast(args) => items::reveal_past(open, args.id, args.index),
        Request::OneTimeCode(args) => items::one_time_code(open, args.id, &args.field),
        Request::Report(_) => report::report(open),

        Request::PreviewItemImport(args) => transfer::preview(open, &args.path),
        Request::ImportItems(args) => transfer::import(open, &args),
        Request::Export(args) => transfer::export(open, &args),

        _ => Err(ProtoError::new(ErrorCode::BadRequest, "this request is not about the content")),
    }
}

/// The env records, sorted out by type.
struct EnvData {
    projects: Vec<(Id, Project)>,
    secrets: Vec<(Id, EnvSecret)>,
    rules: Vec<(Id, Rule)>,
}

impl EnvData {
    fn of(open: &OpenVault) -> Result<Self, ProtoError> {
        Self::load(open.vault(), open.env())
    }

    fn load(vault: &Vault, keys: &EnvKeys) -> Result<Self, ProtoError> {
        let mut data = Self { projects: Vec::new(), secrets: Vec::new(), rules: Vec::new() };
        for (id, record) in vault.env_records(keys)? {
            match record {
                EnvRecord::Project(project) => data.projects.push((id, project)),
                EnvRecord::Secret(secret) => data.secrets.push((id, secret)),
                EnvRecord::Rule(rule) => data.rules.push((id, rule)),
                EnvRecord::Settings(_) => {}
            }
        }

        Ok(data)
    }

    fn project(&self, id: &str) -> Result<&(Id, Project), ProtoError> {
        self.projects
            .iter()
            .find(|(_, project)| project.id == id)
            .ok_or_else(|| not_found("there is no such project"))
    }

    /// The project, after checking that it has this stage.
    fn stage_of(&self, project: &str, stage: &str) -> Result<&(Id, Project), ProtoError> {
        let found = self.project(project)?;
        if found.1.stage(stage).is_none() {
            return Err(not_found("the project has no such stage"));
        }

        Ok(found)
    }

    fn secrets_of<'a>(&'a self, project: &'a str) -> impl Iterator<Item = &'a (Id, EnvSecret)> {
        self.secrets.iter().filter(move |(_, secret)| secret.project == project)
    }
}

fn not_found(message: &str) -> ProtoError {
    ProtoError::new(ErrorCode::NotFound, message)
}

fn conflict(message: &str) -> ProtoError {
    ProtoError::new(ErrorCode::Conflict, message)
}

fn invalid(message: impl Into<String>) -> ProtoError {
    ProtoError::new(ErrorCode::Invalid, message)
}

/// A length as the protocol carries it.
fn count(length: usize) -> u32 {
    u32::try_from(length).unwrap_or(u32::MAX)
}
