//! Runs and imports that are held until the vault is unlocked and the user decides.
//!
//! A held request has a ticket, which only its own connection can wait on. Values are read from
//! the vault when they are handed out, never when they are asked for.

use crate::{
    activity::{NewActivity, RunDetail},
    agent::{Agent, Catalog, State, error},
    caller::{CallerFacts, CliCheck},
    clock, content,
    rules::{self, Question, SHORT_RULE_MS, ShortRule},
    session::Connection,
};
use ssp_core::{
    Id, SecretText,
    format::Namespace,
    model::{
        CommandScope, EnvRecord, Project, Rule,
        env::{check_key_name, check_project_id, check_stage, check_value, is_production},
    },
};
use ssp_proto::{ErrorCode, ProtoError, types::*};
use std::collections::BTreeSet;

const MAX_WAITING: usize = 16;
const MAX_COMMAND_BYTES: usize = 256 * 1024;
const MAX_VALUES: usize = 2_000;
const MAX_IMPORT_BYTES: usize = 1024 * 1024;
const MAX_ORIGIN_CHARS: usize = 500;
const MAX_NAME_CHARS: usize = 80;
/// How long an outcome waits to be collected after its ticket ran out.
pub(crate) const COLLECT_MS: i64 = 60_000;

/// A held run or import.
pub(crate) struct Ticket {
    id: Id,
    /// The connection that asked.
    owner: u64,
    /// On the boot clock.
    deadline: i64,
    ask: Ask,
    phase: Phase,
}

enum Ask {
    Run(Box<RunAsk>),
    Import(Box<ImportAsk>),
}

/// A run as asked, with what the agent read about the caller.
#[derive(Clone)]
struct RunAsk {
    project: ProjectRef,
    stage: String,
    command: Vec<String>,
    /// Empty means every key of the stage.
    keys: BTreeSet<String>,
    allow_missing: bool,
    unmasked: bool,
    folder: String,
    root: String,
    caller: Caller,
}

struct ImportAsk {
    project: ProjectRef,
    name: String,
    stage: String,
    values: Vec<NamedValue>,
    folder: String,
    caller: Caller,
    /// The program that asks, when it is not the `ssp` of this agent.
    program: Option<String>,
}

enum Phase {
    Unlock,
    Approval(Box<Approval>),
    /// May be collected. The plan is the user's approval, and none when a rule covered it.
    Cleared(Option<Plan>),
    Stored(EnvImportResult),
    Failed(ProtoError),
}

/// Exactly what a run gets.
#[derive(Clone)]
struct Plan {
    project: String,
    stage: String,
    keys: BTreeSet<String>,
    /// Whether the user showed a proof of presence for it.
    proved: bool,
}

/// What the agent makes of a run right now.
enum Verdict {
    Allow(Plan, Id),
    Ask(Box<Approval>),
}

/// Where an offered import goes and what it would change.
#[derive(PartialEq, Eq)]
struct Target {
    project: String,
    name: String,
    origin: Option<String>,
    protected: bool,
    changes: ImportApproval,
}

impl Ticket {
    /// Sends the ticket back to wait for an unlock, when the vault locks.
    pub fn wait_for_unlock(&mut self) {
        if matches!(self.phase, Phase::Approval(_) | Phase::Cleared(_)) {
            self.phase = Phase::Unlock;
        }
    }

    /// Fails the ticket, because the vault it was for is no longer the one of this device.
    pub fn vault_replaced(&mut self, collect_until: i64) {
        if self.is_open() {
            self.phase = Phase::Failed(error(
                ErrorCode::Conflict,
                "the vault was replaced while this was waiting, ask again",
            ));
            self.deadline = collect_until;
        }
    }

    pub const fn is_waiting(&self) -> bool {
        matches!(self.phase, Phase::Unlock | Phase::Approval(_))
    }

    pub const fn wants_unlock(&self) -> bool {
        matches!(self.phase, Phase::Unlock)
    }

    fn is_open(&self) -> bool {
        matches!(self.phase, Phase::Unlock | Phase::Approval(_) | Phase::Cleared(_))
    }

