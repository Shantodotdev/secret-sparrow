// Generated from crates/ssp-proto by `make bindings`. Do not edit.

/**
 * Something that happened.
 */
export type ActivityEntry = { id: Id, at: number, event: ActivityEvent, 
/**
 * Project and stage, when it concerns one.
 */
project: string | null, stage: string | null, 
/**
 * The command of a run.
 */
command: Array<string>, folder: string | null, 
/**
 * Names of the keys involved.
 */
keys: Array<string>, 
/**
 * The calling program.
 */
program: string | null, 
/**
 * What failed, or the name of what changed. Never a value.
 */
detail: string | null, };

/**
 * The kinds of activity.
 */
export type ActivityEvent = "unlocked" | "unlock_failed" | "locked" | "run_allowed" | "run_denied" | "rule_added" | "rule_revoked" | "project_changed" | "key_added" | "key_rotated" | "key_deleted" | "revealed" | "imported" | "exported" | "backed_up" | "restored" | "settings_changed";

/**
 * See [`crate::Request::AddProject`].
 */
export type AddProject = { id: string, name: string, origin: string | null, stages: Array<string>, };

/**
 * See [`crate::Request::AddSecurityKey`].
 */
export type AddSecurityKey = { password: SecretText, key_pin: SecretText | null, };

/**
 * A request that waits for the user.
 */
export type Approval = { id: Id, kind: ApprovalKind, project: string, project_name: string, stage: string, 
/**
 * Every use needs an approval and a proof, so only "allow once" is offered.
 */
protected: boolean, caller: Caller, 
/**
 * Folder the caller runs in, as the system reports it.
 */
folder: string, asked_at: number, expires_at: number, };

/**
 * What an approval is for.
 */
export type ApprovalKind = { "run": RunApproval } | { "import": ImportApproval };

/**
 * See [`crate::Request::BackUpNow`].
 */
export type BackUpNow = { 
/**
 * Overrides the folder from the settings and saves it there.
 */
folder: string | null, };

/**
 * A finished backup.
 */
export type BackupResult = { path: string, at: number, };

/**
 * The program that asks, as the system reports it.
 */
export type Caller = { pid: number, 
/**
 * Path of the program that started `ssp`, or none when it cannot be read.
 */
program: string | null, 
/**
 * Its command line, or empty when it cannot be read.
 */
command: Array<string>, };

/**
 * See [`crate::Request::ChangePassword`].
 */
export type ChangePassword = { current: SecretText, new: SecretText, };

/**
 * A password of random characters.
 */
export type CharacterSpec = { 
/**
 * 8 to 128.
 */
length: number, lowercase: boolean, uppercase: boolean, digits: boolean, symbols: boolean, 
/**
 * Leave out characters that look alike, such as `l` and `1`.
 */
avoid_ambiguous: boolean, };

/**
 * See [`crate::Request::Strength`].
 */
export type CheckStrength = { password: SecretText, };

/**
 * Which program connected. It only labels log lines, and grants nothing.
 */
export type ClientKind = "cli" | "app";

/**
 * The commands an approval covers. The first word is always the program's absolute path.
 */
export type CommandScope = { "starts_with": Array<string> } | { "exactly": Array<string> };

/**
 * An earlier version kept on this device.
 */
export type CopyInfo = { 
/**
 * 1 is the newest.
 */
number: number, written_at: number, };

/**
 * See [`crate::Request::CreateVault`].
 */
export type CreateVault = { password: SecretText, };

/**
 * See [`crate::Request::Decide`].
 */
export type Decide = { id: Id, decision: Decision, 
/**
 * Needed to allow anything on a protected stage.
 */
proof: Proof | null, };

/**
 * The user's answer. Only `Deny` and `Once` are accepted for imports and protected stages.
 */
export type Decision = "deny" | "once" | "eight_hours" | "always";

/**
 * See [`crate::Request::DeleteItem`].
 */
export type DeleteItem = { id: Id, };

/**
 * See [`crate::Request::DeleteKey`].
 */
export type DeleteKey = { id: Id, };

