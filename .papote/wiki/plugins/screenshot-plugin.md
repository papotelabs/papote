# Screenshot plugin

The Screenshot plugin (`plugins/screenshot/`) lets the person select an area of the window or the screen, draw on it and copy it to the clipboard as a PNG. It has no backend: the core draws, the plugin asks.

## Behaviour
- A **camera item in the header**, labelled *Screenshot*, and one command, **Take a screenshot**, on **Alt+P**, listed in Settings › Keyboard shortcuts and rebindable or clearable there ([[Plugin manifest]]). A press while a capture is open does nothing.
- A **veil** covers the window. Drag to select an area; **Enter** takes everything; **Escape** gives up.
- **Desktop app (Tauri), Windows:** the veil shows a picture of the **whole screen the mouse is on**, taken at that moment (scaled to fit the window if the screen is another shape). The key also works **system-wide**: the screen is captured first, then Papote comes to the front (restored if minimised) and the veil opens on that picture. Rebinding moves the system-wide key; clearing releases it. If another program holds the key, a notification says so and the key works only while Papote is in front. The key is registered **only while the workspace on screen has the plugin added**.
- **Desktop app on another system** (macOS, Linux): the screen cannot be captured; the veil shows **Papote's window rebuilt from the page**, as in a browser, with one line saying so ("Only Papote's window was captured on this system").
- **Whatever is on screen is in the picture.** Papote blanks nothing: a secret the person has revealed, a token in a file, a terminal's output or another program's window all end up in it. Papote can only know the secrets it reveals itself, so a partial blanking would look like a protection that is not there. The add card says plainly that on the desktop the plugin sees the whole screen.
- **Browser:** the veil shows the page itself, rebuilt from the DOM; no screen-sharing prompt. Only Papote's window can be captured; what the DOM does not hold (a frame from another origin) is blank.
- A **sketch modal** opens on the selection: **Pen** (default), **Rectangle**, **Ellipse**, **Arrow**, **Text**; four colours (red, yellow, green, blue) for every tool; **Undo** removes the last annotation; **Cancel** (or Escape) throws everything away; **OK** copies a PNG, with the annotations in the order drawn, to the clipboard.
  - Rectangle and Ellipse: drag corner to corner, the outline follows the mouse; a drag too small to see adds nothing. Arrow: tail to head. Text: click, type; Enter, a click elsewhere or another tool keeps it; Escape throws it away without closing the modal; an empty text adds nothing; bold with a halo. An annotation cannot be moved or edited once placed.
- A failed copy (no clipboard access, refused) shows the error in the modal and keeps the drawing. A capture of a large page can take a moment; the modal says it is capturing.
- The canvas is pointer-only. Undo, Cancel, OK, the tools and the colours are real, labelled buttons, and Enter takes the whole window, so a keyboard user can capture and copy but not draw.
- No settings, no files, no network, no agent tools, no backend.

There is no *right-click → Capture an area*: it would do the same as a click. The screen capture is Windows only.

## The design in one rule
**The core draws, the plugin asks.** The pixels never reach the plugin: the shell holds the image, draws the veil and the sketch, and puts the result on the clipboard. The plugin contributes the camera, the command, the permissions and the one line that says "open now". Views never draw outside their slot and never get large data ([[Plugin runtime]]; a worker message is capped at 1,000,000 bytes, [[Remote rendering]]), so a screenshot cannot pass through a view.

```mermaid
flowchart LR
    K["Alt+P<br/>(in app, or system-wide in Tauri)"] --> C[Shell: command]
    B["Camera press"] --> V
    C -->|"view event 'capture'"| V["Status view<br/>(worker, plugin's)"]
    V -->|"open=true"| W["ui-capture<br/>(shell widget)"]
    W -->|"desktop: capture_screen"| T[Tauri app]
    W -->|"browser: DOM"| D[Page]
    W -->|"PNG"| CB[Clipboard]
    W -->|"done / cancel / error"| V
```

The pasted PNG can go to a conversation: see images in messages in [[Conversations and agents]].

## Contributions
The plugin model needed five additions, each the smallest for its part.

