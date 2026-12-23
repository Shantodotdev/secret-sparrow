//! The state of the agent, its locks and deadlines, and the dispatch of requests.

use crate::{
    activity::{ActivityLog, NewActivity, Pending, RunDetail},
    approvals::{COLLECT_MS, Ticket},
    clock,
    config::{CheckCli, Clock, Config, Identify, Timing},
    content,
    keystore::KeyStore,
    open::OpenVault,
    quick::QuickUnlock,
    rules::ShortRule,
    security_key::Authenticator,
    session::Connection,
    session_events::SessionEvent,
};
use ssp_core::{
    Id, SecretText,
    crypto::KdfParams,
    model::{EnvRecord, EnvSecret, Project, Rule, Settings},
    store::Store,
};
use ssp_proto::{ErrorCode, PROTOCOL_VERSION, ProtoError, Request, Response, Right, types::*};
use std::{
    fs,
    os::unix::fs::MetadataExt,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};
use tokio::sync::watch;

const MINUTE_MS: i64 = 60_000;
/// How long after the last drill the next one is due: 6 months.
const DRILL_EVERY_MS: i64 = 182 * 24 * 3_600_000;
/// Runs shown with a project.
const RUNS_PER_PROJECT: usize = 20;

/// Inode, length and time of the last change of a file.
type FileStamp = (u64, u64, i64, i64);

/// The agent behind every connection.
///
/// Its methods block, so call them from a blocking thread. Lock order: `gate`, then `state`,
/// then `keys`. Keys are derived from passwords while `state` is free.
pub(crate) struct Agent {
    pub store: Store,
    pub state: Mutex<State>,
    /// Lets one password be checked at a time, so tries cannot run side by side.
    pub gate: Mutex<()>,
    pub keys: Mutex<Box<dyn KeyStore>>,
    pub revision: watch::Sender<u64>,
    file: Mutex<Option<(FileStamp, VaultState)>>,
    pub kdf: Option<KdfParams>,
    pub security_key: Arc<dyn Authenticator>,
    pub identify: Identify,
    pub check_cli: CheckCli,
    pub clock: Clock,
    pub timing: Timing,
}

/// Everything that changes while the agent runs.
#[derive(Default)]
pub(crate) struct State {
    /// The keys of the `env` half, and of the `personal` half while it is open.
    pub open: Option<OpenVault>,
    /// Kept over a lock, until its window ends or the agent stops.
    pub quick: Option<QuickUnlock>,
    /// The settings as last read, because they are sealed while locked.
    pub settings: Settings,
    /// Grows with every full lock, which ends every session.
    pub generation: u64,
    env_used_at: i64,
    personal_used_at: i64,
    pub activity: Option<ActivityLog>,
    /// The vault that was opened last.
    pub vault: Option<Id>,
    pub pending: Pending,
    pub tickets: Vec<Ticket>,
    pub short_rules: Vec<ShortRule>,
    /// Wrong passwords in a row.
    pub failures: u32,
    /// On the boot clock.
    pub retry_after: i64,
}

impl State {
    /// The open vault, or an error that asks for an unlock.
    pub fn open(&self) -> Result<&OpenVault, ProtoError> {
        self.open.as_ref().ok_or_else(locked)
    }

    /// Like [`State::open`], to change the vault.
    pub fn open_mut(&mut self) -> Result<&mut OpenVault, ProtoError> {
        self.open.as_mut().ok_or_else(locked)
    }

    /// Counts as use of the env values, which puts off the full lock.
    pub fn use_env(&mut self, now: i64) {
        self.env_used_at = now;
    }

    fn env_deadline(&self) -> i64 {
        let idle = i64::from(self.settings.env_idle_minutes) * MINUTE_MS;
        self.env_used_at.saturating_add(idle)
    }

    fn personal_deadline(&self) -> i64 {
        let idle = i64::from(self.settings.personal_idle_minutes) * MINUTE_MS;
        self.personal_used_at.saturating_add(idle)
    }
}

