# Tauri Automation Native — Agent Guide

> **For AI agents and automation scripts.** This documents the HTTP API provided by `tauri-plugin-automation-native` for controlling and inspecting a running Tauri app.

## Quick Start

The plugin runs an HTTP server on `http://127.0.0.1:21990` (debug builds only). All endpoints accept/return JSON unless noted.

```bash
# Take a screenshot
curl -s http://127.0.0.1:21990/screenshot -o screenshot.png

# Click a button
curl -s http://127.0.0.1:21990/js/click -d '{"selector": "button.start"}'

# Read element info
curl -s 'http://127.0.0.1:21990/query?selector=button.start'

# Run arbitrary JS
curl -s http://127.0.0.1:21990/eval -d '{"script": "document.title"}'

# Full API docs (this document)
curl -s http://127.0.0.1:21990/docs
```

## Prerequisites

- App running via `pnpm tauri dev` (plugin is debug-only by default)
- Server listening on `http://127.0.0.1:21990`

---

## Two Ways to Interact: JS vs OS

The plugin provides two parallel interaction methods. Choose based on your needs:

| | JS endpoints (`/js/*`) | OS endpoints (`/os/*`) |
|---|---|---|
| **Mechanism** | DOM API calls inside WebView | Real OS mouse/keyboard events via CGEvent/enigo |
| **Window focus** | Not needed | Window MUST be in front |
| **isTrusted** | `false` | `true` |
| **Drag region** | Works (bypasses drag handler) | Blocked by drag handler |
| **React compatibility** | Full (uses nativeInputValueSetter) | Full (real keystrokes) |
| **Best for** | Clicking buttons, typing in inputs, dispatching events | Testing focus behavior, hover states, real keyboard shortcuts |

**Rule of thumb:** Use `/js/*` for everything unless you specifically need `isTrusted: true` events or OS-level behavior. JS endpoints are more reliable because they don't require window focus and aren't blocked by drag regions.

---

## API Reference

### Screenshot

#### `GET /screenshot`

Captures a pixel-perfect native screenshot of the WebView content.

- **macOS:** Uses `WKWebView.takeSnapshot()` — Retina-quality, includes fonts/CSS exactly as rendered
- **Other platforms:** Returns `504` (not supported)
- **Response:** `Content-Type: image/png`, raw PNG bytes

```bash
curl -s http://127.0.0.1:21990/screenshot -o /tmp/screenshot.png
```

---

### JS Interactions (No Focus Needed)

These execute JavaScript inside the WebView. They work regardless of window z-order or focus state.

#### `POST /js/click`

Clicks an element via DOM `element.click()`.

```bash
curl -s http://127.0.0.1:21990/js/click \
  -d '{"selector": "button.font-brand"}'
```

| Param | Type | Required | Description |
|---|---|---|---|
| `selector` | string | yes | CSS selector |

**Response:**
```json
{"ok": true, "tag": "button", "text": "Start"}
```

**Behavior:** Scrolls element into view, then calls `.click()`.

---

#### `POST /js/type`

Types text into an input or textarea. Uses React-safe `nativeInputValueSetter` to bypass controlled component handling.

```bash
curl -s http://127.0.0.1:21990/js/type \
  -d '{"selector": "input.min-w-0", "text": "My task"}'
```

| Param | Type | Required | Description |
|---|---|---|---|
| `selector` | string | yes | CSS selector for input/textarea |
| `text` | string | yes | Text to set |

**Response:**
```json
{"ok": true, "value": "My task"}
```

**Behavior:** Scrolls into view, focuses element, sets value via native setter, dispatches `input` + `change` events.

---

#### `POST /js/dispatch`

Dispatches a DOM event on an element. Supports keyboard, mouse, focus, and custom events.

```bash
# Press Enter on an input
curl -s http://127.0.0.1:21990/js/dispatch \
  -d '{"selector": "input#search", "event": "keydown", "key": "Enter", "code": "Enter", "keyCode": 13}'
```

| Param | Type | Required | Description |
|---|---|---|---|
| `selector` | string | yes | CSS selector |
| `event` | string | yes | Event type (e.g. `keydown`, `click`, `focus`) |
| `key` | string | no | Key name (keyboard events) |
| `code` | string | no | Key code string (keyboard events) |
| `keyCode` | number | no | Numeric key code (keyboard events) |
| `bubbles` | boolean | no | Whether event bubbles (default: `true`) |

