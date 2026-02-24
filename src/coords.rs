use tauri::Runtime;

/// Convert viewport CSS coordinates to screen logical coordinates.
///
/// Formula:
///   screen_x = (window.inner_position().x / scale_factor) + css_x
///   screen_y = (window.inner_position().y / scale_factor) + css_y
///
/// - `inner_position()` returns PhysicalPosition (works with AND without decorations)
/// - `/ scale_factor` converts physical → logical (points on macOS)
/// - CSS pixels from getBoundingClientRect() ARE logical pixels in WKWebView
/// - enigo expects logical pixels with top-left origin — matches directly
pub fn viewport_to_screen<R: Runtime>(
    window: &tauri::WebviewWindow<R>,
    css_x: f64,
    css_y: f64,
) -> Result<(i32, i32), String> {
    let scale = window
        .scale_factor()
        .map_err(|e| format!("scale_factor: {e}"))?;

    let pos = window
        .inner_position()
        .map_err(|e| format!("inner_position: {e}"))?;

    let screen_x = (pos.x as f64 / scale) + css_x;
    let screen_y = (pos.y as f64 / scale) + css_y;

    Ok((screen_x.round() as i32, screen_y.round() as i32))
}