/// The env half of the vault, sorted by kind.
#[derive(Default)]
pub(crate) struct Catalog {
    pub projects: Vec<Project>,
    pub secrets: Vec<(Id, EnvSecret)>,
    pub rules: Vec<(Id, Rule)>,
    pub settings: Option<Id>,
}

impl Catalog {
    pub fn read(open: &OpenVault) -> Result<Self, ProtoError> {
        let mut catalog = Self::default();
        for (id, record) in open.vault().env_records(open.env())? {
            match record {
                EnvRecord::Project(project) => catalog.projects.push(project),
                EnvRecord::Secret(secret) => catalog.secrets.push((id, secret)),
                EnvRecord::Rule(rule) => catalog.rules.push((id, rule)),
                EnvRecord::Settings(_) => catalog.settings = Some(id),
            }
        }

        Ok(catalog)
    }

    pub fn project(&self, id: &str) -> Option<&Project> {
        self.projects.iter().find(|project| project.id == id)
    }
}

pub(crate) fn error(code: ErrorCode, message: impl Into<String>) -> ProtoError {
    ProtoError::new(code, message)
}

fn locked() -> ProtoError {
    error(ErrorCode::Locked, "the vault is locked")
}

impl Agent {
    pub fn new(config: Config) -> ssp_core::Result<Self> {
        Ok(Self {
            store: Store::open(&config.data)?,
            state: Mutex::default(),
            gate: Mutex::new(()),
            keys: Mutex::new(config.keys),
            revision: watch::Sender::new(1),
            file: Mutex::default(),
            kdf: config.kdf,
            security_key: config.security_key,
            identify: config.identify,
            check_cli: config.check_cli,
            clock: config.clock,
            timing: config.timing,
        })
    }

    /// The state, after every deadline that has passed was applied.
    pub fn state(&self) -> MutexGuard<'_, State> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        self.enforce(&mut state);