### 1. `shell.status`: `area`
`area: "status" | "header"` (default `status`). A `header` item is drawn at the end of the top bar, **after the tabs, on every page of the workspace** (`ui/frame/Topbar.tsx`, `ui/plugins/StatusItems.tsx`); its `side` is ignored. A `view` item (a worker) works as in the status bar: it draws a `ui-icon-button` and hears `press`. It needs the icon `camera` in the shell's Lucide set ([[Plugin manifest]]). On a compact width the header item goes where the top bar puts its other items; the touch target stays 44 px ([[App shell and workspace]]). Slots and areas: [[Plugin anatomy]].

### 2. `shell.command`: `event` and `global`
- `event`, **instead of** `handler` or `link` (exactly one of the three): `"event": "capture"`. Running the command sends the plugin's running views the view event `capture` ([[Remote rendering]]) with `data` `{ source: "key" | "palette" | "global", capture? }`. A command run from a menu or the palette sends `source: "palette"`; there is no `"menu"` source. A plugin whose only code is a view needs no backend component to relay a command. The view event goes to the plugin's own views only.
- `global: true`: the command's key also works **while Papote is not in front**, in the desktop app. Needs `capability:globalKey` in `permissions`, else the manifest is refused. A command with `global` must have `keys` (the person may clear them later, which releases the key). In a browser the flag has no effect.

The manifest reader is in `crates/papote-core/src/plugin/` (`host.rs`, `manifest.rs`, `permissions.rs`, `contribute.rs`); bindings `HostCapability.ts`, `HostFlag.ts`, `StatusArea.ts`, `PluginView.ts`; tests `host_manifest_tests.rs` and `crates/papote-plugin-host/tests/host_capabilities.rs`.

### 3. `ui-capture`, a shell-side rich widget
One more rich widget, drawn in the shell like `ui-code-editor` ([[Widgets]], [[Remote rendering]]). It draws nothing inline; when `open` it takes the whole window in the overlay layer (above the toasts, as overlays are).

