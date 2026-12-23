//! One command for each thing the page may ask. There is no command that takes a request by
//! name, so a request that is not listed here cannot be sent.

use crate::{
    agent::{Agent, AgentState},
    autostart,
    clipboard::Copier,
    hook::{self, HookStatus},
};
use serde::{Deserialize, Deserializer, Serialize, de::Error as _};
use ssp_core::model::Settings;
use ssp_proto::{ErrorCode, ProtoError, SecretText, types::*};
use std::{path::PathBuf, sync::Arc};
use tauri::{AppHandle, Manager, State, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder, FilePath};

/// A command's arguments. A mistake in them is reported without quoting what was sent, which
/// may be a secret.
pub struct Args<T>(T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Args<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        T::deserialize(deserializer)
            .map(Self)
            .map_err(|_| D::Error::custom("the arguments are not understood"))
    }
}

/// The programs installed next to this one.
pub struct Programs(pub Option<PathBuf>);

/// Commands that hand a request to the agent with this app's session.
macro_rules! session {
    ($($name:ident($args:ty) -> $reply:ty;)*) => {$(
        #[tauri::command]
        pub async fn $name(
            agent: State<'_, Arc<Agent>>,
            args: Args<$args>,
        ) -> Result<$reply, ProtoError> {
            agent.call(args.0).await
        }
    )*};
}

/// Commands that need no session.
macro_rules! plain {
    ($($name:ident($args:ty) -> $reply:ty;)*) => {$(
        #[tauri::command]
        pub async fn $name(
            agent: State<'_, Arc<Agent>>,
            args: Args<$args>,
        ) -> Result<$reply, ProtoError> {
            agent.plain(args.0).await
        }
    )*};
}

/// Commands that open a session. The token stays here.
macro_rules! opening {
    ($($name:ident($args:ty) via $open:ident;)*) => {$(
        #[tauri::command]
        pub async fn $name(
            agent: State<'_, Arc<Agent>>,
            args: Args<$args>,
        ) -> Result<Done, ProtoError> {
            agent.$open(args.0).await.map(|()| Done {})
        }
    )*};
}

plain! {
    strength(CheckStrength) -> Strength;
    generate(Generate) -> Generated;
}

opening! {
    create_vault(CreateVault) via open;
    unlock(Unlock) via open;
    unlock_pin(UnlockPin) via open;
    unlock_security_key(UnlockSecurityKey) via open;
    restore_backup(RestoreBackup) via open_in_session;
}

session! {
    touch(Touch) -> Done;
    change_password(ChangePassword) -> Done;
    set_pin(SetPin) -> Done;
    remove_pin(RemovePin) -> Done;
    add_security_key(AddSecurityKey) -> Done;
    remove_security_key(RemoveSecurityKey) -> Done;
    save_recovery_kit(SaveRecoveryKit) -> Done;
    drill_done(DrillDone) -> Done;
    overview(GetOverview) -> Overview;
    projects(ListProjects) -> Vec<ProjectSummary>;
    project(GetProject) -> ProjectDetail;
    add_project(AddProject) -> ProjectSummary;
    update_project(UpdateProject) -> Done;
    delete_project(DeleteProject) -> Done;
    save_key(SaveKey) -> Done;
    delete_key(DeleteKey) -> Done;
    reveal_key(RevealKey) -> Revealed;
    preview_env_import(PreviewEnvImport) -> EnvImportPreview;
    import_env(ImportEnv) -> EnvImportResult;
    items(ListItems) -> Vec<ItemSummary>;
    item(GetItem) -> ItemDetail;
    save_item(SaveItem) -> SavedItem;
    delete_item(DeleteItem) -> Done;
    set_favorite(SetFavorite) -> Done;
    reveal_field(RevealField) -> Revealed;
    reveal_past(RevealPast) -> Revealed;
    one_time_code(GetOneTimeCode) -> OneTimeCode;
    report(GetReport) -> Report;
    preview_item_import(PreviewItemImport) -> ItemImportPreview;
    import_items(ImportItems) -> ItemImportResult;
    export(Export) -> ExportResult;
    approvals(ListApprovals) -> Vec<Approval>;
    decide(Decide) -> Done;
    rules(ListRules) -> Vec<RuleInfo>;
    revoke_rule(RevokeRule) -> Done;
    activity(ListActivity) -> Vec<ActivityEntry>;
    settings(GetSettings) -> Settings;
    update_settings(UpdateSettings) -> Done;
    back_up_now(BackUpNow) -> BackupResult;
    copies(ListCopies) -> Vec<CopyInfo>;
    restore_copy(RestoreCopy) -> Done;
}

#[tauri::command]
pub async fn agent_state(agent: State<'_, Arc<Agent>>) -> Result<AgentState, ProtoError> {
    Ok(agent.state().await)
}

#[tauri::command]
pub async fn status(agent: State<'_, Arc<Agent>>) -> Result<Status, ProtoError> {
    agent.status().await
}

#[tauri::command]
pub async fn lock(
    agent: State<'_, Arc<Agent>>,
    copier: State<'_, Arc<Copier>>,
) -> Result<Done, ProtoError> {
    copier.clear();
    agent.lock().await.map(|()| Done {})
}

// --- Clipboard ---

/// What a copy did. The value itself never reaches the page.
#[derive(Serialize)]
pub struct Copied {
    clears_at: i64,
}

/// A value the page already shows.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CopyText {
    text: SecretText,
}