    fn waiting(&self) -> Waiting {
        let reason = if self.wants_unlock() { WaitReason::Unlock } else { WaitReason::Approval };

        Waiting { ticket: self.id, reason }
    }

    fn approval(&self, id: Id) -> Option<&Approval> {
        match &self.phase {
            Phase::Approval(approval) if approval.id == id => Some(approval),
            _ => None,
        }
    }
}

fn invalid(message: &str) -> ProtoError {
    error(ErrorCode::Invalid, message)
}

fn no_such_ticket() -> ProtoError {
    error(ErrorCode::NotFound, "there is no such waiting request")
}

fn check_reference(project: &ProjectRef) -> Result<(), ProtoError> {
    match project {
        ProjectRef::Id(id) => check_project_id(id)?,
        ProjectRef::Origin(origin) => {
            if origin.is_empty()
                || origin.chars().count() > MAX_ORIGIN_CHARS
                || origin.chars().any(char::is_control)
            {
                return Err(invalid("the origin URL is not valid"));
            }
        }
    }

    Ok(())
}

fn check_run(args: &RunEnv) -> Result<(), ProtoError> {
    check_reference(&args.project)?;
    check_stage(&args.stage)?;
    if !args.command.first().is_some_and(|program| program.starts_with('/')) {
        return Err(invalid("the command needs a program with an absolute path"));
    }
    if args.command.iter().map(|word| word.len() + 1).sum::<usize>() > MAX_COMMAND_BYTES {
        return Err(invalid("the command is too long"));
    }
    if args.command.iter().any(|word| word.contains('\0')) {
        return Err(invalid("the command contains a zero byte"));
    }
    if args.keys.len() > MAX_VALUES {
        return Err(invalid("too many keys are asked for"));
    }

    Ok(args.keys.iter().try_for_each(|key| check_key_name(key))?)
}

fn check_offer(args: &OfferImport) -> Result<(), ProtoError> {
    check_reference(&args.project)?;
    check_stage(&args.stage)?;
    let name = &args.name;
    if name.trim().is_empty()
        || name.chars().count() > MAX_NAME_CHARS
        || name.chars().any(char::is_control)
    {
        return Err(invalid("the project name is not valid"));
    }

    let size: usize =
        args.values.iter().map(|value| value.name.len() + value.value.expose().len()).sum();
    if args.values.is_empty() || args.values.len() > MAX_VALUES || size > MAX_IMPORT_BYTES {
        return Err(invalid("an import has 1 to 2000 values of at most 1 MiB together"));
    }
    let mut names = BTreeSet::new();
    for value in &args.values {
        check_key_name(&value.name)?;
        check_value(&value.value)?;
        if !names.insert(&value.name) {
            return Err(invalid("a key is in the import twice"));
        }
    }

    Ok(())
}

fn find_project<'a>(
    catalog: &'a Catalog,
    reference: &ProjectRef,
) -> Result<Option<&'a Project>, ProtoError> {
    let origin = match reference {
        ProjectRef::Id(id) => return Ok(catalog.project(id)),
        ProjectRef::Origin(origin) => origin,
    };
    let mut found =
        catalog.projects.iter().filter(|project| project.origin.as_ref() == Some(origin));
    let first = found.next();
    if found.next().is_some() {
        return Err(error(
            ErrorCode::Conflict,
            "more than one project has this origin, add a .ssp.toml with the project id",
        ));
    }

    Ok(first)
}

fn is_protected(catalog: &Catalog, project: &str, stage: &str) -> bool {
    let saved = catalog
        .project(project)
        .and_then(|project| project.stage(stage))
        .is_some_and(|stage| stage.protected);

    saved || is_production(stage)
}

fn key_names(catalog: &Catalog, project: &str, stage: &str) -> BTreeSet<String> {
    catalog
        .secrets
        .iter()
        .filter(|(_, secret)| secret.project == project && secret.stage == stage)
        .map(|(_, secret)| secret.name.clone())
        .collect()
}