/**
 * See [`crate::Request::DeleteProject`].
 */
export type DeleteProject = { id: string, };

/**
 * An empty answer: the request succeeded.
 */
export type Done = Record<symbol, never>;

/**
 * See [`crate::Request::DrillDone`].
 */
export type DrillDone = Record<symbol, never>;

/**
 * What storing a key would do.
 */
export type EnvChange = "added" | "changed" | "unchanged";

/**
 * One key of an env file.
 */
export type EnvImportKey = { name: string, change: EnvChange, length: number, fingerprint: string | null, 
/**
 * Fingerprint of the value in the vault, when there is one.
 */
current_fingerprint: string | null, 
/**
 * Why the key cannot be stored.
 */
problem: string | null, };

/**
 * What an env file would change.
 */
export type EnvImportPreview = { keys: Array<EnvImportKey>, 
/**
 * Lines that could not be read, by number. Their text is left out.
 */
skipped_lines: Array<number>, };

/**
 * What an import changed.
 */
export type EnvImportResult = { project: string, added: number, changed: number, unchanged: number, };

/**
 * Where the lines of an env file come from.
 */
export type EnvSource = { "text": SecretText } | { "file": string };

/**
 * The kinds of failure.
 */
export type ErrorCode = "no_vault" | "vault_exists" | "damaged" | "locked" | "personal_locked" | "needs_session" | "needs_proof" | "wrong_credentials" | "too_many_attempts" | "needs_password" | "rollback" | "denied" | "timed_out" | "not_found" | "conflict" | "invalid" | "device" | "io" | "bad_request" | "internal";

/**
 * See [`crate::Request::Export`].
 */
export type Export = { 
/**
 * Absolute path of the folder to write both files into.
 */
folder: string, 
/**
 * Protects both files.
 */
passphrase: SecretText, proof: Proof, };

/**
 * The files that were written and checked.
 */
export type ExportResult = { files: Array<string>, items: number, env_values: number, };

/**
 * A field as edited.
 */
export type FieldInput = { id: string, label: string, kind: FieldKind, 
/**
 * None keeps the current value, so a form never needs to load it.
 */
value: SecretText | null, };

/**
 * What a field holds.
 */
export type FieldKind = "text" | "url" | "email" | "phone" | "date" | "password" | "number" | "totp" | "note";

/**
 * A field as shown before it is revealed.
 */
export type FieldView = { id: string, label: string, kind: FieldKind, 
/**
 * The value, or none when it is secret.
 */
value: string | null, 
/**
 * Whether there is no value at all.
 */
empty: boolean, };

/**
 * What kind of password to make.
 */
export type Generate = { "characters": CharacterSpec } | { "words": WordSpec };

/**
 * A made password.
 */
export type Generated = { value: SecretText, strength: Strength, };

/**
 * See [`crate::Request::Item`].
 */
export type GetItem = { id: Id, };

/**
 * See [`crate::Request::OneTimeCode`].
 */
export type GetOneTimeCode = { id: Id, field: string, };

/**
 * See [`crate::Request::Overview`].
 */
export type GetOverview = Record<symbol, never>;

/**
 * See [`crate::Request::Project`].
 */
export type GetProject = { id: string, };

/**
 * See [`crate::Request::Report`].
 */
export type GetReport = Record<symbol, never>;

/**
 * See [`crate::Request::Settings`].
 */
export type GetSettings = Record<symbol, never>;

/**
 * See [`crate::Request::Status`].
 */
export type GetStatus = Record<symbol, never>;

/**
 * The values of an approved run.
 */
export type GrantedRun = { project: string, stage: string, values: Array<NamedValue>, unmasked: boolean, };

/**
 * Introduces the client.
 */
export type Hello = { client: ClientKind, protocol: number, };

/**
 * Identifies a vault or an item. Written as 32 lowercase hex characters.
 */
export type Id = string;

/**
 * An env file that a caller wants to store.
 */
