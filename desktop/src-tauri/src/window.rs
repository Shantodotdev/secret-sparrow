//! The one window: what it may load, how it closes, and where it was last.

use crate::tray;
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf, time::Duration};
use tauri::{
    AppHandle, Manager, PhysicalPosition, PhysicalSize, Url, UserAttentionType, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder, WindowEvent, webview::NewWindowResponse, window::Color,
};

const LABEL: &str = "main";
const BACKGROUND: Color = Color(0x08, 0x09, 0x0b, 0xff);
const DEFAULT_SIZE: (f64, f64) = (1280.0, 820.0);
const SMALLEST_SIZE: (f64, f64) = (1024.0, 700.0);
const MAX_STATE_LEN: u64 = 4096;

/// Keeps a release page from offering reload, printing, zoom or the context menu.
#[cfg(not(debug_assertions))]
const QUIET_PAGE: &str = "
addEventListener('contextmenu', (event) => event.preventDefault(), true);
addEventListener('keydown', (event) => {
  const key = event.key.toLowerCase();
  if (key === 'f5' || (event.ctrlKey && ['r', 'p', '+', '-', '=', '0'].includes(key))) {
    event.preventDefault();
  }
}, true);
";

/// The window's place on screen, in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
struct Place {
    width: u32,
    height: u32,
    x: i32,
    y: i32,
    maximized: bool,
}

/// Creates the window. A hidden one is shown by the tray, a second start or a waiting request.
pub fn create(app: &AppHandle, hidden: bool) -> tauri::Result<()> {
    let dev_url = if tauri::is_dev() { app.config().build.dev_url.clone() } else { None };
    let builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html".into()))
        .title("Secret Sparrow")
        .inner_size(DEFAULT_SIZE.0, DEFAULT_SIZE.1)
        .min_inner_size(SMALLEST_SIZE.0, SMALLEST_SIZE.1)
        .background_color(BACKGROUND)
        .visible(false)
        .on_navigation(move |url| is_own(url, dev_url.as_ref()))
        .on_new_window(|_, _| NewWindowResponse::Deny);
    #[cfg(not(debug_assertions))]
    let builder = builder.initialization_script(QUIET_PAGE);
    let window = builder.build()?;

    restore(&window);
    if !hidden {
        window.show()?;
    }

    let app = app.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            tauri::async_runtime::spawn(close(app.clone()));
        }
    });

    Ok(())
}

/// Whether an address belongs to the app's own page.
fn is_own(url: &Url, dev_url: Option<&Url>) -> bool {
    let bundled = url.scheme() == "tauri" && url.host_str() == Some("localhost");
    bundled || dev_url.is_some_and(|dev| dev.origin() == url.origin())
}

/// Hides to the tray. Without a tray there would be no way back, so the app quits instead.
async fn close(app: AppHandle) {
    remember(&app);
    if tray::usable(&app).await {
        if let Some(window) = app.get_webview_window(LABEL) {
            report(window.hide());
        }
    } else {
        app.exit(0);
    }
}

/// Shows a window that started hidden when no tray appears, minimized so it can be found.
pub async fn stay_reachable(app: AppHandle) {
    // At login the desktop's tray can come up after the app.
    for _ in 0..10 {
        tokio::time::sleep(Duration::from_secs(1)).await;
        if tray::usable(&app).await {
            return;
        }
    }
    if let Some(window) = app.get_webview_window(LABEL) {
        report(window.minimize());
        report(window.show());
    }
}

/// Brings the window to the front.
pub fn show(app: &AppHandle) {
    let Some(window) = app.get_webview_window(LABEL) else { return };
    report(window.show());
    report(window.unminimize());
    report(window.set_focus());
}

/// Brings the window up for a request that waits.
pub fn call_for_attention(app: &AppHandle) {
    show(app);
    if let Some(window) = app.get_webview_window(LABEL) {
        report(window.request_user_attention(Some(UserAttentionType::Critical)));
    }
}

/// A window manager may refuse any of these, and the app carries on.
fn report(result: tauri::Result<()>) {
    if let Err(error) = result {
        eprintln!("secret-sparrow: the window could not be changed: {error}");
    }
}

fn state_file(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|folder| folder.join("window.json"))
}

/// Saves where the window is. Losing this is harmless, so failures are ignored.
pub fn remember(app: &AppHandle) {
    let (Some(window), Some(path)) = (app.get_webview_window(LABEL), state_file(app)) else {
        return;
    };
    if !window.is_visible().unwrap_or(false) || window.is_minimized().unwrap_or(true) {
        return;
    }
    let maximized = window.is_maximized().unwrap_or(false);
    let (Ok(size), Ok(at)) = (window.inner_size(), window.outer_position()) else { return };

    let place = Place { width: size.width, height: size.height, x: at.x, y: at.y, maximized };
    if let (Ok(text), Some(folder)) = (serde_json::to_vec(&place), path.parent())
        && fs::create_dir_all(folder).is_ok()
    {
        let _ = ssp_core::files::write_atomic(&path, &text);
    }
}

fn restore(window: &WebviewWindow) {
    let Some(path) = state_file(window.app_handle()) else { return };
    let Some(place) =
        ssp_core::files::read_limited(&path, MAX_STATE_LEN).ok().and_then(|text| parse(&text))
    else {
        return;
    };

    report(window.set_size(PhysicalSize::new(place.width, place.height)));
    // A position on a screen that is gone would put the window out of reach.
    let on_screen = window.available_monitors().is_ok_and(|monitors| {
        monitors.iter().any(|monitor| {
            let (at, size) = (monitor.position(), monitor.size());
            holds((at.x, at.y), (size.width, size.height), (place.x, place.y))
        })
    });
    if on_screen {
        report(window.set_position(PhysicalPosition::new(place.x, place.y)));
    }
    if place.maximized {
        report(window.maximize());
    }
}

fn parse(text: &[u8]) -> Option<Place> {
    let place: Place = serde_json::from_slice(text).ok()?;
    let sane = |value: u32| (1..=20_000).contains(&value);

    (sane(place.width) && sane(place.height)).then_some(place)
}

fn holds(at: (i32, i32), size: (u32, u32), point: (i32, i32)) -> bool {
    let inside = |start: i32, length: u32, value: i32| {
        value >= start && i64::from(value) < i64::from(start) + i64::from(length)
    };

    inside(at.0, size.0, point.0) && inside(at.1, size.1, point.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_apps_own_page_loads() {
        let url = |text: &str| Url::parse(text).unwrap();
        let dev = url("http://127.0.0.1:5188");

        assert!(is_own(&url("tauri://localhost/items"), None));
        assert!(is_own(&url("http://127.0.0.1:5188/items"), Some(&dev)));
        for other in [
            "http://127.0.0.1:5188/",
            "https://example.com/",
            "tauri://example.com/",
            "file:///etc/passwd",
            "data:text/html,invented",
        ] {
            assert!(!is_own(&url(other), None), "{other}");
        }
    }

    #[test]
    fn a_damaged_or_absurd_window_file_is_ignored() {
        assert!(parse(b"{").is_none());
        assert!(parse(br#"{"width":0,"height":700,"x":0,"y":0,"maximized":false}"#).is_none());
        assert!(parse(br#"{"width":1280,"height":820,"x":5,"y":5,"maximized":false}"#).is_some());
    }

    #[test]
    fn a_position_off_every_screen_is_refused() {
        assert!(holds((0, 0), (1920, 1080), (100, 100)));
        assert!(!holds((0, 0), (1920, 1080), (1920, 100)));
        assert!(!holds((0, 0), (1920, 1080), (-5000, 100)));
    }
}