**Event type mapping:**
- `keydown`, `keyup`, `keypress` → `KeyboardEvent`
- `click`, `mousedown`, `mouseup`, `mouseover`, `mouseenter`, `mouseleave`, `mouseout` → `MouseEvent`
- `focus`, `blur` → `FocusEvent`
- Everything else → generic `Event`

---

### OS Interactions (Needs Window in Front)

These generate real OS-level input events. The window **must** be focused and in front.

#### `POST /os/click`

Clicks at an element's center using real OS mouse events.

```bash
curl -s http://127.0.0.1:21990/os/click \
  -d '{"selector": "button.start", "button": "left"}'
```

| Param | Type | Required | Description |
|---|---|---|---|
| `selector` | string | yes | CSS selector |
| `button` | string | no | `"left"` (default), `"right"`, or `"middle"` |

**Response:**
```json
{"ok": true, "screen": {"x": 250, "y": 180}, "css": {"x": 210.5, "y": 140.25}}
```

---

#### `POST /os/click-at`

Clicks at absolute viewport coordinates.

```bash
curl -s http://127.0.0.1:21990/os/click-at \
  -d '{"x": 210.5, "y": 140.25}'
```

| Param | Type | Required | Description |
|---|---|---|---|
| `x` | number | yes | Viewport CSS X coordinate |
| `y` | number | yes | Viewport CSS Y coordinate |
| `button` | string | no | `"left"` (default), `"right"`, or `"middle"` |

---

#### `POST /os/type`

Types text via OS keyboard simulation. Optionally clicks an element first.

```bash
curl -s http://127.0.0.1:21990/os/type \
  -d '{"selector": "input#username", "text": "alice@example.com"}'
```

| Param | Type | Required | Description |
|---|---|---|---|
| `selector` | string | no | If provided, clicks element center before typing |
| `text` | string | yes | Text to type |

---

#### `POST /os/key`

Presses a single key via OS keyboard.

```bash
curl -s http://127.0.0.1:21990/os/key -d '{"key": "Enter"}'
```

| Param | Type | Required | Description |
|---|---|---|---|
| `key` | string | yes | Key name (see table below) |

**Supported key names:**

| Key | Aliases |
|---|---|
| Return/Enter | `enter`, `return` |
| Escape | `escape`, `esc` |
| Tab | `tab` |
| Backspace | `backspace`, `delete` |
| Space | `space` |
| Arrow keys | `up`/`arrowup`, `down`/`arrowdown`, `left`/`arrowleft`, `right`/`arrowright` |
| Navigation | `home`, `end`, `pageup`, `pagedown` |
| Modifiers | `shift`, `control`/`ctrl`, `alt`/`option`, `meta`/`command`/`cmd`/`super` |
| Function keys | `f1` through `f12` |
| Any character | Single character string (e.g. `"a"`, `"."`, `"!"`) |

---

#### `POST /os/scroll`

Scrolls at an element's center using OS scroll events.

```bash
curl -s http://127.0.0.1:21990/os/scroll \
  -d '{"selector": "div.overflow-y-auto", "deltaY": 5}'
```

| Param | Type | Required | Description |
|---|---|---|---|
| `selector` | string | yes | CSS selector |
| `deltaY` | number | yes | Scroll amount (positive = down, negative = up) |

---

### Query & Eval

#### `GET /query`

Query element(s) by CSS selector. Returns position, size, text, and visibility.

```bash
# Single element
curl -s 'http://127.0.0.1:21990/query?selector=button.start'

# All matching elements
curl -s 'http://127.0.0.1:21990/query?selector=button&all=true'
```

| Param | Type | Required | Description |
|---|---|---|---|
| `selector` | query string | yes | CSS selector |
| `all` | query string | no | If `"true"`, returns array of all matches |

**Response (single):**
```json
{
  "x": 210.5, "y": 140.25,
  "width": 80, "height": 40,
  "text": "Start",
  "visible": true,
  "tag": "button"
}
```

Returns `null` if element not found (single mode), or `[]` (all mode).

- `x`, `y`: Top-left corner in viewport CSS pixels
- `text`: First 200 chars of `textContent`, trimmed
- `visible`: True if width > 0 AND height > 0 AND `visibility !== "hidden"`

---

#### `POST /eval`

Evaluate arbitrary JavaScript and return the result.

```bash
curl -s http://127.0.0.1:21990/eval \
  -d '{"script": "document.querySelectorAll(\"button\").length"}'
```

| Param | Type | Required | Description |
|---|---|---|---|
| `script` | string | yes | JavaScript expression to evaluate |

**Response:** The JSON-serialized return value of the expression.

**On error:**
```json
{"error": "ReferenceError", "message": "x is not defined", "stacktrace": "..."}
```