export type ImportApproval = { added: Array<string>, changed: Array<string>, unchanged: number, 
/**
 * The project does not exist yet and will be added.
 */
new_project: boolean, 
/**
 * The repository a new project would belong to. Every checkout of it uses the project.
 */
origin: string | null, 
/**
 * The program that asks, when it is not the `ssp` of this agent.
 */
program: string | null, };

/**
 * See [`crate::Request::ImportEnv`].
 */
export type ImportEnv = { project: string, stage: string, source: EnvSource, 
/**
 * Names of the keys to store.
 */
keys: Array<string>, };

/**
 * See [`crate::Request::ImportItems`].
 */
export type ImportItems = { path: string, 
/**
 * Overwrite and delete the export file afterwards.
 */
shred: boolean, };

/**
 * Answer to an offered import.
 */
export type ImportReply = { "stored": EnvImportResult } | { "waiting": Waiting };

/**
 * See [`crate::Request::ImportWait`].
 */
export type ImportWait = { ticket: Id, };

/**
 * An item with its secret fields masked.
 */
export type ItemDetail = { id: Id, kind: ItemKind, title: string, fields: Array<FieldView>, tags: Array<string>, favorite: boolean, 
/**
 * Earlier passwords, newest first.
 */
history: Array<PastView>, created_at: number, updated_at: number, };

/**
 * What an export file holds.
 */
export type ItemImportPreview = { logins: number, notes: number, cards: number, identities: number, 
/**
 * Items that already exist with the same title and content.
 */
duplicates: number, skipped: Array<SkippedItem>, };

/**
 * What an import added.
 */
export type ItemImportResult = { added: number, duplicates: number, skipped: Array<SkippedItem>, shredded: boolean, };

/**
 * The kinds of personal item.
 */
export type ItemKind = "login" | "note" | "card" | "identity";

/**
 * An item in lists.
 */
export type ItemSummary = { id: Id, kind: ItemKind, title: string, 
/**
 * User name, card ending or the like. Never a secret.
 */
subtitle: string, 
/**
 * Host names of its addresses, for search.
 */
hosts: Array<string>, tags: Array<string>, favorite: boolean, has_one_time_code: boolean, updated_at: number, };

/**
 * A project with its masked keys.
 */
export type KeyListing = { id: string, name: string, stages: Array<Stage>, keys: Array<MaskedKey>, };

/**
 * See [`crate::Request::Activity`].
 */
export type ListActivity = { 
/**
 * Only entries before this time, for older pages.
 */
before: number | null, 
/**
 * At most 200.
 */
limit: number, };

/**
 * See [`crate::Request::Approvals`].
 */
export type ListApprovals = Record<symbol, never>;

/**
 * See [`crate::Request::Copies`].
 */
export type ListCopies = Record<symbol, never>;

/**
 * See [`crate::Request::Items`].
 */
export type ListItems = Record<symbol, never>;

/**
 * See [`crate::Request::ListKeys`].
 */
export type ListKeys = { 
/**
 * One project, or all.
 */
project: ProjectRef | null, 
/**
 * One stage, or all.
 */
stage: string | null, };

/**
 * See [`crate::Request::Projects`].
 */
export type ListProjects = Record<symbol, never>;

/**
 * See [`crate::Request::Rules`].
 */
export type ListRules = Record<symbol, never>;

/**
 * See [`crate::Request::Lock`].
 */
export type Lock = Record<symbol, never>;

/**
 * A key as it may be shown to anyone.
 */
export type MaskedKey = { 
/**
 * Identifies the key in later requests.
 */
id: Id, stage: string, name: string, 
/**
 * A well-known public prefix such as `sk_live_`, and never any other character.
 */
prefix: string | null, 
/**
 * Number of characters.
 */
length: number, 
/**
 * None when the value is short enough to guess.
 */
fingerprint: string | null, note: string, created_at: number, rotated_at: number, updated_at: number, };

/**
 * A key name with its value.
 */
export type NamedValue = { name: string, value: SecretText, };

/**
 * See [`crate::Request::OfferImport`].
 */
