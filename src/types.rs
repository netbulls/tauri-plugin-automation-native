use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct ElementRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub text: String,
    pub visible: bool,
    pub tag: String,
}

#[derive(Debug, Deserialize)]
pub struct ClickParams {
    pub selector: String,
    #[serde(default)]
    pub button: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ClickAtParams {
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub button: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct TypeParams {
    #[serde(default)]
    pub selector: Option<String>,
    pub text: String,
}

#[derive(Debug, Deserialize)]
pub struct KeyParams {
    pub key: String,
}

#[derive(Debug, Deserialize)]
pub struct ScrollParams {
    pub selector: String,
    #[serde(rename = "deltaY")]
    pub delta_y: i32,
}

#[derive(Debug, Deserialize)]
pub struct EvalParams {
    pub script: String,
}

// ── JS interaction params ─────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct JsClickParams {
    pub selector: String,
}

#[derive(Debug, Deserialize)]
pub struct JsTypeParams {
    pub selector: String,
    pub text: String,
}

#[derive(Debug, Deserialize)]
pub struct JsDispatchParams {
    pub selector: String,
    pub event: String,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub code: Option<String>,
    #[serde(rename = "keyCode", default)]
    pub key_code: Option<u32>,
    #[serde(default)]
    pub bubbles: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct WindowInfo {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(rename = "scaleFactor")]
    pub scale_factor: f64,
    pub focused: bool,
}