        state
    }

    /// Tells watching clients that something a screen shows may have changed.
    pub fn bump(&self) {
        self.revision.send_modify(|revision| *revision += 1);
    }

    /// The one place that enforces a request's rights level.
    pub fn authorize(
        &self,
        connection: &Connection,
        right: Right,
        token: Option<&SecretText>,
    ) -> Result<(), ProtoError> {
        match right {
            // An opening request carries its own proof, which its handler checks.
            Right::Plain | Right::Opening => Ok(()),
            Right::Session => self.session_state(connection, token).map(drop),
        }
    }

    /// The state, if the connection holds a session now.
    pub fn session_state(
        &self,
        connection: &Connection,
        token: Option<&SecretText>,
    ) -> Result<MutexGuard<'_, State>, ProtoError> {
        let state = self.state();
        if connection.holds(token, state.generation) {
            Ok(state)
        } else {
            Err(error(ErrorCode::NeedsSession, "unlock in the app first"))
        }
    }

    /// Answers a request that does not wait, after [`Agent::authorize`].
    pub fn handle(
        &self,
        connection: &Connection,
        token: Option<&SecretText>,
        request: Request,
    ) -> Result<Response, ProtoError> {
        use Request as R;

        if request.right() == Right::Session {
            return self.handle_session(connection, token, request);
        }

        match request {
            R::Hello(_) => Ok(Response::Hello(Welcome {
                version: env!("CARGO_PKG_VERSION").to_owned(),
                protocol: PROTOCOL_VERSION,
            })),
            R::Status(_) => Ok(Response::Status(self.status())),
            R::Lock(_) => {
                self.lock_all("locked on request");
                Ok(Response::Lock(Done {}))
            }
            R::ListKeys(args) => {
                self.check_vault_usable()?;
                let state = self.state();
                content::list_keys(state.open()?, args).map(Response::ListKeys)
            }
            R::RunEnv(args) => self.run_env(connection, args).map(Response::RunEnv),
            R::OfferImport(args) => self.offer_import(connection, args).map(Response::OfferImport),
            R::Strength(args) => Ok(Response::Strength(content::strength(&args))),
            R::Generate(args) => content::generate(&args).map(Response::Generate),
            R::CreateVault(args) => self.create_vault(connection, args).map(Response::CreateVault),
            R::Unlock(args) => self.unlock(connection, args).map(Response::Unlock),
            R::UnlockPin(args) => self.unlock_pin(connection, args).map(Response::UnlockPin),
            R::UnlockSecurityKey(args) => {
                self.unlock_security_key(connection, args).map(Response::UnlockSecurityKey)
            }
            R::RestoreBackup(args) => {
                self.restore_backup(connection, token, args).map(Response::RestoreBackup)
            }
            // The server answers these, because they wait.
            _ => Err(error(ErrorCode::BadRequest, "this request is not expected here")),
        }
    }

    fn handle_session(
        &self,
        connection: &Connection,
        token: Option<&SecretText>,
        request: Request,
    ) -> Result<Response, ProtoError> {
        use Request as R;
        let now = self.clock.now();

        // These check a password or wait for a touch, so they take the state only when needed.
        let request = match request {
            R::ChangePassword(args) => {
                self.change_password(connection, token, args)?;
                return Ok(Response::ChangePassword(Done {}));
            }
            R::SetPin(args) => {
                self.set_pin(connection, token, args)?;
                return Ok(Response::SetPin(Done {}));
            }
            R::AddSecurityKey(args) => {
                self.add_security_key(connection, token, args)?;
                return Ok(Response::AddSecurityKey(Done {}));
            }
            R::SaveRecoveryKit(args) => {
                self.save_recovery_kit(connection, token, args)?;
                return Ok(Response::SaveRecoveryKit(Done {}));
            }
            R::Decide(args) => {
                self.decide(connection, token, args)?;
                return Ok(Response::Decide(Done {}));
            }
            R::RestoreCopy(args) => {
                self.restore_copy(connection, token, args)?;
                return Ok(Response::RestoreCopy(Done {}));
            }
            R::Export(args) => {
                return self.export(connection, token, args).map(Response::Export);
            }
            other => other,
        };

        let mut state = self.session_state(connection, token)?;
        match use_of(&request) {
            Use::None => {}
            Use::Env => state.use_env(now),
            Use::Personal => {
                state.use_env(now);
                state.personal_used_at = now;
            }
        }

        let response = match request {
            R::RemovePin(_) => {
                self.remove_pin(&mut state)?;
                Response::RemovePin(Done {})
            }
            R::RemoveSecurityKey(_) => {
                self.remove_security_key(&mut state)?;
                Response::RemoveSecurityKey(Done {})
            }
            // Counted above.
            R::Touch(_) => return Ok(Response::Touch(Done {})),
            R::DrillDone(_) => {
                let at = clock::wall_ms();
                state.open_mut()?.change_record(|record| record.last_drill_at = Some(at))?;
                Response::DrillDone(Done {})
            }
            R::Overview(_) => return self.overview(&state).map(Response::Overview),
            R::Approvals(_) => return self.approvals(&state).map(Response::Approvals),
            R::Rules(_) => return self.rules(&state).map(Response::Rules),
            R::RevokeRule(args) => {
                self.revoke_rule(&mut state, args.id)?;
                Response::RevokeRule(Done {})
            }
            R::Activity(args) => {
                let limit = args.limit.min(200) as usize;
                let entries = state
                    .activity
                    .as_ref()
                    .map(|log| log.list(args.before, limit))
                    .unwrap_or_default();
                return Ok(Response::Activity(entries));
            }
            R::Settings(_) => return Ok(Response::Settings(state.open()?.settings()?)),
            R::UpdateSettings(args) => {
                self.update_settings(&mut state, args.settings)?;
                Response::UpdateSettings(Done {})
            }
            R::BackUpNow(args) => Response::BackUpNow(self.back_up(&mut state, args)?),
            R::Copies(_) => return Ok(Response::Copies(self.copies())),
            other => return self.handle_content(&mut state, other),
        };
        self.bump();

        Ok(response)
    }

    /// Exports everything. The encryption takes seconds, so the state stays free during it.
    fn export(
        &self,
        connection: &Connection,
        token: Option<&SecretText>,
        args: Export,
    ) -> Result<ExportResult, ProtoError> {
        self.check_proof(connection, token, &args.proof)?;
        let content = {
            let mut state = self.session_state(connection, token)?;
            let now = self.clock.now();
            state.use_env(now);
            state.personal_used_at = now;
            content::collect_export(state.open()?, args)?
        };

        let result = content::write_export(&content)?;
        self.record(
            &mut self.state(),
            NewActivity::new(ActivityEvent::Exported),
            RunDetail::default(),
        );
        self.bump();

        Ok(result)
    }

    fn handle_content(&self, state: &mut State, request: Request) -> Result<Response, ProtoError> {
        let changes = changes_vault(&request);
        let runs = match (&request, state.activity.as_ref()) {
            (Request::Project(args), Some(log)) => log.runs(&args.id, RUNS_PER_PROJECT),
            _ => Vec::new(),
        };
        let handled = content::handle(request, state.open_mut()?, &runs)?;

        if let Some(entry) = handled.activity {
            self.record(state, entry, RunDetail::default());
            self.bump();
        }
        if changes {
            self.prune_short_rules(state)?;
            self.bump();
        }

        Ok(handled.response)
    }

    /// Drops 8 hour rules of projects and stages that no longer exist, so a new one with the
    /// same name does not get them.
    fn prune_short_rules(&self, state: &mut State) -> Result<(), ProtoError> {
        if state.short_rules.is_empty() {
            return Ok(());
        }
        let catalog = Catalog::read(state.open()?)?;
        state.short_rules.retain(|short| {
            catalog
                .project(&short.rule.project)
                .is_some_and(|project| project.stage(&short.rule.stage).is_some())
        });

        Ok(())
    }

    /// Writes an activity entry, or holds it while the log is closed.
    pub fn record(&self, state: &mut State, entry: NewActivity, run: RunDetail) {
        let at = clock::wall_ms();
        match (&mut state.activity, &state.open) {
            (Some(log), Some(open)) => log.add(open, at, entry, run),
            _ => state.pending.push(at, entry, run),
        }
    }

    /// Ends every held request and forgets what was not logged yet, because another vault takes
    /// the place of the one they were meant for. Otherwise its owner could approve the user's
    /// waiting run, and choose the values that it gets.
    pub fn drop_held(&self, state: &mut State) {
        let until = self.clock.now().saturating_add(COLLECT_MS);
        state.tickets.iter_mut().for_each(|ticket| ticket.vault_replaced(until));
        state.pending = Pending::default();
    }

    /// Wipes every key, session, 8 hour rule and held approval.
    pub fn lock_all(&self, why: &str) {
        // Not `state()`, which may itself lock.
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        self.wipe(&mut state, why);
    }

    pub fn wipe(&self, state: &mut State, why: &str) {
        if state.open.is_some() {
            let entry = NewActivity {
                detail: Some(why.to_owned()),
                ..NewActivity::new(ActivityEvent::Locked)
            };
            self.record(state, entry, RunDetail::default());
        }
        state.open = None;
        state.activity = None;
        state.short_rules.clear();
        state.generation += 1;
        state.tickets.iter_mut().for_each(Ticket::wait_for_unlock);
        self.bump();
    }

    /// Puts a newly opened vault in place, and goes on with what waited for it.
    ///
    /// `quick` is none after a quick unlock, which keeps the window of the last full one.
    pub fn apply_open(
        &self,
        state: &mut State,
        open: OpenVault,
        quick: Option<QuickUnlock>,
    ) -> Result<(), ProtoError> {
        state.settings = open.settings()?;
        let id = open.vault().id();
        if state.vault.is_some_and(|known| known != id) {
            self.drop_held(state);
        }
        state.vault = Some(id);
        let mut log = ActivityLog::load(&open);
        log.add_pending(&open, &mut state.pending);
        state.activity = Some(log);
        state.open = Some(open);
        if let Some(quick) = quick {
            state.quick = Some(quick);
        }

        let now = self.clock.now();
        state.env_used_at = now;
        state.personal_used_at = now;
        self.record(state, NewActivity::new(ActivityEvent::Unlocked), RunDetail::default());
        self.evaluate_waiting(state);
        self.bump();

        Ok(())
    }

    /// Applies every deadline that has passed: idle locks, the quick unlock window, approvals
    /// and 8 hour rules.
    fn enforce(&self, state: &mut State) {
        let now = self.clock.now();
        if state.open.is_some() && now >= state.env_deadline() {
            self.wipe(state, "idle");
        }

        let personal_idle = now >= state.personal_deadline();
        if personal_idle && state.open.as_ref().is_some_and(OpenVault::personal_open) {
            if let Some(open) = &mut state.open {
                open.lock_personal();
            }
            let entry = NewActivity {
                detail: Some("personal items, idle".to_owned()),
                ..NewActivity::new(ActivityEvent::Locked)
            };
            self.record(state, entry, RunDetail::default());
            self.bump();
        }

        let hours = state.settings.quick_unlock_hours;
        if let Some(quick) = &mut state.quick
            && now >= quick.ends_at(hours)
            && (quick.has_pin() || quick.security_key().is_some())
        {
            quick.remove_pin();
            quick.remove_security_key();
            self.bump();
        }

        let rules = state.short_rules.len();
        state.short_rules.retain(|short| now < short.ends_at);
        if rules != state.short_rules.len() {
            self.bump();
        }

        self.expire_tickets(state, now);
    }

    /// Locks on screen lock and suspend, when the settings say so.
    pub fn session_event(&self, event: SessionEvent) {
        // The guard is dropped when this returns, so the computer sleeps only after the keys are
        // gone.
        let (wanted, why, _guard) = {
            let state = self.state();
            match event {
                SessionEvent::ScreenLocked => {
                    (state.settings.lock_on_screen_lock, "screen locked", None)
                }
                SessionEvent::Suspending(guard) => {
                    (state.settings.lock_on_suspend, "suspend", Some(guard))
                }
            }
        };
        if wanted {
            self.lock_all(why);
        }
    }

    pub fn status(&self) -> Status {
        // Read before the state, so a later change is never reported under an older revision.
        let state = self.state();
        let revision = *self.revision.borrow();
        let now = self.clock.now();

        let vault = if state.open.is_some() { VaultState::Open } else { self.file_state() };
        let hours = state.settings.quick_unlock_hours;
        let quick = state
            .quick
            .as_ref()
            .filter(|_| vault != VaultState::Missing)
            .filter(|quick| now < quick.ends_at(hours));
        let pin_ready = quick.is_some_and(QuickUnlock::has_pin);
        let security_key_ready = quick.is_some_and(|quick| quick.security_key().is_some());
        let personal_open = state.open.as_ref().is_some_and(OpenVault::personal_open);

        Status {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            revision,
            vault,
            personal_open,
            pin_ready,
            security_key_ready,
            quick_unlock_until: quick
                .filter(|_| pin_ready || security_key_ready)
                .map(|quick| self.clock.to_wall(quick.ends_at(hours))),
            env_locks_at: state.open.as_ref().map(|_| self.clock.to_wall(state.env_deadline())),
            personal_locks_at: personal_open.then(|| self.clock.to_wall(state.personal_deadline())),
            retry_at: (now < state.retry_after).then(|| self.clock.to_wall(state.retry_after)),
            waiting: u32::try_from(state.tickets.iter().filter(|t| t.is_waiting()).count())
                .unwrap_or(u32::MAX),
            unlock_wanted: state.tickets.iter().any(Ticket::wants_unlock),
        }
    }

    /// What the vault file is, apart from being open. The file is only read again after it
    /// changed, because every status asks for this.
    pub fn file_state(&self) -> VaultState {
        let stamp = fs::symlink_metadata(self.store.vault_path())
            .ok()
            .map(|info| (info.ino(), info.len(), info.mtime(), info.mtime_nsec()));
        let Some(stamp) = stamp else { return VaultState::Missing };
        let mut known = self.file.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, state)) = known.filter(|(seen, _)| *seen == stamp) {
            return state;
        }

        let state = match self.store.load() {
            Ok(None) => VaultState::Missing,
            Ok(Some(_)) => VaultState::Locked,
            Err(_) => VaultState::Damaged,
        };
        *known = Some((stamp, state));

        state
    }

    fn overview(&self, state: &State) -> Result<Overview, ProtoError> {
        let open = state.open()?;
        let counts = content::counts(open)?;
        let record = open.record();
        let drill_due = record
            .last_drill_at
            .is_none_or(|at| clock::wall_ms().saturating_sub(at) >= DRILL_EVERY_MS);

        Ok(Overview {
            projects: counts.projects,
            env_keys: counts.env_keys,
            items: counts.items,
            weak_passwords: counts.weak,
            reused_passwords: counts.reused,
            last_backup_at: record.last_backup_at,
            drill_due,
            has_pin: record.pin.is_some(),
            has_security_key: record.security_key.is_some(),
            secret_key_place: self.keys.lock().unwrap_or_else(PoisonError::into_inner).place(),
        })
    }

    fn update_settings(&self, state: &mut State, settings: Settings) -> Result<(), ProtoError> {
        settings.validate()?;
        save_settings(state.open_mut()?, &settings)?;
        state.settings = settings;

        let entry = NewActivity {
            detail: Some("settings".to_owned()),
            ..NewActivity::new(ActivityEvent::SettingsChanged)
        };
        self.record(state, entry, RunDetail::default());

        Ok(())
    }
}