export type OfferImport = { project: ProjectRef, 
/**
 * Name for the project when it does not exist yet.
 */
name: string, stage: string, values: Array<NamedValue>, };

/**
 * A one-time code and how long it stays valid.
 */
export type OneTimeCode = { code: SecretText, 
/**
 * When the next code replaces it.
 */
valid_until: number, 
/**
 * Seconds each code lasts.
 */
period: number, };

/**
 * What the home screen shows.
 */
export type Overview = { projects: number, env_keys: number, 
/**
 * Number of personal items.
 */
items: number, 
/**
 * None while personal items are locked.
 */
weak_passwords: number | null, 
/**
 * None while personal items are locked.
 */
reused_passwords: number | null, last_backup_at: number | null, 
/**
 * Whether the restore drill is due: 6 months after the last one.
 */
drill_due: boolean, 
/**
 * Whether a PIN is set.
 */
has_pin: boolean, 
/**
 * Whether a security key is enrolled.
 */
has_security_key: boolean, 
/**
 * Where the device secret key is kept.
 */
secret_key_place: SecretKeyPlace, };

/**
 * An earlier password, without its value.
 */
export type PastView = { field: string, label: string, replaced_at: number, };

/**
 * See [`crate::Request::PreviewEnvImport`].
 */
export type PreviewEnvImport = { project: string, stage: string, source: EnvSource, };

/**
 * See [`crate::Request::PreviewItemImport`].
 */
export type PreviewItemImport = { 
/**
 * Absolute path of a `.1pux` or `.csv` file.
 */
path: string, };

/**
 * A project with its keys.
 */
export type ProjectDetail = { id: string, name: string, origin: string | null, stages: Array<StageSummary>, keys: Array<MaskedKey>, 
/**
 * Recent runs that used the project's keys, newest first.
 */
runs: Array<RunRecord>, created_at: number, };

/**
 * How a caller names a project.
 */
export type ProjectRef = { "id": string } | { "origin": string };

/**
 * A project in lists.
 */
export type ProjectSummary = { id: string, name: string, origin: string | null, stages: Array<StageSummary>, created_at: number, };

/**
 * Shows that the user is present, for actions that need more than an open session.
 */
export type Proof = { "password": SecretText } | { "pin": SecretText } | { "security_key": SecretText | null };

/**
 * A failed request. The message is written for the user and never holds a secret.
 */
export type ProtoError = { 
/**
 * What kind of failure it is, for the client to act on.
 */
code: ErrorCode, 
/**
 * One plain sentence.
 */
message: string, 
/**
 * When the client may try again, in milliseconds since 1970.
 */
retry_at?: number, };

/**
 * See [`crate::Request::RemovePin`].
 */
export type RemovePin = Record<symbol, never>;

/**
 * See [`crate::Request::RemoveSecurityKey`].
 */
export type RemoveSecurityKey = Record<symbol, never>;

/**
 * Passwords that should be changed.
 */
export type Report = { 
/**
 * Number of passwords checked.
 */
checked: number, weak: Array<WeakPassword>, 
/**
 * Groups of items that share a password.
 */
reused: Array<Array<ReportItem>>, };

/**
 * An item in the report.
 */
export type ReportItem = { id: Id, title: string, subtitle: string, };

/**
 * See [`crate::Request::RestoreBackup`].
 */
export type RestoreBackup = { 
/**
 * Absolute path of the backup file.
 */
path: string, 
/**
 * The key from the recovery kit.
 */
secret_key: SecretText, 
/**
 * The master password the backup was made with.
 */
password: SecretText, };

/**
 * See [`crate::Request::RestoreCopy`].
 */
export type RestoreCopy = { number: number, 
/**
 * When the copy that is meant was written, because a new version shifts the numbers.
 */
written_at: number, 
/**
 * The master password the copy was made with.
 */
password: SecretText, };

/**
 * See [`crate::Request::RevealField`].
 */
export type RevealField = { id: Id, field: string, };

/**
 * See [`crate::Request::RevealKey`].
 */
export type RevealKey = { id: Id, };

/**
 * See [`crate::Request::RevealPast`].
 */
