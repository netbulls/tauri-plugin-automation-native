use std::collections::HashMap;
use std::sync::Mutex;

use serde_json::Value;
use tauri::Runtime;

/// Manages pending JS eval callbacks.
///
/// Pattern: generate UUID → store mpsc::Sender in HashMap → wrap JS with callback →
/// eval in webview → JS calls __AUTOMATION_NATIVE__.resolve(id, result) → IPC → resolve
/// command sends value through channel → HTTP thread recv_timeout gets result.
pub struct AutomationNativeState {
    pub pending: Mutex<HashMap<String, std::sync::mpsc::Sender<Value>>>,
}

impl AutomationNativeState {
    pub fn new() -> Self {
        Self {
            pending: Mutex::new(HashMap::new()),
        }
    }
}

/// Execute JS in the webview and return the result via the callback bridge.
///
/// The script should be a JS expression (not wrapped in function()).
/// This wraps it: `(function(){ try { var __r = (<script>); __AUTOMATION_NATIVE__.resolve(id, __r) } catch(e) { ... } })()`
pub fn eval_js_with_result<R: Runtime>(
    window: &tauri::WebviewWindow<R>,
    state: &AutomationNativeState,
    script: &str,
    timeout: std::time::Duration,
) -> Result<Value, String> {
    let id = uuid::Uuid::new_v4().to_string();
    let (tx, rx) = std::sync::mpsc::channel();

    state
        .pending
        .lock()
        .map_err(|e| format!("lock: {e}"))?
        .insert(id.clone(), tx);

    let wrapped = format!(
        "(function(){{try{{var __r=({script});window.__AUTOMATION_NATIVE__.resolve(\"{id}\",__r)}}catch(__e){{window.__AUTOMATION_NATIVE__.resolve(\"{id}\",{{error:__e.name,message:__e.message,stacktrace:__e.stack||\"\"}})}}}})()",
        script = script,
        id = id,
    );

    window.eval(&wrapped).map_err(|e| {
        state.pending.lock().ok().map(|mut m| m.remove(&id));
        format!("eval: {e}")
    })?;

    match rx.recv_timeout(timeout) {
        Ok(value) => {
            // Check for JS errors
            if let Some(obj) = value.as_object() {
                if obj.contains_key("error") && obj.contains_key("message") {
                    let msg = obj
                        .get("message")
                        .and_then(|m| m.as_str())
                        .unwrap_or("script error");
                    return Err(format!("js error: {msg}"));
                }
            }
            Ok(value)
        }
        Err(_) => {
            state.pending.lock().ok().map(|mut m| m.remove(&id));
            Err("eval timed out".into())
        }
    }
}
