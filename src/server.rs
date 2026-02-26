use std::sync::OnceLock;
use std::time::Duration;

use serde_json::{json, Value};
use tauri::{Manager, Runtime};

use crate::coords::viewport_to_screen;
use crate::input::{parse_button, parse_key, InputSimulator};
use crate::query::{eval_js_with_result, AutomationNativeState};
use crate::screenshot::take_screenshot;
use crate::types::*;

const EVAL_TIMEOUT: Duration = Duration::from_secs(10);
const DOCS: &str = include_str!("docs.md");

/// Main HTTP server loop. Runs on a dedicated std::thread.
///
/// Enigo is created here (not Send on macOS — must live on the same thread).
/// Window is resolved lazily via OnceLock on first request.
pub fn serve_loop<R: Runtime>(
    server: tiny_http::Server,
    app_handle: tauri::AppHandle<R>,
    window_label: String,
) {
    let window_cell: OnceLock<tauri::WebviewWindow<R>> = OnceLock::new();

    let mut input = match InputSimulator::new() {
        Ok(i) => i,
        Err(e) => {
            log::error!("[automation-native] failed to init enigo: {e}");
            return;
        }
    };

    loop {
        let mut request = match server.recv_timeout(Duration::from_millis(500)) {
            Ok(Some(r)) => r,
            Ok(None) | Err(_) => continue,
        };

        // Lazy window lookup
        let window = match window_cell.get() {
            Some(w) => w,
            None => match app_handle.get_webview_window(&window_label) {
                Some(w) => {
                    let _ = window_cell.set(w);
                    window_cell.get().unwrap()
                }
                None => {
                    let resp = tiny_http::Response::from_string(format!(
                        "window '{}' not found yet",
                        window_label
                    ))
                    .with_status_code(503);
                    let _ = request.respond(resp);
                    continue;
                }
            },
        };

        let state: &AutomationNativeState = &*app_handle.state::<AutomationNativeState>();

        let url = request.url().to_string();
        let path = url.split('?').next().unwrap_or(&url);
        let method = request.method().as_str().to_uppercase();

        let result = match (method.as_str(), path) {
            // ── JS interactions (no focus needed) ──────────────
            ("POST", "/js/click") => handle_js_click(window, state, &mut request),
            ("POST", "/js/type") => handle_js_type(window, state, &mut request),
            ("POST", "/js/dispatch") => handle_js_dispatch(window, state, &mut request),

            // ── OS interactions (needs window in front) ────────
            ("POST", "/os/click") => handle_os_click(window, state, &mut request, &mut input),
            ("POST", "/os/click-at") => handle_os_click_at(window, &mut request, &mut input),
            ("POST", "/os/type") => handle_os_type(window, state, &mut request, &mut input),
            ("POST", "/os/key") => handle_os_key(&mut request, &mut input),
            ("POST", "/os/scroll") => handle_os_scroll(window, state, &mut request, &mut input),

            // ── Utilities (always work) ────────────────────────
            ("GET", "/query") => handle_query(window, state, &url),
            ("POST", "/eval") => handle_eval(window, state, &mut request),
            ("GET", "/screenshot") => {
                match take_screenshot(window) {
                    Ok(bytes) => {
                        let resp = tiny_http::Response::from_data(bytes).with_header(
                            "Content-Type: image/png"
                                .parse::<tiny_http::Header>()
                                .unwrap(),
                        );
                        let _ = request.respond(resp);
                        continue;
                    }
                    Err(e) => {
                        log::error!("[automation-native] screenshot failed: {e}");
                        let resp = tiny_http::Response::from_string(&e).with_status_code(504);
                        let _ = request.respond(resp);
                        continue;
                    }
                }
            }
            ("GET", "/window") => handle_window_info(window),
            ("POST", "/window/show") => handle_window_show(window),
            ("POST", "/window/focus") => handle_window_focus(window),

            // ── Documentation ────────────────────────────────────
            ("GET", "/docs") => {
                let resp = tiny_http::Response::from_string(DOCS)
                    .with_header(
                        "Content-Type: text/markdown; charset=utf-8"
                            .parse::<tiny_http::Header>()
                            .unwrap(),
                    );
                let _ = request.respond(resp);
                continue;
            }

            _ => {
                let resp = tiny_http::Response::from_string(
                    "tauri-plugin-automation-native\n\n\
                     GET  /docs     full API documentation\n\n\
                     JS interactions (no focus needed):\n\
                     POST /js/click      {selector}               JS element.click()\n\
                     POST /js/type       {selector,text}           React-safe input typing\n\
                     POST /js/dispatch   {selector,event,key?,...}  JS dispatchEvent\n\n\
                     OS interactions (needs window in front):\n\
                     POST /os/click      {selector,button?}        OS click at element center\n\
                     POST /os/click-at   {x,y,button?}             OS click at viewport coords\n\
                     POST /os/type       {selector?,text}           OS keyboard type\n\
                     POST /os/key        {key}                      OS key press\n\
                     POST /os/scroll     {selector,deltaY}          OS scroll at element\n\n\
                     Utilities (always work):\n\
                     GET  /query?selector=<css>[&all=true]          query element(s)\n\
                     POST /eval          {script}                   eval JS, return result\n\
                     GET  /screenshot                               native WKWebView screenshot\n\
                     GET  /window                                   window info\n\
                     POST /window/show                              show window\n\
                     POST /window/focus                             focus window",
                )
                .with_status_code(404);
                let _ = request.respond(resp);
                continue;
            }
        };

        match result {
            Ok(value) => {
                let body = serde_json::to_string(&value).unwrap_or_default();
                let resp = tiny_http::Response::from_string(body).with_header(
                    "Content-Type: application/json"
                        .parse::<tiny_http::Header>()
                        .unwrap(),
                );
                let _ = request.respond(resp);
            }
            Err(e) => {
                log::warn!("[automation-native] {path}: {e}");
                let body = serde_json::to_string(&json!({"error": e})).unwrap_or_default();
                let resp = tiny_http::Response::from_string(body)
                    .with_status_code(500)
                    .with_header(
                        "Content-Type: application/json"
                            .parse::<tiny_http::Header>()
                            .unwrap(),
                    );
                let _ = request.respond(resp);
            }
        }
    }
}