**Timeout:** 10 seconds.

---

### Window Management

#### `GET /window`

Get window position, size, scale factor, and focus state.

```bash
curl -s http://127.0.0.1:21990/window
```

**Response:**
```json
{
  "x": 100, "y": 200,
  "width": 420, "height": 600,
  "scaleFactor": 2.0,
  "focused": true
}
```

All position/size values are in logical (CSS) pixels.

---

#### `POST /window/show`

Make the window visible.

```bash
curl -s -X POST http://127.0.0.1:21990/window/show
```

---

#### `POST /window/focus`

Bring the window to front and focus it.

```bash
curl -s -X POST http://127.0.0.1:21990/window/focus
```

---

### Documentation

#### `GET /docs`

Returns this document as `text/markdown`.

```bash
curl -s http://127.0.0.1:21990/docs
```

---

## Error Handling

All errors return HTTP 500 with:
```json
{"error": "element not found: button.missing"}
```

| Error | Meaning |
|---|---|
| `"element not found: <selector>"` | CSS selector matched nothing |
| `"missing x"` / `"missing y"` | Element bounding rect incomplete |
| `"window '<label>' not found yet"` | App window not initialized (HTTP 503) |
| `"eval timed out"` | Script took >10 seconds |
| `"unknown key: <name>"` | Invalid key name for `/os/key` |

---

## Gotchas & Tips

### Drag regions block OS clicks
Elements in the title bar / drag region (e.g. gear icon, close button) consume OS mouse events. Use `/js/click` instead of `/os/click` for these.

### Terminal steals focus from NSPanel
When running `curl` from Terminal, the Terminal window takes focus. OS-level clicks then land on Terminal instead of the app. Solutions:
- Use `/js/*` endpoints (work regardless of focus)
- Use `/window/focus` before OS interactions (unreliable with NSPanel)
- Run automation from a script that doesn't steal focus

### React controlled inputs need `/js/type`
React intercepts DOM value changes. Using `/os/type` works (real keystrokes) but `/js/type` is more reliable — it uses `nativeInputValueSetter` to bypass React and dispatches proper `input`/`change` events.

### Wait after animations
After toggling settings or other animated transitions, wait before taking a screenshot:
- Settings open/close: ~1.5s
- Timer start/stop: ~2.0s
- Page transitions: ~0.5s

### Coordinate system
- `/query` returns **viewport CSS pixels** (relative to webview top-left)
- `/os/*` endpoints handle coordinate conversion automatically (CSS → screen logical pixels)
- `/window` returns **screen logical pixels**
- On Retina (2x): 1 CSS pixel = 1 logical pixel, but screenshots are 2x physical resolution

### Screenshot quality
Screenshots from `/screenshot` are native `WKWebView.takeSnapshot()` — pixel-perfect Retina PNGs matching exactly what the user sees. Not a DOM-to-canvas render. Includes subpixel font rendering, CSS animations frozen at current frame, etc.

---

## Example: Full Automation Sequence

```bash
BASE=http://127.0.0.1:21990

# 1. Show the app window
curl -s -X POST $BASE/window/show
sleep 0.5

# 2. Screenshot the initial state
curl -s $BASE/screenshot -o /tmp/01-initial.png

# 3. Start a timer
curl -s $BASE/js/click -d '{"selector": "button.font-brand"}'
sleep 2

# 4. Screenshot with timer running
curl -s $BASE/screenshot -o /tmp/02-timer-running.png

# 5. Check what's on screen
curl -s "$BASE/query?selector=button.font-brand"
# → {"text": "Stop", "visible": true, ...}

# 6. Type a description into the running timer
curl -s $BASE/js/type -d '{"selector": "input.min-w-0.flex-1", "text": "Working on automation"}'

# 7. Stop the timer
curl -s $BASE/js/click -d '{"selector": "button.font-brand"}'
sleep 2

# 8. Screenshot the result
curl -s $BASE/screenshot -o /tmp/03-timer-stopped.png
```

---

## Configuration

```rust
builder = builder.plugin(tauri_plugin_automation_native::init_with(
    tauri_plugin_automation_native::Config {
        window_label: "popup".into(),  // target webview window
        ..Default::default()           // host: 127.0.0.1, port: 21990
    },
));
```

| Field | Default | Description |
|---|---|---|
| `host` | `"127.0.0.1"` | Bind address |
| `port` | `21990` | HTTP port |
| `window_label` | `"main"` | Target webview window label |

The plugin is **debug-only** by default. Add `features = ["release"]` to enable in release builds.