/// An id for a new project that is only known by its origin.
fn new_project_id(catalog: &Catalog, name: &str) -> String {
    let slug: String = name
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '_' { c } else { '-' })
        .skip_while(|c| !c.is_ascii_alphanumeric())
        .take(60)
        .collect();
    let slug = if slug.is_empty() { "project".to_owned() } else { slug };

    let mut id = slug.clone();
    let mut number = 2;
    while catalog.project(&id).is_some() {
        id = format!("{slug}-{number}");
        number += 1;
    }

    id
}

fn import_target(catalog: &Catalog, ask: &ImportAsk) -> Result<Target, ProtoError> {
    let found = find_project(catalog, &ask.project)?;
    let (project, name, origin) = match (found, &ask.project) {
        (Some(found), _) => (found.id.clone(), found.name.clone(), found.origin.clone()),
        (None, ProjectRef::Id(id)) => (id.clone(), ask.name.clone(), None),
        (None, ProjectRef::Origin(origin)) => {
            (new_project_id(catalog, &ask.name), ask.name.clone(), Some(origin.clone()))
        }
    };

    let mut changes = ImportApproval {
        added: BTreeSet::new(),
        changed: BTreeSet::new(),
        unchanged: 0,
        new_project: found.is_none(),
        origin: origin.clone().filter(|_| found.is_none()),
        program: None,
    };
    for value in &ask.values {
        let current = catalog.secrets.iter().find(|(_, secret)| {
            secret.project == project && secret.stage == ask.stage && secret.name == value.name
        });
        match current {
            None => drop(changes.added.insert(value.name.clone())),
            Some((_, secret)) if secret.value == value.value => changes.unchanged += 1,
            Some(_) => drop(changes.changed.insert(value.name.clone())),
        }
    }
    let protected = is_protected(catalog, &project, &ask.stage);

    Ok(Target { project, name, origin, protected, changes })
}

impl Agent {
    pub(crate) fn run_env(
        &self,
        connection: &Connection,
        args: RunEnv,
    ) -> Result<RunReply, ProtoError> {
        let ask = self.read_run(connection, args)?;
        let mut state = self.state();

        if state.open.is_none() {
            return self
                .hold(&mut state, connection, Ask::Run(Box::new(ask)), Phase::Unlock)
                .map(RunReply::Waiting);
        }
        match self.judge(&state, &ask)? {
            Verdict::Allow(plan, rule) => self.grant(&mut state, &ask, &plan, Some(rule)),
            Verdict::Ask(approval) => {
                let phase = Phase::Approval(approval);
                self.hold(&mut state, connection, Ask::Run(Box::new(ask)), phase)
                    .map(RunReply::Waiting)
            }
        }
    }

    /// Checks a run and adds what the system says about its caller.
    fn read_run(&self, connection: &Connection, args: RunEnv) -> Result<RunAsk, ProtoError> {
        if let CliCheck::NotOurs(reason) = (self.check_cli)(&connection.caller) {
            return Err(error(ErrorCode::Denied, reason));
        }
        check_run(&args)?;
        self.check_vault_usable()?;

        let unreadable =
            || error(ErrorCode::Denied, "the folder of the calling program cannot be read");
        let folder = connection.caller.folder.as_deref().ok_or_else(unreadable)?;
        // Paths that are not UTF-8 are refused: two of them could read the same in a rule.
        let root = crate::caller::root_of(folder).to_str().ok_or_else(unreadable)?.to_owned();
        let folder = folder.to_str().ok_or_else(unreadable)?.to_owned();

        Ok(RunAsk {
            project: args.project,
            stage: args.stage,
            command: args.command,
            keys: args.keys,
            allow_missing: args.allow_missing,
            unmasked: args.unmasked,
            folder,
            root,
            caller: caller_of(connection),
        })
    }

    /// Fails when there is no vault that an unlock could open.
    pub(crate) fn check_vault_usable(&self) -> Result<(), ProtoError> {
        if self.state().open.is_some() {
            return Ok(());
        }
        match self.file_state() {
            VaultState::Missing => {
                Err(error(ErrorCode::NoVault, "there is no vault on this device yet"))
            }
            VaultState::Damaged => {
                Err(error(ErrorCode::Damaged, "the vault is damaged, restore a backup"))
            }
            VaultState::Locked | VaultState::Open => Ok(()),
        }
    }