// ── JS interaction handlers ───────────────────────────────────────

fn handle_js_click<R: Runtime>(
    window: &tauri::WebviewWindow<R>,
    state: &AutomationNativeState,
    request: &mut tiny_http::Request,
) -> Result<Value, String> {
    let params: JsClickParams = read_json_body(request)?;
    let sel_json = serde_json::to_string(&params.selector).map_err(|e| format!("json: {e}"))?;

    let script = format!(
        "(function(){{ var el=document.querySelector({sel}); \
         if(!el) throw new Error('element not found: '+{sel}); \
         el.scrollIntoView({{behavior:'instant',block:'nearest'}}); \
         el.click(); \
         return {{ok:true,tag:el.tagName.toLowerCase(),text:(el.textContent||'').trim().substring(0,100)}}; }})()",
        sel = sel_json
    );

    eval_js_with_result(window, state, &script, EVAL_TIMEOUT)
}

fn handle_js_type<R: Runtime>(
    window: &tauri::WebviewWindow<R>,
    state: &AutomationNativeState,
    request: &mut tiny_http::Request,
) -> Result<Value, String> {
    let params: JsTypeParams = read_json_body(request)?;
    let sel_json = serde_json::to_string(&params.selector).map_err(|e| format!("json: {e}"))?;
    let text_json = serde_json::to_string(&params.text).map_err(|e| format!("json: {e}"))?;

    // React-safe typing: use nativeInputValueSetter to bypass React's controlled input
    let script = format!(
        "(function(){{ var el=document.querySelector({sel}); \
         if(!el) throw new Error('element not found: '+{sel}); \
         el.scrollIntoView({{behavior:'instant',block:'nearest'}}); \
         el.focus(); \
         var setter=Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype,'value').set \
           || Object.getOwnPropertyDescriptor(window.HTMLTextAreaElement.prototype,'value').set; \
         if(setter){{ setter.call(el,{text}); }} else {{ el.value={text}; }} \
         el.dispatchEvent(new Event('input',{{bubbles:true}})); \
         el.dispatchEvent(new Event('change',{{bubbles:true}})); \
         return {{ok:true,value:el.value}}; }})()",
        sel = sel_json,
        text = text_json,
    );

    eval_js_with_result(window, state, &script, EVAL_TIMEOUT)
}