/// Puts a value on the clipboard for as long as the settings say.
async fn put(
    agent: &Agent,
    copier: &Arc<Copier>,
    value: &SecretText,
) -> Result<Copied, ProtoError> {
    let seconds = match agent.call(GetSettings {}).await {
        Ok(settings) => settings.clipboard_seconds,
        // Without a session, as at the first run, the generator can still be copied from.
        Err(error) if error.code.wants_unlock() => Settings::default().clipboard_seconds,
        Err(error) => return Err(error),
    };

    copier.copy_for(value, seconds).map(|clears_at| Copied { clears_at })
}

/// Commands that copy a value fetched from the agent.
macro_rules! copying {
    ($($name:ident($args:ty) takes $field:ident;)*) => {$(
        #[tauri::command]
        pub async fn $name(
            agent: State<'_, Arc<Agent>>,
            copier: State<'_, Arc<Copier>>,
            args: Args<$args>,
        ) -> Result<Copied, ProtoError> {
            let value = agent.call(args.0).await?.$field;
            put(&agent, &copier, &value).await
        }
    )*};
}

copying! {
    copy_key(RevealKey) takes value;
    copy_field(RevealField) takes value;
    copy_past(RevealPast) takes value;
    copy_one_time_code(GetOneTimeCode) takes code;
}

#[tauri::command]
pub async fn copy_text(
    agent: State<'_, Arc<Agent>>,
    copier: State<'_, Arc<Copier>>,
    args: Args<CopyText>,
) -> Result<Copied, ProtoError> {
    put(&agent, &copier, &args.0.text).await
}

// --- Pickers ---

/// Which files the picker offers.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    Backup,
    Env,
    Items,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PickFile {
    kind: FileKind,
}

fn picker(window: &WebviewWindow) -> FileDialogBuilder<tauri::Wry> {
    window.dialog().file().set_parent(window)
}

/// Waits for the picker without blocking a thread of the runtime.
async fn picked(
    open: impl FnOnce(Box<dyn FnOnce(Option<FilePath>) + Send>),
) -> Result<Option<String>, ProtoError> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    open(Box::new(move |path| {
        // The receiver is only gone when the app is closing.
        let _ = sender.send(path);
    }));

    let invalid = || ProtoError::new(ErrorCode::Invalid, "that path cannot be used");
    match receiver.await {
        Ok(Some(path)) => {
            let path = path.into_path().map_err(|_| invalid())?;
            path.into_os_string().into_string().map(Some).map_err(|_| invalid())
        }
        _ => Ok(None),
    }
}

#[tauri::command]
pub async fn pick_file(
    window: WebviewWindow,
    args: Args<PickFile>,
) -> Result<Option<String>, ProtoError> {
    let dialog = match args.0.kind {
        FileKind::Backup => picker(&window).add_filter("Secret Sparrow backup", &["ssv"]),
        // Env files have any name. GTK shows hidden ones after Ctrl+H.
        FileKind::Env => picker(&window),
        FileKind::Items => picker(&window).add_filter("1Password or CSV", &["1pux", "csv"]),
    };

    picked(|done| dialog.pick_file(done)).await
}

#[tauri::command]
pub async fn pick_folder(window: WebviewWindow) -> Result<Option<String>, ProtoError> {
    picked(|done| picker(&window).pick_folder(done)).await
}

#[tauri::command]
pub async fn pick_kit_path(window: WebviewWindow) -> Result<Option<String>, ProtoError> {
    let dialog = picker(&window)
        .add_filter("PDF", &["pdf"])
        .set_file_name("secret-sparrow-recovery-kit.pdf");

    picked(|done| dialog.save_file(done)).await
}

// --- The computer ---

fn config_folder(app: &AppHandle) -> Result<PathBuf, ProtoError> {
    app.path()
        .config_dir()
        .map_err(|_| ProtoError::new(ErrorCode::Io, "there is no configuration folder"))
}

#[tauri::command]
pub async fn autostart(app: AppHandle) -> Result<bool, ProtoError> {
    Ok(autostart::enabled(&config_folder(&app)?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetAutostart {
    enabled: bool,
}

#[tauri::command]
pub async fn set_autostart(app: AppHandle, args: Args<SetAutostart>) -> Result<Done, ProtoError> {
    autostart::set(&config_folder(&app)?, args.0.enabled)
        .map_err(|_| ProtoError::new(ErrorCode::Io, "the autostart entry could not be changed"))?;

    Ok(Done {})
}

#[tauri::command]
pub async fn hook_status(programs: State<'_, Programs>) -> Result<HookStatus, ProtoError> {
    hook::run(programs.0.as_deref(), hook::Action::Status).await
}

#[tauri::command]
pub async fn install_hook(programs: State<'_, Programs>) -> Result<HookStatus, ProtoError> {
    hook::run(programs.0.as_deref(), hook::Action::Install).await
}

#[tauri::command]
pub async fn remove_hook(programs: State<'_, Programs>) -> Result<HookStatus, ProtoError> {
    hook::run(programs.0.as_deref(), hook::Action::Remove).await
}

/// Versions, and where the vault is.
#[derive(Serialize)]
pub struct AppInfo {
    version: &'static str,
    vault_path: String,
}

#[tauri::command]
pub async fn app_info(app: AppHandle) -> Result<AppInfo, ProtoError> {
    let data = app
        .path()
        .data_dir()
        .map_err(|_| ProtoError::new(ErrorCode::Io, "there is no data folder"))?;
    let vault = data.join("secret-sparrow").join("vault.ssv");

    Ok(AppInfo { version: env!("CARGO_PKG_VERSION"), vault_path: vault.display().to_string() })
}