/// Writes the settings, in place of earlier ones.
pub(crate) fn save_settings(open: &mut OpenVault, settings: &Settings) -> Result<(), ProtoError> {
    let id = match Catalog::read(open)?.settings {
        Some(id) => id,
        None => Id::random()?,
    };

    open.change(|draft| {
        let record = EnvRecord::Settings(settings.clone());
        draft.vault.put_env(draft.env, id, &record).map_err(ProtoError::from)
    })
}

/// What a session request keeps open.
enum Use {
    None,
    Env,
    /// Personal items, and with them everything else.
    Personal,
}

/// Lists and details do not count as use. The app reads them again on its own whenever something
/// changed, for example each time a program is given values, and that must not keep the vault
/// open while nobody is there. The app reports real input with `Touch`.
const fn use_of(request: &Request) -> Use {
    use Request as R;
    match request {
        R::Touch(Touch { personal: true })
        | R::SaveItem(_)
        | R::DeleteItem(_)
        | R::SetFavorite(_)
        | R::RevealField(_)
        | R::RevealPast(_)
        | R::OneTimeCode(_)
        | R::PreviewItemImport(_)
        | R::ImportItems(_)
        | R::Export(_) => Use::Personal,

        R::Overview(_)
        | R::Projects(_)
        | R::Project(_)
        | R::Items(_)
        | R::Item(_)
        | R::Report(_)
        | R::Approvals(_)
        | R::Rules(_)
        | R::Activity(_)
        | R::Settings(_)
        | R::Copies(_) => Use::None,

        _ => Use::Env,
    }
}

const fn changes_vault(request: &Request) -> bool {
    use Request as R;
    matches!(
        request,
        R::AddProject(_)
            | R::UpdateProject(_)
            | R::DeleteProject(_)
            | R::SaveKey(_)
            | R::DeleteKey(_)
            | R::ImportEnv(_)
            | R::SaveItem(_)
            | R::DeleteItem(_)
            | R::SetFavorite(_)
            | R::ImportItems(_)
    )
}