export type RevealPast = { id: Id, 
/**
 * Position in the item's history.
 */
index: number, };

/**
 * A plain value, as the direct result of a reveal or copy.
 */
export type Revealed = { value: SecretText, };

/**
 * See [`crate::Request::RevokeRule`].
 */
export type RevokeRule = { id: Id, };

/**
 * A decision that still applies.
 */
export type RuleInfo = { id: Id, project: string, project_name: string, stage: string, command: CommandScope, root: string, keys: Array<string>, unmasked: boolean, created_at: number, 
/**
 * When an 8 hour rule ends. None for a saved rule.
 */
expires_at: number | null, last_used_at: number | null, };

/**
 * A command that wants values.
 */
export type RunApproval = { command: Array<string>, keys: Array<string>, 
/**
 * What "always allow" and "8 hours" would cover.
 */
scope: CommandScope, 
/**
 * The repository or folder a rule would be tied to.
 */
root: string, 
/**
 * The command asks for its output not to be masked.
 */
unmasked: boolean, 
/**
 * An earlier rule covers the command, and these keys are not in it.
 */
new_keys: Array<string>, };

/**
 * See [`crate::Request::RunEnv`]. The agent finds out the folder and calling program itself.
 */
export type RunEnv = { project: ProjectRef, stage: string, 
/**
 * The command. The first word is the program's absolute path.
 */
command: Array<string>, 
/**
 * The keys it wants. Empty means every key of the stage.
 */
keys: Array<string>, 
/**
 * Leaves out wanted keys that the vault does not have, instead of refusing the run.
 */
allow_missing: boolean, 
/**
 * Asks to run without masking the output.
 */
unmasked: boolean, };

/**
 * A run that was given values.
 */
export type RunRecord = { at: number, stage: string, command: Array<string>, folder: string, keys: Array<string>, };

/**
 * Answer to a run request.
 */
export type RunReply = { "granted": GrantedRun } | { "waiting": Waiting };

/**
 * See [`crate::Request::RunWait`].
 */
export type RunWait = { ticket: Id, };

/**
 * See [`crate::Request::SaveItem`].
 */
export type SaveItem = { 
/**
 * None adds a new item.
 */
id: Id | null, kind: ItemKind, title: string, 
/**
 * Every field, in display order. A field left out is deleted.
 */
fields: Array<FieldInput>, tags: Array<string>, favorite: boolean, };

/**
 * See [`crate::Request::SaveKey`].
 */
export type SaveKey = { project: string, stage: string, name: string, 
/**
 * None keeps the current value.
 */
value: SecretText | null, note: string, 
/**
 * Whether the key must not exist yet.
 */
create: boolean, };

/**
 * See [`crate::Request::SaveRecoveryKit`].
 */
export type SaveRecoveryKit = { 
/**
 * Absolute path of the PDF to write. An existing file is refused.
 */
path: string, 
/**
 * The master password. Not needed in the first 10 minutes after the vault was created.
 */
password: SecretText | null, };

/**
 * The id of a saved item.
 */
export type SavedItem = { id: Id, };

/**
 * Where the device secret key is kept.
 */
export type SecretKeyPlace = "keyring" | "file";

/**
 * A secret string: a password, an env value, a PIN. Wiped when dropped and never printed.
 *
 * It serializes to its plain text, because the vault and the socket both carry it that way, so
 * only serialize it into a buffer that is wiped too ([`to_secret_json`]).
 */
export type SecretText = string;

/**
 * A session on this connection. It ends with the connection or with a full lock.
 */
export type Session = { token: SecretText, };

/**
 * See [`crate::Request::SetFavorite`].
 */
export type SetFavorite = { id: Id, favorite: boolean, };

/**
 * See [`crate::Request::SetPin`]. Needs the master password, because a PIN opens the vault.
 */
export type SetPin = { password: SecretText, pin: SecretText, };

/**
 * What the user can change about locking and backups.
 */