    fn hold(
        &self,
        state: &mut State,
        connection: &Connection,
        ask: Ask,
        mut phase: Phase,
    ) -> Result<Waiting, ProtoError> {
        if state.tickets.iter().filter(|ticket| ticket.is_open()).count() >= MAX_WAITING {
            return Err(error(
                ErrorCode::Conflict,
                "too many requests are waiting, answer them in the app first",
            ));
        }
        let lasts = i64::try_from(self.timing.approval.as_millis()).unwrap_or(i64::MAX);
        let deadline = self.clock.now().saturating_add(lasts);
        if let Phase::Approval(approval) = &mut phase {
            approval.expires_at = self.clock.to_wall(deadline);
        }

        let ticket = Ticket { id: Id::random()?, owner: connection.id, deadline, ask, phase };
        let waiting = ticket.waiting();
        state.tickets.push(ticket);
        self.bump();

        Ok(waiting)
    }

    fn judge(&self, state: &State, ask: &RunAsk) -> Result<Verdict, ProtoError> {
        let catalog = Catalog::read(state.open()?)?;
        let project = find_project(&catalog, &ask.project)?.ok_or_else(|| {
            error(
                ErrorCode::NotFound,
                "the vault has no such project, add it in the app or with ssp import",
            )
        })?;
        if project.stage(&ask.stage).is_none() {
            let message = format!("{} has no stage {}", project.id, ask.stage);
            return Err(error(ErrorCode::NotFound, message));
        }

        let known = key_names(&catalog, &project.id, &ask.stage);
        let keys = match (ask.keys.is_empty(), ask.allow_missing) {
            (true, _) => known.clone(),
            (false, true) => ask.keys.intersection(&known).cloned().collect(),
            (false, false) => ask.keys.clone(),
        };
        let missing: Vec<&str> = keys.difference(&known).map(String::as_str).collect();
        if !missing.is_empty() {
            let message = format!("the vault has no value for {}", missing.join(", "));
            return Err(error(ErrorCode::NotFound, message));
        }
        if keys.is_empty() {
            let what = if ask.keys.is_empty() { "no keys" } else { "none of these keys" };
            let message = format!("{} has {what} in {}", project.id, ask.stage);
            return Err(error(ErrorCode::NotFound, message));
        }

        let protected = is_protected(&catalog, &project.id, &ask.stage);
        let question = Question {
            project: &project.id,
            stage: &ask.stage,
            root: &ask.root,
            command: &ask.command,
            keys: &keys,
            unmasked: ask.unmasked,
        };
        if !protected && let Some(rule) = rules::matching(&catalog, &state.short_rules, &question) {
            let plan =
                Plan { project: project.id.clone(), stage: ask.stage.clone(), keys, proved: false };
            return Ok(Verdict::Allow(plan, rule));
        }

        let new_keys = if protected {
            BTreeSet::new()
        } else {
            rules::new_keys(&catalog, &state.short_rules, &question)
        };
        let run = RunApproval {
            command: ask.command.clone(),
            keys,
            scope: CommandScope::of(&ask.command),
            root: ask.root.clone(),
            unmasked: ask.unmasked,
            new_keys,
        };

        Ok(Verdict::Ask(new_approval(
            ApprovalKind::Run(run),
            project.id.clone(),
            project.name.clone(),
            ask.stage.clone(),
            protected,
            &ask.caller,
            &ask.folder,
        )?))
    }

