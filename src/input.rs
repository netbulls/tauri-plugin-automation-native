use enigo::{
    Axis, Button, Coordinate, Direction, Enigo, Keyboard as _, Mouse as _, Settings,
};

/// Wraps enigo for OS-level input simulation.
///
/// Must be created and used on the same thread (Enigo is !Send on macOS).
/// Create this on the HTTP server thread.
pub struct InputSimulator {
    enigo: Enigo,
}

impl InputSimulator {
    pub fn new() -> Result<Self, String> {
        let settings = Settings {
            open_prompt_to_get_permissions: true,
            ..Default::default()
        };
        let enigo = Enigo::new(&settings).map_err(|e| format!("enigo init: {e}"))?;
        Ok(Self { enigo })
    }

    pub fn move_mouse(&mut self, x: i32, y: i32) -> Result<(), String> {
        self.enigo
            .move_mouse(x, y, Coordinate::Abs)
            .map_err(|e| format!("move_mouse: {e}"))
    }

    pub fn click(&mut self, button: Button) -> Result<(), String> {
        self.enigo
            .button(button, Direction::Click)
            .map_err(|e| format!("click: {e}"))
    }

    pub fn type_text(&mut self, text: &str) -> Result<(), String> {
        self.enigo
            .text(text)
            .map_err(|e| format!("type_text: {e}"))
    }

    pub fn key_press(&mut self, key: enigo::Key) -> Result<(), String> {
        self.enigo
            .key(key, Direction::Click)
            .map_err(|e| format!("key_press: {e}"))
    }

    pub fn scroll(&mut self, delta_y: i32) -> Result<(), String> {
        self.enigo
            .scroll(delta_y, Axis::Vertical)
            .map_err(|e| format!("scroll: {e}"))
    }
}

/// Parse a key name string to an enigo Key.
pub fn parse_key(name: &str) -> Result<enigo::Key, String> {
    match name.to_lowercase().as_str() {
        "enter" | "return" => Ok(enigo::Key::Return),
        "escape" | "esc" => Ok(enigo::Key::Escape),
        "tab" => Ok(enigo::Key::Tab),
        "backspace" | "delete" => Ok(enigo::Key::Backspace),
        "space" => Ok(enigo::Key::Space),
        "up" | "arrowup" => Ok(enigo::Key::UpArrow),
        "down" | "arrowdown" => Ok(enigo::Key::DownArrow),
        "left" | "arrowleft" => Ok(enigo::Key::LeftArrow),
        "right" | "arrowright" => Ok(enigo::Key::RightArrow),
        "shift" => Ok(enigo::Key::Shift),
        "control" | "ctrl" => Ok(enigo::Key::Control),
        "alt" | "option" => Ok(enigo::Key::Alt),
        "meta" | "command" | "cmd" | "super" => Ok(enigo::Key::Meta),
        "home" => Ok(enigo::Key::Home),
        "end" => Ok(enigo::Key::End),
        "pageup" => Ok(enigo::Key::PageUp),
        "pagedown" => Ok(enigo::Key::PageDown),
        "f1" => Ok(enigo::Key::F1),
        "f2" => Ok(enigo::Key::F2),
        "f3" => Ok(enigo::Key::F3),
        "f4" => Ok(enigo::Key::F4),
        "f5" => Ok(enigo::Key::F5),
        "f6" => Ok(enigo::Key::F6),
        "f7" => Ok(enigo::Key::F7),
        "f8" => Ok(enigo::Key::F8),
        "f9" => Ok(enigo::Key::F9),
        "f10" => Ok(enigo::Key::F10),
        "f11" => Ok(enigo::Key::F11),
        "f12" => Ok(enigo::Key::F12),
        s if s.len() == 1 => Ok(enigo::Key::Unicode(s.chars().next().unwrap())),
        other => Err(format!("unknown key: {other}")),
    }
}

/// Parse a mouse button name string.
pub fn parse_button(name: Option<&str>) -> Button {
    match name.map(|s| s.to_lowercase()).as_deref() {
        Some("right") => Button::Right,
        Some("middle") => Button::Middle,
        _ => Button::Left,
    }
}