export type Settings = { 
/**
 * Minutes without use before everything locks.
 */
env_idle_minutes: number, 
/**
 * Minutes without use before personal items lock. Never longer than `env_idle_minutes`.
 */
personal_idle_minutes: number, 
/**
 * Hours after a full unlock in which a PIN or security key is enough.
 */
quick_unlock_hours: number, 
/**
 * Lock everything when the screen locks.
 */
lock_on_screen_lock: boolean, 
/**
 * Lock everything when the computer sleeps.
 */
lock_on_suspend: boolean, 
/**
 * Seconds before a copied value leaves the clipboard.
 */
clipboard_seconds: number, 
/**
 * Seconds before a revealed value is hidden again.
 */
reveal_seconds: number, 
/**
 * Where "Back up now" writes.
 */
backup_folder: string | null, };

/**
 * Something that is not imported.
 */
export type SkippedItem = { title: string, reason: string, };

/**
 * A set of values of a project, such as `dev` or `prod`.
 */
export type Stage = { 
/**
 * The stage's name.
 */
name: string, 
/**
 * Every run needs a new approval, and rules cannot be saved.
 */
protected: boolean, };

/**
 * A stage in lists.
 */
export type StageSummary = { name: string, protected: boolean, keys: number, };

/**
 * The lock state. It says nothing about the content of the vault.
 */
export type Status = { 
/**
 * Version of the agent.
 */
version: string, 
/**
 * Changes whenever anything a screen shows may have changed.
 */
revision: number, 
/**
 * State of the vault.
 */
vault: VaultState, 
/**
 * Whether personal items are open.
 */
personal_open: boolean, 
/**
 * Whether the PIN can be used now.
 */
pin_ready: boolean, 
/**
 * Whether a security key can be used now.
 */
security_key_ready: boolean, 
/**
 * When the quick unlock window ends.
 */
quick_unlock_until: number | null, 
/**
 * When env values lock if nothing uses them.
 */
env_locks_at: number | null, 
/**
 * When personal items lock if nothing uses them.
 */
personal_locks_at: number | null, 
/**
 * When the next unlock is accepted after too many failures.
 */
retry_at: number | null, 
/**
 * Number of runs and imports that wait for the user.
 */
waiting: number, 
/**
 * Whether a run waits for the vault to be unlocked.
 */
unlock_wanted: boolean, };

/**
 * How hard a password is to guess.
 */
export type Strength = { 
/**
 * 0 (very weak) to 4 (very strong).
 */
score: number, 
/**
 * How long guessing takes, in words.
 */
crack_time: string, 
/**
 * One suggestion, when there is one.
 */
advice: string | null, };

/**
 * See [`crate::Request::Touch`].
 */
export type Touch = { 
/**
 * Whether the user is looking at personal items.
 */
personal: boolean, };

/**
 * See [`crate::Request::Unlock`].
 */
export type Unlock = { password: SecretText, 
/**
 * Set after the user confirmed that an older vault or a changed device record is fine.
 */
accept_rollback: boolean, };

/**
 * See [`crate::Request::UnlockPin`].
 */
export type UnlockPin = { pin: SecretText, };

/**
 * See [`crate::Request::UnlockSecurityKey`].
 */
export type UnlockSecurityKey = { 
/**
 * The security key's own PIN, when it has one.
 */
key_pin: SecretText | null, };

/**
 * See [`crate::Request::UpdateProject`]. A stage left out is deleted with its keys.
 */
export type UpdateProject = { id: string, name: string, origin: string | null, stages: Array<Stage>, };

/**
 * See [`crate::Request::UpdateSettings`].
 */
export type UpdateSettings = { settings: Settings, };

/**
 * The state of the vault file and its keys.
 */
export type VaultState = "missing" | "damaged" | "locked" | "open";

/**
 * What a held request waits for.
 */
export type WaitReason = "unlock" | "approval";

/**
 * A request that is held until the user acts.
 */
export type Waiting = { ticket: Id, reason: WaitReason, };

/**
 * See [`crate::Request::Watch`].
 */
export type Watch = { 
/**
 * The last revision seen.
 */
revision: number, };