    /// Reads the values of a plan and hands them out.
    fn grant(
        &self,
        state: &mut State,
        ask: &RunAsk,
        plan: &Plan,
        rule: Option<Id>,
    ) -> Result<RunReply, ProtoError> {
        let catalog = Catalog::read(state.open()?)?;
        let values = plan
            .keys
            .iter()
            .map(|name| {
                catalog
                    .secrets
                    .iter()
                    .find(|(_, secret)| {
                        secret.project == plan.project
                            && secret.stage == plan.stage
                            && secret.name == *name
                    })
                    .map(|(_, secret)| NamedValue {
                        name: name.clone(),
                        value: secret.value.clone(),
                    })
                    .ok_or_else(|| {
                        let message = format!("the vault has no value for {name}");
                        error(ErrorCode::NotFound, message)
                    })
            })
            .collect::<Result<Vec<_>, _>>()?;

        state.use_env(self.clock.now());
        let entry = NewActivity {
            project: Some(plan.project.clone()),
            stage: Some(plan.stage.clone()),
            keys: plan.keys.clone(),
            ..NewActivity::new(ActivityEvent::RunAllowed)
        };
        self.record(state, entry, run_detail(ask, rule));
        self.bump();

        Ok(RunReply::Granted(GrantedRun {
            project: plan.project.clone(),
            stage: plan.stage.clone(),
            values,
            unmasked: ask.unmasked,
        }))
    }

    /// The answer a `RunWait` would get now.
    pub(crate) fn run_reply(
        &self,
        connection: &Connection,
        id: Id,
    ) -> Result<RunReply, ProtoError> {
        let mut state = self.state();
        let index = state
            .tickets
            .iter()
            .position(|t| t.id == id && t.owner == connection.id && matches!(t.ask, Ask::Run(_)))
            .ok_or_else(no_such_ticket)?;

        let mut ticket = state.tickets.remove(index);
        let result = match (&ticket.ask, &ticket.phase) {
            (_, Phase::Failed(failure)) => return Err(failure.clone()),
            (Ask::Run(ask), Phase::Cleared(plan)) => self.release(&mut state, ask, plan.as_ref()),
            _ => Ok(Release::Wait),
        };
        match result? {
            Release::Done(reply) => return Ok(reply),
            Release::Ask(mut approval) => {
                approval.expires_at = self.clock.to_wall(ticket.deadline);
                ticket.phase = Phase::Approval(approval);
                self.bump();
            }
            Release::Wait => {}
        }
        let waiting = ticket.waiting();
        state.tickets.insert(index, ticket);

        Ok(RunReply::Waiting(waiting))
    }

    /// Hands out a cleared run, unless the rules or the stage changed since it was cleared.
    fn release(
        &self,
        state: &mut State,
        ask: &RunAsk,
        approved: Option<&Plan>,
    ) -> Result<Release, ProtoError> {
        let Some(plan) = approved else {
            // A rule covered it, so it has to cover it still.
            return match self.judge(state, ask)? {
                Verdict::Allow(plan, rule) => {
                    self.grant(state, ask, &plan, Some(rule)).map(Release::Done)
                }
                Verdict::Ask(approval) => Ok(Release::Ask(approval)),
            };
        };

        let catalog = Catalog::read(state.open()?)?;
        if !plan.proved && is_protected(&catalog, &plan.project, &plan.stage) {
            let exact = RunAsk {
                project: ProjectRef::Id(plan.project.clone()),
                keys: plan.keys.clone(),
                ..ask.clone()
            };
            return match self.judge(state, &exact)? {
                Verdict::Ask(approval) => Ok(Release::Ask(approval)),
                Verdict::Allow(..) => Err(error(ErrorCode::Internal, "the stage changed")),
            };
        }

        self.grant(state, ask, plan, None).map(Release::Done)
    }

    pub(crate) fn offer_import(
        &self,
        connection: &Connection,
        args: OfferImport,
    ) -> Result<ImportReply, ProtoError> {
        check_offer(&args)?;
        self.check_vault_usable()?;
        let folder = connection.caller.folder.as_deref();
        let ask = ImportAsk {
            project: args.project,
            name: args.name,
            stage: args.stage,
            values: args.values,
            program: match (self.check_cli)(&connection.caller) {
                CliCheck::Ours => None,
                CliCheck::NotOurs(_) => Some(program_name(&connection.caller)),
            },
            folder: folder.map(|path| path.to_string_lossy().into_owned()).unwrap_or_default(),
            caller: caller_of(connection),
        };

        let mut state = self.state();
        let phase = match &state.open {
            None => Phase::Unlock,
            Some(_) => Phase::Approval(import_approval(&state, &ask)?),
        };

        self.hold(&mut state, connection, Ask::Import(Box::new(ask)), phase)
            .map(ImportReply::Waiting)
    }