fn handle_js_dispatch<R: Runtime>(
    window: &tauri::WebviewWindow<R>,
    state: &AutomationNativeState,
    request: &mut tiny_http::Request,
) -> Result<Value, String> {
    let params: JsDispatchParams = read_json_body(request)?;
    let sel_json = serde_json::to_string(&params.selector).map_err(|e| format!("json: {e}"))?;
    let bubbles = params.bubbles.unwrap_or(true);

    // Build the event construction JS based on event type
    let event_js = match params.event.as_str() {
        "keydown" | "keyup" | "keypress" => {
            let key = params.key.as_deref().unwrap_or("");
            let code = params.code.as_deref().unwrap_or(key);
            let key_code = params.key_code.unwrap_or(0);
            format!(
                "new KeyboardEvent('{event}',{{key:'{key}',code:'{code}',keyCode:{kc},bubbles:{b}}})",
                event = params.event,
                key = key,
                code = code,
                kc = key_code,
                b = bubbles,
            )
        }
        "click" | "mousedown" | "mouseup" | "mouseover" | "mouseenter" | "mouseleave"
        | "mouseout" => {
            format!(
                "new MouseEvent('{event}',{{bubbles:{b}}})",
                event = params.event,
                b = bubbles,
            )
        }
        "focus" | "blur" => {
            format!(
                "new FocusEvent('{event}',{{bubbles:{b}}})",
                event = params.event,
                b = bubbles,
            )
        }
        _ => {
            format!(
                "new Event('{event}',{{bubbles:{b}}})",
                event = params.event,
                b = bubbles,
            )
        }
    };

    let script = format!(
        "(function(){{ var el=document.querySelector({sel}); \
         if(!el) throw new Error('element not found: '+{sel}); \
         var evt={event_js}; \
         el.dispatchEvent(evt); \
         return {{ok:true,event:'{event}',dispatched:true}}; }})()",
        sel = sel_json,
        event_js = event_js,
        event = params.event,
    );

    eval_js_with_result(window, state, &script, EVAL_TIMEOUT)
}

// ── OS interaction handlers ───────────────────────────────────────

fn handle_os_click<R: Runtime>(
    window: &tauri::WebviewWindow<R>,
    state: &AutomationNativeState,
    request: &mut tiny_http::Request,
    input: &mut InputSimulator,
) -> Result<Value, String> {
    let params: ClickParams = read_json_body(request)?;
    let sel_json =
        serde_json::to_string(&params.selector).map_err(|e| format!("json: {e}"))?;

    let script = format!(
        "(function(){{ var el=document.querySelector({sel}); \
         if(!el) throw new Error('element not found: '+{sel}); \
         el.scrollIntoView({{behavior:'instant',block:'nearest'}}); \
         var r=el.getBoundingClientRect(); \
         return {{x:r.x+r.width/2,y:r.y+r.height/2}}; }})()",
        sel = sel_json
    );

    let center = eval_js_with_result(window, state, &script, EVAL_TIMEOUT)?;
    let css_x = center["x"].as_f64().ok_or("missing x")?;
    let css_y = center["y"].as_f64().ok_or("missing y")?;

    let (sx, sy) = viewport_to_screen(window, css_x, css_y)?;
    let button = parse_button(params.button.as_deref());

    input.move_mouse(sx, sy)?;
    std::thread::sleep(Duration::from_millis(10));
    input.click(button)?;

    Ok(json!({"ok": true, "screen": {"x": sx, "y": sy}, "css": {"x": css_x, "y": css_y}}))
}