/**
 * An item with a weak password.
 */
export type WeakPassword = { item: ReportItem, strength: Strength, };

/**
 * Introduces the agent.
 */
export type Welcome = { version: string, protocol: number, };

/**
 * A passphrase of random words.
 */
export type WordSpec = { 
/**
 * 3 to 12.
 */
words: number, 
/**
 * Up to 3 characters between the words.
 */
separator: string, capitalize: boolean, 
/**
 * Adds a digit to one of the words.
 */
add_digit: boolean, };

/** Every request of the agent: its arguments and its answer. */
export type Calls = {
  hello: { args: Hello; reply: Welcome };
  status: { args: GetStatus; reply: Status };
  watch: { args: Watch; reply: Status };
  lock: { args: Lock; reply: Done };
  list_keys: { args: ListKeys; reply: Array<KeyListing> };
  run_env: { args: RunEnv; reply: RunReply };
  run_wait: { args: RunWait; reply: RunReply };
  offer_import: { args: OfferImport; reply: ImportReply };
  import_wait: { args: ImportWait; reply: ImportReply };
  strength: { args: CheckStrength; reply: Strength };
  generate: { args: Generate; reply: Generated };
  create_vault: { args: CreateVault; reply: Session };
  unlock: { args: Unlock; reply: Session };
  unlock_pin: { args: UnlockPin; reply: Session };
  unlock_security_key: { args: UnlockSecurityKey; reply: Session };
  restore_backup: { args: RestoreBackup; reply: Session };
  touch: { args: Touch; reply: Done };
  change_password: { args: ChangePassword; reply: Done };
  set_pin: { args: SetPin; reply: Done };
  remove_pin: { args: RemovePin; reply: Done };
  add_security_key: { args: AddSecurityKey; reply: Done };
  remove_security_key: { args: RemoveSecurityKey; reply: Done };
  save_recovery_kit: { args: SaveRecoveryKit; reply: Done };
  drill_done: { args: DrillDone; reply: Done };
  overview: { args: GetOverview; reply: Overview };
  projects: { args: ListProjects; reply: Array<ProjectSummary> };
  project: { args: GetProject; reply: ProjectDetail };
  add_project: { args: AddProject; reply: ProjectSummary };
  update_project: { args: UpdateProject; reply: Done };
  delete_project: { args: DeleteProject; reply: Done };
  save_key: { args: SaveKey; reply: Done };
  delete_key: { args: DeleteKey; reply: Done };
  reveal_key: { args: RevealKey; reply: Revealed };
  preview_env_import: { args: PreviewEnvImport; reply: EnvImportPreview };
  import_env: { args: ImportEnv; reply: EnvImportResult };
  items: { args: ListItems; reply: Array<ItemSummary> };
  item: { args: GetItem; reply: ItemDetail };
  save_item: { args: SaveItem; reply: SavedItem };
  delete_item: { args: DeleteItem; reply: Done };
  set_favorite: { args: SetFavorite; reply: Done };
  reveal_field: { args: RevealField; reply: Revealed };
  reveal_past: { args: RevealPast; reply: Revealed };
  one_time_code: { args: GetOneTimeCode; reply: OneTimeCode };
  report: { args: GetReport; reply: Report };
  preview_item_import: { args: PreviewItemImport; reply: ItemImportPreview };
  import_items: { args: ImportItems; reply: ItemImportResult };
  export: { args: Export; reply: ExportResult };
  approvals: { args: ListApprovals; reply: Array<Approval> };
  decide: { args: Decide; reply: Done };
  rules: { args: ListRules; reply: Array<RuleInfo> };
  revoke_rule: { args: RevokeRule; reply: Done };
  activity: { args: ListActivity; reply: Array<ActivityEntry> };
  settings: { args: GetSettings; reply: Settings };
  update_settings: { args: UpdateSettings; reply: Done };
  back_up_now: { args: BackUpNow; reply: BackupResult };
  copies: { args: ListCopies; reply: Array<CopyInfo> };
  restore_copy: { args: RestoreCopy; reply: Done };
};