    /// The answer an `ImportWait` would get now.
    pub(crate) fn import_reply(
        &self,
        connection: &Connection,
        id: Id,
    ) -> Result<ImportReply, ProtoError> {
        let mut state = self.state();
        let index = state
            .tickets
            .iter()
            .position(|t| t.id == id && t.owner == connection.id && matches!(t.ask, Ask::Import(_)))
            .ok_or_else(no_such_ticket)?;

        match &state.tickets.get(index).ok_or_else(no_such_ticket)?.phase {
            Phase::Stored(result) => {
                let result = result.clone();
                state.tickets.remove(index);
                Ok(ImportReply::Stored(result))
            }
            Phase::Failed(failure) => {
                let failure = failure.clone();
                state.tickets.remove(index);
                Err(failure)
            }
            _ => {
                let ticket = state.tickets.get(index).ok_or_else(no_such_ticket)?;
                Ok(ImportReply::Waiting(ticket.waiting()))
            }
        }
    }

    /// Goes on with every ticket that waited for an unlock.
    pub(crate) fn evaluate_waiting(&self, state: &mut State) {
        let mut tickets = std::mem::take(&mut state.tickets);
        for ticket in tickets.iter_mut().filter(|ticket| ticket.wants_unlock()) {
            let next = match &ticket.ask {
                Ask::Run(ask) => self.judge(state, ask).map(|verdict| match verdict {
                    Verdict::Allow(..) => Phase::Cleared(None),
                    Verdict::Ask(approval) => Phase::Approval(approval),
                }),
                Ask::Import(ask) => import_approval(state, ask).map(Phase::Approval),
            };
            ticket.phase = next.unwrap_or_else(Phase::Failed);
            if let Phase::Approval(approval) = &mut ticket.phase {
                approval.expires_at = self.clock.to_wall(ticket.deadline);
            }
        }
        state.tickets = tickets;
    }

    /// Ends the tickets that nobody answered or collected in time.
    pub(crate) fn expire_tickets(&self, state: &mut State, now: i64) {
        if state.tickets.iter().all(|ticket| now < ticket.deadline) {
            return;
        }
        let (expired, mut kept): (Vec<_>, Vec<_>) =
            std::mem::take(&mut state.tickets).into_iter().partition(|t| now >= t.deadline);
        for mut ticket in expired {
            if !ticket.is_open() {
                continue;
            }
            if let Ask::Run(ask) = &ticket.ask {
                self.record_refused(state, ask, "nobody answered in time");
            }
            ticket.phase = Phase::Failed(error(ErrorCode::TimedOut, "nobody answered in time"));
            ticket.deadline = now.saturating_add(COLLECT_MS);
            kept.push(ticket);
        }
        state.tickets = kept;
        self.bump();
    }

    /// Drops the tickets of a connection that closed.
    pub(crate) fn withdraw(&self, connection: u64) {
        let mut state = self.state();
        let before = state.tickets.len();
        state.tickets.retain(|ticket| ticket.owner != connection);
        if state.tickets.len() != before {
            self.bump();
        }
    }

    pub(crate) fn approvals(&self, state: &State) -> Result<Vec<Approval>, ProtoError> {
        let catalog = Catalog::read(state.open()?)?;

        Ok(state
            .tickets
            .iter()
            .filter_map(|ticket| match &ticket.phase {
                Phase::Approval(approval) => {
                    let mut approval = Approval::clone(approval);
                    approval.protected |=
                        is_protected(&catalog, &approval.project, &approval.stage);
                    Some(approval)
                }
                _ => None,
            })
            .collect())
    }