fn handle_os_click_at<R: Runtime>(
    window: &tauri::WebviewWindow<R>,
    request: &mut tiny_http::Request,
    input: &mut InputSimulator,
) -> Result<Value, String> {
    let params: ClickAtParams = read_json_body(request)?;
    let (sx, sy) = viewport_to_screen(window, params.x, params.y)?;
    let button = parse_button(params.button.as_deref());

    input.move_mouse(sx, sy)?;
    std::thread::sleep(Duration::from_millis(10));
    input.click(button)?;

    Ok(json!({"ok": true, "screen": {"x": sx, "y": sy}}))
}

fn handle_os_type<R: Runtime>(
    window: &tauri::WebviewWindow<R>,
    state: &AutomationNativeState,
    request: &mut tiny_http::Request,
    input: &mut InputSimulator,
) -> Result<Value, String> {
    let params: TypeParams = read_json_body(request)?;

    if let Some(ref selector) = params.selector {
        let sel_json = serde_json::to_string(selector).map_err(|e| format!("json: {e}"))?;
        let script = format!(
            "(function(){{ var el=document.querySelector({sel}); \
             if(!el) throw new Error('element not found: '+{sel}); \
             el.scrollIntoView({{behavior:'instant',block:'nearest'}}); \
             var r=el.getBoundingClientRect(); \
             return {{x:r.x+r.width/2,y:r.y+r.height/2}}; }})()",
            sel = sel_json
        );

        let center = eval_js_with_result(window, state, &script, EVAL_TIMEOUT)?;
        let css_x = center["x"].as_f64().ok_or("missing x")?;
        let css_y = center["y"].as_f64().ok_or("missing y")?;

        let (sx, sy) = viewport_to_screen(window, css_x, css_y)?;
        input.move_mouse(sx, sy)?;
        std::thread::sleep(Duration::from_millis(10));
        input.click(enigo::Button::Left)?;
        std::thread::sleep(Duration::from_millis(50));
    }

    input.type_text(&params.text)?;
    Ok(json!({"ok": true, "typed": params.text}))
}

fn handle_os_key(
    request: &mut tiny_http::Request,
    input: &mut InputSimulator,
) -> Result<Value, String> {
    let params: KeyParams = read_json_body(request)?;
    let key = parse_key(&params.key)?;
    input.key_press(key)?;
    Ok(json!({"ok": true, "key": params.key}))
}

fn handle_os_scroll<R: Runtime>(
    window: &tauri::WebviewWindow<R>,
    state: &AutomationNativeState,
    request: &mut tiny_http::Request,
    input: &mut InputSimulator,
) -> Result<Value, String> {
    let params: ScrollParams = read_json_body(request)?;
    let sel_json =
        serde_json::to_string(&params.selector).map_err(|e| format!("json: {e}"))?;

    let script = format!(
        "(function(){{ var el=document.querySelector({sel}); \
         if(!el) throw new Error('element not found: '+{sel}); \
         var r=el.getBoundingClientRect(); \
         return {{x:r.x+r.width/2,y:r.y+r.height/2}}; }})()",
        sel = sel_json
    );

    let center = eval_js_with_result(window, state, &script, EVAL_TIMEOUT)?;
    let css_x = center["x"].as_f64().ok_or("missing x")?;
    let css_y = center["y"].as_f64().ok_or("missing y")?;

    let (sx, sy) = viewport_to_screen(window, css_x, css_y)?;
    input.move_mouse(sx, sy)?;
    std::thread::sleep(Duration::from_millis(10));
    input.scroll(params.delta_y)?;

    Ok(json!({"ok": true, "deltaY": params.delta_y}))
}

// ── Utility handlers ──────────────────────────────────────────────

