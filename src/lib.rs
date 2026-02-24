//! # tauri-plugin-automation-native
//!
//! Native automation for Tauri apps.
//!
//! Combines OS-level input simulation (real mouse/keyboard events via enigo/CGEvent)
//! with native WKWebView screenshots — all on a single HTTP server.
//!
//! Solves the `isTrusted=false` problem: React 19's root-level event delegation
//! drops JS-simulated DOM events (`element.click()`, `dispatchEvent`), especially
//! on framer-motion wrapped elements. macOS WKWebView has no CDP or native
//! WebDriver, so the only way to produce `isTrusted=true` events is OS-level
//! input simulation via CGEvent (enigo).
//!
//! ## Architecture
//!
//! 1. HTTP server on `127.0.0.1:21987` (configurable)
//! 2. JS eval with callback bridge (eval → IPC → mpsc channel → return value)
//! 3. Viewport CSS coordinates → screen logical coordinates
//! 4. Real OS mouse/keyboard events via enigo (CGEvent on macOS)
//! 5. Native WKWebView.takeSnapshot for pixel-perfect Retina screenshots
//!
//! ## Usage
//!
//! ```rust,no_run
//! let mut builder = tauri::Builder::default();
//!
//! #[cfg(debug_assertions)]
//! {
//!     builder = builder.plugin(tauri_plugin_automation_native::init());
//! }
//! ```
//!
//! Then interact via HTTP:
//! ```bash
//! curl -s -X POST http://127.0.0.1:21987/click -d '{"selector":"button.start"}'
//! curl -s http://127.0.0.1:21987/screenshot -o screenshot.png
//! ```

#[cfg(target_os = "macos")]
#[macro_use]
extern crate objc;

mod coords;
mod input;
mod query;
mod screenshot;
mod server;
mod types;

use tauri::{
    plugin::{Builder as PluginBuilder, TauriPlugin},
    Manager, Runtime, State,
};

pub use query::AutomationNativeState;

const DEFAULT_PORT: u16 = 21990;
const DEFAULT_HOST: &str = "127.0.0.1";

/// Configuration for the automation native plugin.
#[derive(Debug, Clone)]
pub struct Config {
    /// Host to bind to. Default: `127.0.0.1`
    pub host: String,
    /// Port to listen on. Default: `21987`
    pub port: u16,
    /// Name of the webview window to target. Default: `main`
    pub window_label: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            host: DEFAULT_HOST.to_string(),
            port: DEFAULT_PORT,
            window_label: "main".to_string(),
        }
    }
}

// ── Tauri IPC command: receives JS eval results from the bridge ────

#[tauri::command]
async fn resolve<R: Runtime>(
    _app: tauri::AppHandle<R>,
    state: State<'_, AutomationNativeState>,
    id: String,
    result: Option<serde_json::Value>,
) -> Result<(), ()> {
    if let Ok(mut pending) = state.pending.lock() {
        if let Some(tx) = pending.remove(&id) {
            let _ = tx.send(result.unwrap_or(serde_json::Value::Null));
        }
    }
    Ok(())
}

// ── Plugin entry points ────────────────────────────────────────────

/// Initialize the plugin with default config.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    init_with(Config::default())
}

/// Initialize the plugin with custom config.
pub fn init_with<R: Runtime>(config: Config) -> TauriPlugin<R> {
    PluginBuilder::new("automation-native")
        .invoke_handler(tauri::generate_handler![resolve])
        .js_init_script(include_str!("init.js").to_string())
        .setup(move |app, _api| {
            // Debug-only by default: skip in release unless feature is set
            #[cfg(not(feature = "release"))]
            if !cfg!(debug_assertions) {
                return Ok(());
            }

            // Register state for the IPC callback bridge
            app.manage(AutomationNativeState::new());

            // Grant IPC permissions dynamically
            app.add_capability(
                tauri::ipc::CapabilityBuilder::new("automation-native")
                    .local(true)
                    .window("*")
                    .permission("automation-native:default"),
            )?;

            let app_handle = app.clone();
            let addr = format!("{}:{}", config.host, config.port);

            std::thread::spawn(move || {
                let s = match tiny_http::Server::http(&addr) {
                    Ok(s) => s,
                    Err(e) => {
                        log::warn!("[automation-native] failed to start on {addr}: {e}");
                        return;
                    }
                };
                log::info!("[automation-native] listening on http://{addr}");

                server::serve_loop(s, app_handle, config.window_label);
            });

            Ok(())
        })
        .build()
}
