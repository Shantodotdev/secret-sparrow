//! Puts the app together: its state, commands, window, tray and lifetime.

use crate::{
    agent::{Agent, View},
    clipboard::Copier,
    commands::{self, Programs},
    tray::{self, Tray},
    window,
};
use ssp_proto::types::{Status, VaultState};
use std::{path::PathBuf, sync::Arc};
use tauri::{AppHandle, Emitter, Manager, RunEvent};

/// Builds the app and runs its event loop.
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    // Fails here, not later, when there is no private place for the socket.
    let socket = ssp_proto::path::socket_path()?;
    let programs = std::env::current_exe()?.parent().map(PathBuf::from);
    let hidden = std::env::args_os().any(|argument| argument == "--hidden");
    let agent = Arc::new(Agent::new(socket, programs.clone()));

    let app = tauri::Builder::default()
        // First, so a second start ends before it does anything else.
        .plugin(tauri_plugin_single_instance::init(|app, arguments, _| {
            if !arguments.iter().any(|argument| argument == "--hidden") {
                window::show(app);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .manage(agent.clone())
        .manage(Arc::new(Copier::<crate::clipboard::SystemBoard>::default()))
        .manage(Programs(programs))
        .invoke_handler(tauri::generate_handler![
            commands::agent_state,
            commands::status,
            commands::lock,
            commands::strength,
            commands::generate,
            commands::create_vault,
            commands::unlock,
            commands::unlock_pin,
            commands::unlock_security_key,
            commands::restore_backup,
            commands::touch,
            commands::change_password,
            commands::set_pin,
            commands::remove_pin,
            commands::add_security_key,
            commands::remove_security_key,
            commands::save_recovery_kit,
            commands::drill_done,
            commands::overview,
            commands::projects,
            commands::project,
            commands::add_project,
            commands::update_project,
            commands::delete_project,
            commands::save_key,
            commands::delete_key,
            commands::reveal_key,
            commands::preview_env_import,
            commands::import_env,
            commands::items,
            commands::item,
            commands::save_item,
            commands::delete_item,
            commands::set_favorite,
            commands::reveal_field,
            commands::reveal_past,
            commands::one_time_code,
            commands::report,
            commands::preview_item_import,
            commands::import_items,
            commands::export,
            commands::approvals,
            commands::decide,
            commands::rules,
            commands::revoke_rule,
            commands::activity,
            commands::settings,
            commands::update_settings,
            commands::back_up_now,
            commands::copies,
            commands::restore_copy,
            commands::copy_key,
            commands::copy_field,
            commands::copy_past,
            commands::copy_one_time_code,
            commands::copy_text,
            commands::pick_file,
            commands::pick_folder,
            commands::pick_kit_path,
            commands::autostart,
            commands::set_autostart,
            commands::hook_status,
            commands::install_hook,
            commands::remove_hook,
            commands::app_info,
        ])
        .setup(move |app| {
            window::create(app.handle(), hidden)?;
            app.manage(Tray::create(app.handle()));
            if hidden {
                tauri::async_runtime::spawn(window::stay_reachable(app.handle().clone()));
            }

            tauri::async_runtime::spawn(follow(app.handle().clone(), agent.subscribe()));
            tauri::async_runtime::spawn(agent.clone().watch());
            tauri::async_runtime::spawn(quit_on_signal(app.handle().clone()));

            Ok(())
        })
        .build(tauri::generate_context!())?;

    app.run(|app, event| {
        if let RunEvent::Exit = event {
            app.state::<Arc<Copier>>().clear();
            window::remember(app);
        }
    });

    Ok(())
}

/// A logout ends the app like Quit does, so the clipboard is cleared.
async fn quit_on_signal(app: AppHandle) {
    use tokio::signal::unix::{SignalKind, signal};

    let (Ok(mut term), Ok(mut interrupt)) =
        (signal(SignalKind::terminate()), signal(SignalKind::interrupt()))
    else {
        return;
    };
    tokio::select! {
        _ = term.recv() => {}
        _ = interrupt.recv() => {}
    }
    app.exit(0);
}

/// Acts on every change of the agent: the page, the tray, the clipboard and the window.
async fn follow(app: AppHandle, mut views: tokio::sync::watch::Receiver<Option<View>>) {
    let mut before: Option<Status> = None;
    let mut told = None;

    while views.changed().await.is_ok() {
        let Some(view) = views.borrow_and_update().clone() else { continue };
        let now = view.status.as_ref();

        if closed(before.as_ref(), now) {
            app.state::<Arc<Copier>>().clear();
        }
        if wants_the_user(before.as_ref(), now) {
            window::call_for_attention(&app);
        }
        tray::show_state(&app, now);

        let state = view.page_state();
        if told.as_ref() != Some(&state) {
            if app.emit("agent-state", &state).is_err() {
                eprintln!("secret-sparrow: the page could not be told the agent's state");
            }
            told = Some(state);
        }

        before = view.status;
    }
}

/// Whether the vault was open and no longer is, also when the agent went away.
fn closed(before: Option<&Status>, now: Option<&Status>) -> bool {
    let open = |status: Option<&Status>| status.is_some_and(|s| s.vault == VaultState::Open);
    open(before) && !open(now)
}

/// Whether a new request waits for the user, or a run now waits for an unlock.
fn wants_the_user(before: Option<&Status>, now: Option<&Status>) -> bool {
    let Some(now) = now else { return false };
    let waiting = before.map_or(0, |status| status.waiting);
    let wanted = before.is_some_and(|status| status.unlock_wanted);

    now.waiting > waiting || (now.unlock_wanted && !wanted)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(vault: VaultState, waiting: u32, unlock_wanted: bool) -> Status {
        Status {
            version: "0.1.0".into(),
            revision: 1,
            vault,
            personal_open: false,
            pin_ready: false,
            security_key_ready: false,
            quick_unlock_until: None,
            env_locks_at: None,
            personal_locks_at: None,
            retry_at: None,
            waiting,
            unlock_wanted,
        }
    }

    #[test]
    fn a_lock_or_a_lost_agent_closes_the_vault() {
        let open = status(VaultState::Open, 0, false);
        let locked = status(VaultState::Locked, 0, false);

        assert!(closed(Some(&open), Some(&locked)));
        assert!(closed(Some(&open), None));
        assert!(!closed(Some(&locked), Some(&open)));
        assert!(!closed(None, Some(&locked)));
    }

    #[test]
    fn only_something_new_calls_for_the_user() {
        let quiet = status(VaultState::Open, 0, false);
        let one = status(VaultState::Open, 1, false);
        let wanted = status(VaultState::Locked, 0, true);

        assert!(wants_the_user(None, Some(&one)));
        assert!(wants_the_user(Some(&quiet), Some(&one)));
        assert!(wants_the_user(Some(&quiet), Some(&wanted)));
        assert!(!wants_the_user(Some(&one), Some(&one)));
        assert!(!wants_the_user(Some(&one), Some(&quiet)));
        assert!(!wants_the_user(Some(&wanted), Some(&wanted)));
    }
}