fn handle_query<R: Runtime>(
    window: &tauri::WebviewWindow<R>,
    state: &AutomationNativeState,
    url: &str,
) -> Result<Value, String> {
    let parsed = url::Url::parse(&format!("http://x{url}")).map_err(|e| format!("url: {e}"))?;
    let selector = parsed
        .query_pairs()
        .find(|(k, _)| k == "selector")
        .map(|(_, v)| v.to_string())
        .ok_or_else(|| "missing ?selector= parameter".to_string())?;
    let all = parsed
        .query_pairs()
        .any(|(k, v)| k == "all" && v == "true");

    let sel_json = serde_json::to_string(&selector).map_err(|e| format!("json: {e}"))?;

    if all {
        let script = format!(
            "(function(){{ var els=document.querySelectorAll({sel}); var results=[]; \
             for(var i=0;i<els.length;i++){{ var el=els[i]; var r=el.getBoundingClientRect(); \
             results.push({{x:r.x,y:r.y,width:r.width,height:r.height, \
             text:(el.textContent||'').trim().substring(0,200), \
             visible:r.width>0&&r.height>0&&window.getComputedStyle(el).visibility!=='hidden', \
             tag:el.tagName.toLowerCase()}}); }} return results; }})()",
            sel = sel_json
        );
        eval_js_with_result(window, state, &script, EVAL_TIMEOUT)
    } else {
        let script = format!(
            "(function(){{ var el=document.querySelector({sel}); \
             if(!el) return null; var r=el.getBoundingClientRect(); \
             return {{x:r.x,y:r.y,width:r.width,height:r.height, \
             text:(el.textContent||'').trim().substring(0,200), \
             visible:r.width>0&&r.height>0&&window.getComputedStyle(el).visibility!=='hidden', \
             tag:el.tagName.toLowerCase()}}; }})()",
            sel = sel_json
        );
        eval_js_with_result(window, state, &script, EVAL_TIMEOUT)
    }
}

fn handle_eval<R: Runtime>(
    window: &tauri::WebviewWindow<R>,
    state: &AutomationNativeState,
    request: &mut tiny_http::Request,
) -> Result<Value, String> {
    let params: EvalParams = read_json_body(request)?;
    eval_js_with_result(window, state, &params.script, EVAL_TIMEOUT)
}

fn handle_window_info<R: Runtime>(window: &tauri::WebviewWindow<R>) -> Result<Value, String> {
    let scale = window
        .scale_factor()
        .map_err(|e| format!("scale_factor: {e}"))?;
    let pos = window
        .outer_position()
        .map_err(|e| format!("outer_position: {e}"))?;
    let size = window
        .outer_size()
        .map_err(|e| format!("outer_size: {e}"))?;
    let focused = window.is_focused().map_err(|e| format!("is_focused: {e}"))?;

    let info = WindowInfo {
        x: pos.x as f64 / scale,
        y: pos.y as f64 / scale,
        width: size.width as f64 / scale,
        height: size.height as f64 / scale,
        scale_factor: scale,
        focused,
    };
    serde_json::to_value(&info).map_err(|e| format!("json: {e}"))
}

fn handle_window_show<R: Runtime>(window: &tauri::WebviewWindow<R>) -> Result<Value, String> {
    window.show().map_err(|e| format!("show: {e}"))?;
    Ok(json!({"ok": true}))
}

fn handle_window_focus<R: Runtime>(window: &tauri::WebviewWindow<R>) -> Result<Value, String> {
    window
        .set_focus()
        .map_err(|e| format!("set_focus: {e}"))?;
    Ok(json!({"ok": true}))
}

// ── Helpers ────────────────────────────────────────────────────────

fn read_json_body<T: serde::de::DeserializeOwned>(
    request: &mut tiny_http::Request,
) -> Result<T, String> {
    let mut body = String::new();
    request
        .as_reader()
        .read_to_string(&mut body)
        .map_err(|e| format!("read body: {e}"))?;
    serde_json::from_str(&body).map_err(|e| format!("parse json: {e}"))
}
