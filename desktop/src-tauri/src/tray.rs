//! The tray icon, which shows the lock state.

use crate::{agent::Agent, clipboard::Copier, window};
use ssp_proto::types::{Status, VaultState};
use std::{panic, sync::Arc};
use tauri::{
    AppHandle, Manager,
    image::Image,
    include_image,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{TrayIcon, TrayIconBuilder},
};

const LOCKED: Image<'static> = include_image!("icons/tray-locked.png");
const OPEN: Image<'static> = include_image!("icons/tray-open.png");

struct Parts {
    icon: TrayIcon,
    state: MenuItem<tauri::Wry>,
    lock: MenuItem<tauri::Wry>,
}

/// The tray icon, or nothing when the desktop's tray library is missing.
pub struct Tray(Option<Parts>);

impl Tray {
    /// Puts the icon in the tray.
    pub fn create(app: &AppHandle) -> Self {
        // The tray library is loaded at run time and panics when it is not installed.
        let built = panic::catch_unwind(panic::AssertUnwindSafe(|| build(app)));
        match built {
            Ok(Ok(parts)) => Self(Some(parts)),
            _ => {
                eprintln!("secret-sparrow: there is no tray, so closing the window quits");
                Self(None)
            }
        }
    }
}

fn build(app: &AppHandle) -> tauri::Result<Parts> {
    let open = MenuItem::with_id(app, "open", "Open", true, None::<&str>)?;
    let state = MenuItem::with_id(app, "state", label(None), false, None::<&str>)?;
    let lock = MenuItem::with_id(app, "lock", "Lock now", false, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let line = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &state, &lock, &line, &quit])?;

    let icon = TrayIconBuilder::with_id("main")
        .icon(LOCKED)
        .tooltip("Secret Sparrow")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => {
                window::show(app);
                let agent = app.state::<Arc<Agent>>().inner().clone();
                // Also the retry when the agent stopped.
                tauri::async_runtime::spawn(async move { agent.status().await });
            }
            "lock" => {
                app.state::<Arc<Copier>>().clear();
                let agent = app.state::<Arc<Agent>>().inner().clone();
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    if agent.lock().await.is_err() {
                        // The user has to see that nothing was locked.
                        window::show(&app);
                    }
                });
            }
            "quit" => {
                window::remember(app);
                app.exit(0);
            }
            _ => {}
        })
        .build(app)?;

    Ok(Parts { icon, state, lock })
}

/// Makes the icon and menu match the agent's real state.
pub fn show_state(app: &AppHandle, status: Option<&Status>) {
    let Some(parts) = &app.state::<Tray>().0 else { return };
    let open = status.is_some_and(|status| status.vault == VaultState::Open);

    let changed = parts
        .icon
        .set_icon(Some(if open { OPEN } else { LOCKED }))
        .and_then(|()| parts.state.set_text(label(status)))
        .and_then(|()| parts.lock.set_enabled(open));
    if let Err(error) = changed {
        eprintln!("secret-sparrow: the tray could not be changed: {error}");
    }
}

fn label(status: Option<&Status>) -> &'static str {
    let Some(status) = status else { return "Agent not running" };
    match status.vault {
        VaultState::Missing => "No vault yet",
        VaultState::Damaged => "Vault damaged",
        VaultState::Locked => "Locked",
        VaultState::Open if status.personal_open => "Unlocked",
        VaultState::Open => "Unlocked, personal items locked",
    }
}

/// Whether the icon can be seen, which needs a desktop that shows tray icons.
pub async fn usable(app: &AppHandle) -> bool {
    app.state::<Tray>().0.is_some() && has_host().await.unwrap_or(false)
}

async fn has_host() -> zbus::Result<bool> {
    let bus = zbus::Connection::session().await?;
    let watcher = zbus::Proxy::new(
        &bus,
        "org.kde.StatusNotifierWatcher",
        "/StatusNotifierWatcher",
        "org.kde.StatusNotifierWatcher",
    )
    .await?;

    watcher.get_property("IsStatusNotifierHostRegistered").await
}