    pub(crate) fn decide(
        &self,
        connection: &Connection,
        token: Option<&SecretText>,
        args: Decide,
    ) -> Result<(), ProtoError> {
        let gone = || error(ErrorCode::NotFound, "this request is no longer waiting");
        let find = |state: &State| {
            state.tickets.iter().position(|ticket| ticket.approval(args.id).is_some())
        };

        let mut state = self.session_state(connection, token)?;
        state.use_env(self.clock.now());
        let index = find(&state).ok_or_else(gone)?;
        if args.decision == Decision::Deny {
            self.deny(&mut state, index);
            return Ok(());
        }

        let catalog = Catalog::read(state.open()?)?;
        let ticket = state.tickets.get_mut(index).ok_or_else(gone)?;
        let Phase::Approval(approval) = &mut ticket.phase else { return Err(gone()) };
        let protected =
            approval.protected || is_protected(&catalog, &approval.project, &approval.stage);
        let lasting = args.decision != Decision::Once;
        if lasting && (protected || matches!(ticket.ask, Ask::Import(_))) {
            return Err(invalid("this can only be allowed once"));
        }

        if protected {
            approval.protected = true;
            let Some(proof) = &args.proof else {
                return Err(error(
                    ErrorCode::NeedsProof,
                    "confirm with your PIN, security key or password",
                ));
            };
            drop(state);
            self.check_proof(connection, token, proof)?;
            state = self.session_state(connection, token)?;
        }

        // The id names one version of the request, so what is allowed is what was shown.
        let index = find(&state).ok_or_else(gone)?;
        let mut ticket = state.tickets.remove(index);
        let result = self.allow(&mut state, &mut ticket, args.decision, protected);
        state.tickets.insert(index, ticket);
        self.bump();

        result
    }

    fn deny(&self, state: &mut State, index: usize) {
        if index >= state.tickets.len() {
            return;
        }
        let mut ticket = state.tickets.remove(index);
        if let Ask::Run(ask) = &ticket.ask {
            self.record_refused(state, ask, "denied");
        }
        ticket.phase = Phase::Failed(error(ErrorCode::Denied, "you denied the request"));
        state.tickets.insert(index, ticket);
        self.bump();
    }

    fn record_refused(&self, state: &mut State, ask: &RunAsk, why: &str) {
        let entry = NewActivity {
            project: match &ask.project {
                ProjectRef::Id(id) => Some(id.clone()),
                ProjectRef::Origin(_) => None,
            },
            stage: Some(ask.stage.clone()),
            keys: ask.keys.clone(),
            detail: Some(why.to_owned()),
            ..NewActivity::new(ActivityEvent::RunDenied)
        };
        self.record(state, entry, run_detail(ask, None));
    }

    /// Applies an allowing decision to a ticket that is taken out of the list.
    fn allow(
        &self,
        state: &mut State,
        ticket: &mut Ticket,
        decision: Decision,
        proved: bool,
    ) -> Result<(), ProtoError> {
        let Phase::Approval(approval) = &ticket.phase else {
            return Err(no_such_ticket());
        };
        match (&ticket.ask, &approval.kind) {
            (Ask::Run(ask), ApprovalKind::Run(run)) => {
                let plan = Plan {
                    project: approval.project.clone(),
                    stage: approval.stage.clone(),
                    keys: run.keys.clone(),
                    proved,
                };
                if decision != Decision::Once {
                    self.add_rule(state, ask, &plan, run.scope.clone(), decision)?;
                }
                ticket.phase = Phase::Cleared(Some(plan));
            }
            (Ask::Import(ask), ApprovalKind::Import(shown)) => {
                let target = import_target(&Catalog::read(state.open()?)?, ask)?;
                if target.changes != *shown || target.project != approval.project {
                    let mut again = import_approval(state, ask)?;
                    again.expires_at = approval.expires_at;
                    ticket.phase = Phase::Approval(again);
                    return Err(error(
                        ErrorCode::Conflict,
                        "the vault changed in the meantime, look at the import again",
                    ));
                }
                let result = content::store_values(
                    state.open_mut()?,
                    &target.project,
                    &target.name,
                    target.origin.as_deref(),
                    &ask.stage,
                    &ask.values,
                )?;
                let entry = NewActivity {
                    project: Some(target.project),
                    stage: Some(ask.stage.clone()),
                    keys: ask.values.iter().map(|value| value.name.clone()).collect(),
                    ..NewActivity::new(ActivityEvent::Imported)
                };
                self.record(state, entry, RunDetail::default());
                ticket.phase = Phase::Stored(result);
            }
            _ => return Err(no_such_ticket()),
        }

        Ok(())
    }

