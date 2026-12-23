//! Arguments and answers. Times are milliseconds since 1970.

use crate::error::ErrorCode;
use serde::{Deserialize, Serialize};
use ssp_core::{
    Id, SecretText,
    model::{CommandScope, FieldKind, ItemKind, Settings, Stage},
};
use std::collections::BTreeSet;

macro_rules! message {
    ($($(#[$doc:meta])* struct $name:ident { $($(#[$field_doc:meta])* $field:ident: $type:ty,)* })*) => {
        $(
            $(#[$doc])*
            #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
            #[serde(deny_unknown_fields)]
            #[cfg_attr(feature = "ts", derive(ts_rs::TS))]
            #[allow(missing_docs, reason = "only fields that need an explanation have one")]
            pub struct $name { $($(#[$field_doc])* pub $field: $type,)* }
        )*
    };
}

macro_rules! choice {
    ($($(#[$doc:meta])* enum $name:ident { $($(#[$variant_doc:meta])* $variant:ident,)* })*) => {
        $(
            $(#[$doc])*
            #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
            #[serde(rename_all = "snake_case")]
            #[cfg_attr(feature = "ts", derive(ts_rs::TS))]
            pub enum $name { $($(#[$variant_doc])* $variant,)* }
        )*
    };
}

// --- Connection and lock state ---

choice! {
    /// Which program connected. It only labels log lines, and grants nothing.
    enum ClientKind {
        /// The `ssp` command.
        Cli,
        /// The desktop app.
        App,
    }

    /// The state of the vault file and its keys.
    enum VaultState {
        /// No vault was created yet.
        Missing,
        /// The file cannot be read or was changed.
        Damaged,
        /// No key is in memory.
        Locked,
        /// Env values can be used. Personal items may still be locked.
        Open,
    }
}

message! {
    /// Introduces the client.
    struct Hello { client: ClientKind, protocol: u32, }
    /// Introduces the agent.
    struct Welcome { version: String, protocol: u32, }
    /// An empty answer: the request succeeded.
    struct Done {}
    /// See [`crate::Request::Status`].
    struct GetStatus {}
    /// See [`crate::Request::Watch`].
    struct Watch {
        /// The last revision seen.
        revision: u64,
    }
    /// See [`crate::Request::Lock`].
    struct Lock {}

    /// The lock state. It says nothing about the content of the vault.
    struct Status {
        /// Version of the agent.
        version: String,
        /// Changes whenever anything a screen shows may have changed.
        revision: u64,
        /// State of the vault.
        vault: VaultState,
        /// Whether personal items are open.
        personal_open: bool,
        /// Whether the PIN can be used now.
        pin_ready: bool,
        /// Whether a security key can be used now.
        security_key_ready: bool,
        /// When the quick unlock window ends.
        quick_unlock_until: Option<i64>,
        /// When env values lock if nothing uses them.
        env_locks_at: Option<i64>,
        /// When personal items lock if nothing uses them.
        personal_locks_at: Option<i64>,
        /// When the next unlock is accepted after too many failures.
        retry_at: Option<i64>,
        /// Number of runs and imports that wait for the user.
        waiting: u32,
        /// Whether a run waits for the vault to be unlocked.
        unlock_wanted: bool,
    }

    /// See [`crate::Request::CreateVault`].
    struct CreateVault { password: SecretText, }
    /// See [`crate::Request::Unlock`].
    struct Unlock {
        password: SecretText,
        /// Set after the user confirmed that an older vault or a changed device record is fine.
        accept_rollback: bool,
    }
    /// See [`crate::Request::UnlockPin`].
    struct UnlockPin { pin: SecretText, }
    /// See [`crate::Request::UnlockSecurityKey`].
    struct UnlockSecurityKey {
        /// The security key's own PIN, when it has one.
        key_pin: Option<SecretText>,
    }
    /// See [`crate::Request::RestoreBackup`].
    struct RestoreBackup {
        /// Absolute path of the backup file.
        path: String,
        /// The key from the recovery kit.
        secret_key: SecretText,
        /// The master password the backup was made with.
        password: SecretText,
    }
    /// A session on this connection. It ends with the connection or with a full lock.
    struct Session { token: SecretText, }
}

/// Shows that the user is present, for actions that need more than an open session.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Proof {
    /// The master password.
    Password(SecretText),
    /// The PIN.
    Pin(SecretText),
    /// A touch of the security key, with its own PIN when it has one.
    SecurityKey(Option<SecretText>),
}

message! {
    /// See [`crate::Request::Touch`].
    struct Touch {
        /// Whether the user is looking at personal items.
        personal: bool,
    }
    /// See [`crate::Request::ChangePassword`].
    struct ChangePassword { current: SecretText, new: SecretText, }
    /// See [`crate::Request::SetPin`]. Needs the master password, because a PIN opens the vault.
    struct SetPin { password: SecretText, pin: SecretText, }
    /// See [`crate::Request::RemovePin`].
    struct RemovePin {}
    /// See [`crate::Request::AddSecurityKey`].
    struct AddSecurityKey { password: SecretText, key_pin: Option<SecretText>, }
    /// See [`crate::Request::RemoveSecurityKey`].
    struct RemoveSecurityKey {}
    /// See [`crate::Request::SaveRecoveryKit`].
    struct SaveRecoveryKit {
        /// Absolute path of the PDF to write. An existing file is refused.
        path: String,
        /// The master password. Not needed in the first 10 minutes after the vault was created.
        password: Option<SecretText>,
    }
    /// See [`crate::Request::DrillDone`].
    struct DrillDone {}
}

// --- Env values ---

/// How a caller names a project.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum ProjectRef {
    /// The id from `.ssp.toml`.
    Id(String),
    /// The normalized URL of the `origin` remote.
    Origin(String),
}

message! {
    /// See [`crate::Request::ListKeys`].
    struct ListKeys {
        /// One project, or all.
        project: Option<ProjectRef>,
        /// One stage, or all.
        stage: Option<String>,
    }
    /// A project with its masked keys.
    struct KeyListing { id: String, name: String, stages: Vec<Stage>, keys: Vec<MaskedKey>, }
    /// A key as it may be shown to anyone.
    struct MaskedKey {
        /// Identifies the key in later requests.
        id: Id,
        stage: String,
        name: String,
        /// A well-known public prefix such as `sk_live_`, and never any other character.
        prefix: Option<String>,
        /// Number of characters.
        length: u32,
        /// None when the value is short enough to guess.
        fingerprint: Option<String>,
        note: String,
        created_at: i64,
        rotated_at: i64,
        updated_at: i64,
    }

    /// See [`crate::Request::RunEnv`]. The agent finds out the folder and calling program itself.
    struct RunEnv {
        project: ProjectRef,
        stage: String,
        /// The command. The first word is the program's absolute path.
        command: Vec<String>,
        /// The keys it wants. Empty means every key of the stage.
        keys: BTreeSet<String>,
        /// Leaves out wanted keys that the vault does not have, instead of refusing the run.
        allow_missing: bool,
        /// Asks to run without masking the output.
        unmasked: bool,
    }
    /// See [`crate::Request::RunWait`].
    struct RunWait { ticket: Id, }
    /// See [`crate::Request::OfferImport`].
    struct OfferImport {
        project: ProjectRef,
        /// Name for the project when it does not exist yet.
        name: String,
        stage: String,
        values: Vec<NamedValue>,
    }
    /// See [`crate::Request::ImportWait`].
    struct ImportWait { ticket: Id, }
    /// A key name with its value.
    struct NamedValue { name: String, value: SecretText, }
    /// The values of an approved run.
    struct GrantedRun { project: String, stage: String, values: Vec<NamedValue>, unmasked: bool, }
    /// A request that is held until the user acts.
    struct Waiting { ticket: Id, reason: WaitReason, }
    /// What an import changed.
    struct EnvImportResult { project: String, added: u32, changed: u32, unchanged: u32, }
}

choice! {
    /// What a held request waits for.
    enum WaitReason {
        /// The vault is locked.
        Unlock,
        /// The user has to allow it in the app.
        Approval,
    }
}

/// Answer to a run request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum RunReply {
    /// The command may run with these values.
    Granted(GrantedRun),
    /// Ask again with [`RunWait`]. The ticket is only good on this connection.
    Waiting(Waiting),
}

/// Answer to an offered import.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum ImportReply {
    /// The values were stored.
    Stored(EnvImportResult),
    /// Ask again with [`ImportWait`]. The ticket is only good on this connection.
    Waiting(Waiting),
}

message! {
    /// See [`crate::Request::Projects`].
    struct ListProjects {}
    /// A project in lists.
    struct ProjectSummary {
        id: String,
        name: String,
        origin: Option<String>,
        stages: Vec<StageSummary>,
        created_at: i64,
    }
    /// A stage in lists.
    struct StageSummary { name: String, protected: bool, keys: u32, }
    /// See [`crate::Request::Project`].
    struct GetProject { id: String, }
    /// A project with its keys.
    struct ProjectDetail {
        id: String,
        name: String,
        origin: Option<String>,
        stages: Vec<StageSummary>,
        keys: Vec<MaskedKey>,
        /// Recent runs that used the project's keys, newest first.
        runs: Vec<RunRecord>,
        created_at: i64,
    }
    /// A run that was given values.
    struct RunRecord {
        at: i64,
        stage: String,
        command: Vec<String>,
        folder: String,
        keys: BTreeSet<String>,
    }
    /// See [`crate::Request::AddProject`].
    struct AddProject { id: String, name: String, origin: Option<String>, stages: Vec<String>, }
    /// See [`crate::Request::UpdateProject`]. A stage left out is deleted with its keys.
    struct UpdateProject {
        id: String,
        name: String,
        origin: Option<String>,
        stages: Vec<Stage>,
    }
    /// See [`crate::Request::DeleteProject`].
    struct DeleteProject { id: String, }
    /// See [`crate::Request::SaveKey`].
    struct SaveKey {
        project: String,
        stage: String,
        name: String,
        /// None keeps the current value.
        value: Option<SecretText>,
        note: String,
        /// Whether the key must not exist yet.
        create: bool,
    }
    /// See [`crate::Request::DeleteKey`].
    struct DeleteKey { id: Id, }
    /// See [`crate::Request::RevealKey`].
    struct RevealKey { id: Id, }
    /// A plain value, as the direct result of a reveal or copy.
    struct Revealed { value: SecretText, }
    /// See [`crate::Request::PreviewEnvImport`].
    struct PreviewEnvImport { project: String, stage: String, source: EnvSource, }
    /// What an env file would change.
    struct EnvImportPreview {
        keys: Vec<EnvImportKey>,
        /// Lines that could not be read, by number. Their text is left out.
        skipped_lines: Vec<u32>,
    }
    /// One key of an env file.
    struct EnvImportKey {
        name: String,
        change: EnvChange,
        length: u32,
        fingerprint: Option<String>,
        /// Fingerprint of the value in the vault, when there is one.
        current_fingerprint: Option<String>,
        /// Why the key cannot be stored.
        problem: Option<String>,
    }
    /// See [`crate::Request::ImportEnv`].
    struct ImportEnv {
        project: String,
        stage: String,
        source: EnvSource,
        /// Names of the keys to store.
        keys: BTreeSet<String>,
    }
}

choice! {
    /// What storing a key would do.
    enum EnvChange {
        /// The key does not exist yet.
        Added,
        /// The key exists with another value.
        Changed,
        /// The key exists with the same value.
        Unchanged,
    }
}

/// Where the lines of an env file come from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum EnvSource {
    /// Pasted text.
    Text(SecretText),
    /// Absolute path of a file.
    File(String),
}

// --- Personal items ---

message! {
    /// See [`crate::Request::Items`].
    struct ListItems {}
    /// An item in lists.
    struct ItemSummary {
        id: Id,
        kind: ItemKind,
        title: String,
        /// User name, card ending or the like. Never a secret.
        subtitle: String,
        /// Host names of its addresses, for search.
        hosts: Vec<String>,
        tags: BTreeSet<String>,
        favorite: bool,
        has_one_time_code: bool,
        updated_at: i64,
    }
    /// See [`crate::Request::Item`].
    struct GetItem { id: Id, }
    /// An item with its secret fields masked.
    struct ItemDetail {
        id: Id,
        kind: ItemKind,
        title: String,
        fields: Vec<FieldView>,
        tags: BTreeSet<String>,
        favorite: bool,
        /// Earlier passwords, newest first.
        history: Vec<PastView>,
        created_at: i64,
        updated_at: i64,
    }
    /// A field as shown before it is revealed.
    struct FieldView {
        id: String,
        label: String,
        kind: FieldKind,
        /// The value, or none when it is secret.
        value: Option<String>,
        /// Whether there is no value at all.
        empty: bool,
    }
    /// An earlier password, without its value.
    struct PastView { field: String, label: String, replaced_at: i64, }
    /// See [`crate::Request::SaveItem`].
    struct SaveItem {
        /// None adds a new item.
        id: Option<Id>,
        kind: ItemKind,
        title: String,
        /// Every field, in display order. A field left out is deleted.
        fields: Vec<FieldInput>,
        tags: BTreeSet<String>,
        favorite: bool,
    }
    /// A field as edited.
    struct FieldInput {
        id: String,
        label: String,
        kind: FieldKind,
        /// None keeps the current value, so a form never needs to load it.
        value: Option<SecretText>,
    }
    /// The id of a saved item.
    struct SavedItem { id: Id, }
    /// See [`crate::Request::DeleteItem`].
    struct DeleteItem { id: Id, }
    /// See [`crate::Request::SetFavorite`].
    struct SetFavorite { id: Id, favorite: bool, }
    /// See [`crate::Request::RevealField`].
    struct RevealField { id: Id, field: String, }
    /// See [`crate::Request::RevealPast`].
    struct RevealPast {
        id: Id,
        /// Position in the item's history.
        index: u32,
    }
    /// See [`crate::Request::OneTimeCode`].
    struct GetOneTimeCode { id: Id, field: String, }
    /// A one-time code and how long it stays valid.
    struct OneTimeCode {
        code: SecretText,
        /// When the next code replaces it.
        valid_until: i64,
        /// Seconds each code lasts.
        period: u32,
    }

    /// See [`crate::Request::Report`].
    struct GetReport {}
    /// Passwords that should be changed.
    struct Report {
        /// Number of passwords checked.
        checked: u32,
        weak: Vec<WeakPassword>,
        /// Groups of items that share a password.
        reused: Vec<Vec<ReportItem>>,
    }
    /// An item in the report.
    struct ReportItem { id: Id, title: String, subtitle: String, }
    /// An item with a weak password.
    struct WeakPassword { item: ReportItem, strength: Strength, }

    /// See [`crate::Request::Strength`].
    struct CheckStrength { password: SecretText, }
    /// How hard a password is to guess.
    struct Strength {
        /// 0 (very weak) to 4 (very strong).
        score: u8,
        /// How long guessing takes, in words.
        crack_time: String,
        /// One suggestion, when there is one.
        advice: Option<String>,
    }
    /// A made password.
    struct Generated { value: SecretText, strength: Strength, }

    /// See [`crate::Request::PreviewItemImport`].
    struct PreviewItemImport {
        /// Absolute path of a `.1pux` or `.csv` file.
        path: String,
    }
    /// What an export file holds.
    struct ItemImportPreview {
        logins: u32,
        notes: u32,
        cards: u32,
        identities: u32,
        /// Items that already exist with the same title and content.
        duplicates: u32,
        skipped: Vec<SkippedItem>,
    }
    /// Something that is not imported.
    struct SkippedItem { title: String, reason: String, }
    /// See [`crate::Request::ImportItems`].
    struct ImportItems {
        path: String,
        /// Overwrite and delete the export file afterwards.
        shred: bool,
    }
    /// What an import added.
    struct ItemImportResult { added: u32, duplicates: u32, skipped: Vec<SkippedItem>, shredded: bool, }
    /// See [`crate::Request::Export`].
    struct Export {
        /// Absolute path of the folder to write both files into.
        folder: String,
        /// Protects both files.
        passphrase: SecretText,
        proof: Proof,
    }
    /// The files that were written and checked.
    struct ExportResult { files: Vec<String>, items: u32, env_values: u32, }
}

/// What kind of password to make.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Generate {
    /// Random characters.
    Characters(CharacterSpec),
    /// Random words.
    Words(WordSpec),
}

message! {
    /// A password of random characters.
    struct CharacterSpec {
        /// 8 to 128.
        length: u32,
        lowercase: bool,
        uppercase: bool,
        digits: bool,
        symbols: bool,
        /// Leave out characters that look alike, such as `l` and `1`.
        avoid_ambiguous: bool,
    }
    /// A passphrase of random words.
    struct WordSpec {
        /// 3 to 12.
        words: u32,
        /// Up to 3 characters between the words.
        separator: String,
        capitalize: bool,
        /// Adds a digit to one of the words.
        add_digit: bool,
    }
}

// --- Approvals, rules and activity ---

message! {
    /// See [`crate::Request::Approvals`].
    struct ListApprovals {}
    /// A request that waits for the user.
    struct Approval {
        id: Id,
        kind: ApprovalKind,
        project: String,
        project_name: String,
        stage: String,
        /// Every use needs an approval and a proof, so only "allow once" is offered.
        protected: bool,
        caller: Caller,
        /// Folder the caller runs in, as the system reports it.
        folder: String,
        asked_at: i64,
        expires_at: i64,
    }
    /// The program that asks, as the system reports it.
    struct Caller {
        pid: u32,
        /// Path of the program that started `ssp`, or none when it cannot be read.
        program: Option<String>,
        /// Its command line, or empty when it cannot be read.
        command: Vec<String>,
    }
    /// A command that wants values.
    struct RunApproval {
        command: Vec<String>,
        keys: BTreeSet<String>,
        /// What "always allow" and "8 hours" would cover.
        scope: CommandScope,
        /// The repository or folder a rule would be tied to.
        root: String,
        /// The command asks for its output not to be masked.
        unmasked: bool,
        /// An earlier rule covers the command, and these keys are not in it.
        new_keys: BTreeSet<String>,
    }
    /// An env file that a caller wants to store.
    struct ImportApproval {
        added: BTreeSet<String>,
        changed: BTreeSet<String>,
        unchanged: u32,
        /// The project does not exist yet and will be added.
        new_project: bool,
        /// The repository a new project would belong to. Every checkout of it uses the project.
        origin: Option<String>,
        /// The program that asks, when it is not the `ssp` of this agent.
        program: Option<String>,
    }
    /// See [`crate::Request::Decide`].
    struct Decide {
        id: Id,
        decision: Decision,
        /// Needed to allow anything on a protected stage.
        proof: Option<Proof>,
    }
    /// See [`crate::Request::Rules`].
    struct ListRules {}
    /// A decision that still applies.
    struct RuleInfo {
        id: Id,
        project: String,
        project_name: String,
        stage: String,
        command: CommandScope,
        root: String,
        keys: BTreeSet<String>,
        unmasked: bool,
        created_at: i64,
        /// When an 8 hour rule ends. None for a saved rule.
        expires_at: Option<i64>,
        last_used_at: Option<i64>,
    }
    /// See [`crate::Request::RevokeRule`].
    struct RevokeRule { id: Id, }

    /// See [`crate::Request::Activity`].
    struct ListActivity {
        /// Only entries before this time, for older pages.
        before: Option<i64>,
        /// At most 200.
        limit: u32,
    }
    /// Something that happened.
    struct ActivityEntry {
        id: Id,
        at: i64,
        event: ActivityEvent,
        /// Project and stage, when it concerns one.
        project: Option<String>,
        stage: Option<String>,
        /// The command of a run.
        command: Vec<String>,
        folder: Option<String>,
        /// Names of the keys involved.
        keys: BTreeSet<String>,
        /// The calling program.
        program: Option<String>,
        /// What failed, or the name of what changed. Never a value.
        detail: Option<String>,
    }
}

/// What an approval is for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum ApprovalKind {
    /// Running a command with values.
    Run(RunApproval),
    /// Storing values from an env file.
    Import(ImportApproval),
}

choice! {
    /// The user's answer. Only `Deny` and `Once` are accepted for imports and protected stages.
    enum Decision {
        /// Refuse.
        Deny,
        /// This run only.
        Once,
        /// The same command for the next 8 hours, or until the vault locks.
        EightHours,
        /// Save a rule.
        Always,
    }

    /// The kinds of activity.
    enum ActivityEvent {
        /// The vault was unlocked.
        Unlocked,
        /// An unlock failed.
        UnlockFailed,
        /// The vault or personal items locked.
        Locked,
        /// A command was given values.
        RunAllowed,
        /// A command was refused, or nobody answered.
        RunDenied,
        /// A rule was saved.
        RuleAdded,
        /// A rule was deleted.
        RuleRevoked,
        /// A project was added, changed or deleted.
        ProjectChanged,
        /// A key was added.
        KeyAdded,
        /// A key's value changed.
        KeyRotated,
        /// A key was deleted.
        KeyDeleted,
        /// A value was revealed or copied in the app.
        Revealed,
        /// Env values or items were imported.
        Imported,
        /// Everything was exported.
        Exported,
        /// A backup was made.
        BackedUp,
        /// A backup or copy was restored.
        Restored,
        /// The password, PIN, security key or settings changed.
        SettingsChanged,
    }
}

// --- Home, settings and backups ---

message! {
    /// See [`crate::Request::Overview`].
    struct GetOverview {}
    /// What the home screen shows.
    struct Overview {
        projects: u32,
        env_keys: u32,
        /// Number of personal items.
        items: u32,
        /// None while personal items are locked.
        weak_passwords: Option<u32>,
        /// None while personal items are locked.
        reused_passwords: Option<u32>,
        last_backup_at: Option<i64>,
        /// Whether the restore drill is due: 6 months after the last one.
        drill_due: bool,
        /// Whether a PIN is set.
        has_pin: bool,
        /// Whether a security key is enrolled.
        has_security_key: bool,
        /// Where the device secret key is kept.
        secret_key_place: SecretKeyPlace,
    }
    /// See [`crate::Request::Settings`].
    struct GetSettings {}
    /// See [`crate::Request::UpdateSettings`].
    struct UpdateSettings { settings: Settings, }
    /// See [`crate::Request::BackUpNow`].
    struct BackUpNow {
        /// Overrides the folder from the settings and saves it there.
        folder: Option<String>,
    }
    /// A finished backup.
    struct BackupResult { path: String, at: i64, }
    /// See [`crate::Request::Copies`].
    struct ListCopies {}
    /// An earlier version kept on this device.
    struct CopyInfo {
        /// 1 is the newest.
        number: u32,
        written_at: i64,
    }
    /// See [`crate::Request::RestoreCopy`].
    struct RestoreCopy {
        number: u32,
        /// When the copy that is meant was written, because a new version shifts the numbers.
        written_at: i64,
        /// The master password the copy was made with.
        password: SecretText,
    }
}

choice! {
    /// Where the device secret key is kept.
    enum SecretKeyPlace {
        /// The desktop's keyring.
        Keyring,
        /// A private file, because no keyring was available.
        File,
    }
}

/// Lets a failed answer be shown without a match on the code.
impl ErrorCode {
    /// Whether the screen should show the unlock form instead of an error.
    pub const fn wants_unlock(self) -> bool {
        matches!(self, Self::Locked | Self::PersonalLocked | Self::NeedsSession)
    }
}