| Prop | Meaning |
|---|---|
| `open` | `true` starts a capture. Setting it to `true` while one runs does nothing |
| `source` | `"auto"` (default): the desktop app captures the screen, a browser rebuilds the window. `"window"`: always the page |
| `handle` | An opaque id of a picture the shell already holds (the global key's, below). Used instead of capturing |

| Event | Payload |
|---|---|
| `done` | `{ copied: true }`; the widget closes itself and sets `open` back to false |
| `cancel` | `{ reason: "escape" \| "button" }` |
| `error` | `{ code, message }`: `no-permission`, `no-gesture`, `capture-failed`, `clipboard-failed` (the last keeps the modal open; the others close) |

How it runs:
1. **Capture first, then draw.** In the desktop app the widget asks the Tauri app for the screen under the mouse; in a browser, or on a system whose screen cannot be captured, it rebuilds the page from the DOM with `modern-screenshot` 4.7.0 (`shell/package.json`, `shell/src/capture/domCapture.ts`). The veil, the modal and the toasts drawn after that are not in it. The page's security policy has `img-src 'self' data: https:` and no `blob:` (`shell/index.html`, `crates/papote-app/tauri.conf.json`; `https:` is for Markdown images the person clicks to load, [[Conversations and agents#Images in a reply's text]]), so the picture crosses as `data:` or bytes.
2. **Veil.** The picture, dimmed; the drag selects; Enter selects everything; Escape cancels. Scaled to fit the window if the screen is another shape.
3. **Sketch.** The selection in a modal, over a canvas the shell owns, with the five tools, four colours, Undo, Cancel, OK, as in [Behaviour](#behaviour). Annotations are kept as a list and drawn in order; Undo pops one. The sketch stays inside `ui-capture`.
4. **OK** draws the list onto the selection, makes a PNG and writes it with the browser's `navigator.clipboard.write`. Pictures stay in the shell's memory and are dropped on `done`, `cancel` and `error`; nothing is sent to the server or the plugin.
5. **Text and labels** are the shell's translated strings, not the plugin's ([[UI component guidelines]]); colour names are translated and each tool and colour is a real button with an accessible name.
6. **A person's gesture is required.** The widget refuses `open` unless the shell saw a person-made input (a press, a key, or the global key) within 1000 ms before (`GESTURE_MS` in `shell/src/capture/grant.ts`): `no-gesture`. A plugin must not be able to read the screen silently, whatever its code does.
7. **Permission.** The widget acts only if the plugin's view carries the grants (`capture.window`; `capture.screen` for the desktop screen; `clipboard.write` for OK), else `no-permission`. The shell reads them from the plugin's view on `workspace/<slug>/plugins`, which the core fills from the recorded grant.
8. **Limits.** A picture is capped at 64 megapixels; a larger screen is scaled down. The widget is one per view and one per window at a time; a second capture while one is open fails with `capture-failed`.

**Contract.** `ui-capture` is in `packages/plugin/src/components.ts` (`ComponentProps`, `ComponentEvents`, `COMPONENTS`) at `api` 1; its types are in `packages/plugin/src/capture.ts` ([[Remote rendering]]).

Shell files: `shell/src/capture/` (`annotations.ts`, `area.ts`, `clipboard.ts`, `domCapture.ts`, `grant.ts`, `held.ts`, `route.ts`, `screen.ts`, `sticky.ts`, `strings.ts`), `shell/src/ui/lib/capture/` (`Capture.tsx`, `CaptureVeil.tsx`, `SketchModal.tsx`), `shell/src/ui/plugins/RemoteCapture.tsx`.

### 4. Host capabilities in the app
Tauri commands in `crates/papote-app/src/` (`screenshot_commands.rs`, `capture_store.rs`, `global_keys.rs`, `screen_capture.rs`, with tests), following the `boot_*` and `update_*` pattern: an `allow-…` entry in `capabilities/default.json` (`permissions/autogenerated/` holds the three commands) and registration in `generate_handler!`. The sidecar is not the place: the person's screen and key belong to the app they are looking at, and a remote backend ([[Deployment]]) could not reach them.

| Command | Does |
|---|---|
| `capture_screen` | Captures the monitor under the mouse and keeps the picture in app state under a fresh **handle**; answers `CaptureInfo { handle, width, height, scale }` or `CaptureError { code, message }` |
| `take_capture` `{ handle }` | Hands over the picture as PNG **raw bytes** (Tauri's binary IPC response, not base64 in JSON), once; the shell makes a `Blob` |
| `global_key_set` `{ id, keys \| null }` | Registers, replaces or releases one system-wide key for the command `id`. Answers `"ok"` or `"taken"` (another program holds it). A **dev build** registers no system-wide key, so the installed Papote keeps it: it answers `"taken"` for every key and the command works only while Papote is in front (`Flavour::takes_system_keys`, [[Backend design#Two flavours side by side]]). The shell still shows its "held by another program" note there |
| the key's handler (Rust) | On press: **capture the screen first**, store it as a handle, then show, unminimise and focus the main window, and emit the event `global-key` with `{ id, capture: CaptureInfo \| null, error: CaptureError \| null }` |

- **Why capture before focus:** the picture must show what the person was looking at, not Papote. **Why the payload carries the info:** the shell learns `unsupported` and the picture's size before decoding anything, and can fall back to the window without a second call.
- **Crates:** `tauri-plugin-global-shortcut ~2.3.2` (2.4 needs Rust 1.90) and `png 0.18`. The screen capture is **GDI through the `windows` crate**; `xcap` was rejected.
- **Windows only.** Elsewhere `capture_screen` answers `unsupported`, the shell falls back to `source: "window"` with the line in [Behaviour](#behaviour), and `global_key_set` may still work.
- **A system-wide key needs `Mod`, `Ctrl` or `Alt`:** `global_key_set` refuses a binding without one (Shift alone, or a bare key, would be taken from every program), with "… has no Mod, Ctrl or Alt: a system-wide key needs one, or it would be taken from every program." (`crates/papote-app/src/global_keys.rs`), as the core's manifest reader already requires.
- **Handles:** `cap_` plus 32 hex digits, taken once, expiring after 30 s, at most 2 held.
- **Capability:** the commands are added by name, with no wildcard.
- **Release on reload:** every global key is released when the main webview starts a page load (`on_page_load`, `PageLoadEvent::Started`), so a reloaded page never leaves a key registered that nothing answers.

### 5. Shell: wiring the key
Files: `shell/src/state/globalKeys.ts`, `shell/src/ui/keys/GlobalKeyHost.tsx`, `shell/src/capture/screen.ts`, `shell/src/state/tauriBridge.ts`. The keymap knows each command's effective keys, the person's overrides included ([[Plugin manifest]]). In the desktop app, for every command of an added, on plugin that has `global: true`, the shell calls `global_key_set` whenever its keys change (rebind, clear, **Reset**), the plugin is added, removed or switched off, or the workspace on screen changes. The key is thus registered only while that workspace has the plugin added.

- The registration id is `<plugin>.<command>` and **only the first key** of the command is registered.
- A `taken` answer raises a toast, once per command and key: "Alt+P is held by another program. It works only while Papote is in front."
- On `global-key`, the shell runs the command as from the keymap. The view event is `{ source: "global", capture: "<handle>" }`; the plugin's view passes it back as `ui-capture`'s `handle` prop **in the same batch as `open`**. The shell honours a handle only for the plugin and the workspace it was given to.
- A key the app refuses (one without `Mod`, `Ctrl` or `Alt`, which a person's rebinding can make) is not registered; the refusal's message is reported as a failure for that command (`reports.failed` in `globalKeys.ts`).
- On `"unsupported"` the route falls back to capturing the window.
- Settings › Keyboard shortcuts marks such a row **System-wide**.

### 6. Permissions: `capability:` items
Items of the form `capability:<value>` in the `permissions` list ([[Plugin manifest]]), once the `permissions.host` list. The reader refuses an unknown value. They are enforced **by the shell and the app, not by the runner**, because a view and the app act, not a backend; the core records them in the grant when the plugin is added and serves them in the plugin's view. The add card's lines are in `shell/src/state/hostLines.ts`.

| Value | Lets | Add card says | Large? |
|---|---|---|---|
| `capture.window` | `ui-capture` rebuild Papote's own window | "Can read what Papote shows, to take screenshots" | no |
| `capture.screen` | `ui-capture` read the screen under the mouse (desktop, Windows) | "Can read **everything on your screen** when you ask for a screenshot, including what Papote cannot know is secret" | **yes** |
| `clipboard.write` | `ui-capture` write an image to the clipboard | "Can put things on your clipboard" | no |
| `globalKey` | a `global: true` command | "Takes a key from every program while Papote runs" | **yes** |

The core flags the large ones from a known list, as it does for programs ([[Plugin sandbox]]); a plugin cannot understate them. There is no read of the clipboard and no way for a plugin to get the pixels. Host capabilities are also a row in [[Plugin isolation]]. One `permissions` list serves all four, as `capability:` items: one place on the add card, and a new value needs no new key in the strict reader.

## The plugin
`plugins/screenshot/` (`plugin.json`, `views/camera.ts`, `views/strings.ts`, `test/`, `README.md`). No `backend`, no `tools`, no `settings`. The strings are Papote's translated ones; the manifest's `title` is the key.

```json
{
  "$schema": "https://papote.dev/schema/plugin/1.json",
  "id": "screenshot", "name": "Screenshot", "category": "Tools", "version": "1.0.2", "api": 1,
  "description": "Select an area of the window or the screen, draw on it and copy it to the clipboard.",
  "keywords": ["screenshot", "capture", "annotate"],
  "permissions": ["capability:capture.window", "capability:capture.screen", "capability:clipboard.write", "capability:globalKey"],
  "contribute": {
    "shell.status": [{ "id": "camera", "title": "Screenshot", "icon": "camera", "area": "header", "view": "dist/views/camera.js" }],
    "shell.command": [{ "id": "capture", "title": "Take a screenshot", "keys": "Alt+P", "global": true, "event": "capture" }]
  }
}
```

`views/camera.ts` is the whole plugin code: it draws a `ui-icon-button` (`icon: "camera"`, `label: "Screenshot"`) and a `ui-capture`; a `press` or the view event `capture` sets `open`; `done`, `cancel` and `error` set it back (an `error` also raises a `toast`; with no message it says "The screenshot failed."). Every press or notice sends `open: true` (the shell dedupes), and the view clears the capture handle with `setProp(capture, "handle", handle ?? null)`. The explanation of the capture source is in the header of `camera.ts`. Category `Tools` is a sixth beside the catalogue's five ([[Plugin anatomy]]).