    fn add_rule(
        &self,
        state: &mut State,
        ask: &RunAsk,
        plan: &Plan,
        scope: CommandScope,
        decision: Decision,
    ) -> Result<(), ProtoError> {
        let rule = Rule {
            project: plan.project.clone(),
            stage: plan.stage.clone(),
            command: scope,
            root: ask.root.clone(),
            keys: plan.keys.clone(),
            unmasked: ask.unmasked,
            created_at: clock::wall_ms(),
        };
        let id = Id::random()?;
        if decision == Decision::EightHours {
            let ends_at = self.clock.now().saturating_add(SHORT_RULE_MS);
            state.short_rules.push(ShortRule { id, rule, ends_at });
        } else {
            save_rule(state, id, rule)?;
        }

        let entry = NewActivity {
            project: Some(plan.project.clone()),
            stage: Some(plan.stage.clone()),
            keys: plan.keys.clone(),
            ..NewActivity::new(ActivityEvent::RuleAdded)
        };
        self.record(state, entry, run_detail(ask, Some(id)));

        Ok(())
    }
}

/// What became of a cleared run.
enum Release {
    Done(RunReply),
    Ask(Box<Approval>),
    Wait,
}

/// Saves a rule, and drops the ones it makes useless.
fn save_rule(state: &mut State, id: Id, rule: Rule) -> Result<(), ProtoError> {
    let replaced: Vec<Id> = Catalog::read(state.open()?)?
        .rules
        .into_iter()
        .filter(|(_, old)| {
            old.project == rule.project
                && old.stage == rule.stage
                && old.root == rule.root
                && old.command == rule.command
                && old.keys.is_subset(&rule.keys)
                && (rule.unmasked || !old.unmasked)
        })
        .map(|(id, _)| id)
        .collect();

    state.open_mut()?.change(|draft| {
        for old in &replaced {
            draft.vault.remove(Namespace::Env, *old)?;
        }
        draft.vault.put_env(draft.env, id, &EnvRecord::Rule(rule)).map_err(ProtoError::from)
    })
}

fn program_name(facts: &CallerFacts) -> String {
    match &facts.executable {
        Some(path) => path.to_string_lossy().into_owned(),
        None => "an unknown program".to_owned(),
    }
}

fn caller_of(connection: &Connection) -> Caller {
    let facts = &connection.caller;

    Caller {
        pid: facts.parent_pid.unwrap_or(facts.pid),
        program: facts.parent_program.as_ref().map(|path| path.to_string_lossy().into_owned()),
        command: facts.parent_command.clone(),
    }
}

fn run_detail(ask: &RunAsk, rule: Option<Id>) -> RunDetail {
    RunDetail {
        command: ask.command.clone(),
        folder: Some(ask.folder.clone()),
        program: ask.caller.program.clone(),
        rule,
    }
}

fn new_approval(
    kind: ApprovalKind,
    project: String,
    project_name: String,
    stage: String,
    protected: bool,
    caller: &Caller,
    folder: &str,
) -> Result<Box<Approval>, ProtoError> {
    Ok(Box::new(Approval {
        id: Id::random()?,
        kind,
        project,
        project_name,
        stage,
        protected,
        caller: caller.clone(),
        folder: folder.to_owned(),
        asked_at: clock::wall_ms(),
        // Set from the ticket's deadline.
        expires_at: 0,
    }))
}

fn import_approval(state: &State, ask: &ImportAsk) -> Result<Box<Approval>, ProtoError> {
    let mut target = import_target(&Catalog::read(state.open()?)?, ask)?;
    target.changes.program.clone_from(&ask.program);

    new_approval(
        ApprovalKind::Import(target.changes),
        target.project,
        target.name,
        ask.stage.clone(),
        target.protected,
        &ask.caller,
        &ask.folder,
    )
}
