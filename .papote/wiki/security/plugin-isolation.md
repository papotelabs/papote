# Plugin isolation

Every layer that keeps a plugin inside what the person granted, on one page. Each row links to the page that holds the detail; the reference for the backend runner is [[Plugin sandbox]].

## In one paragraph
A plugin is made of a **backend** (a WebAssembly component in a Papote runner; only a power plugin may have a native process instead), **views** (code in a Web Worker drawn by the shell), and the **programs** and **network** it uses. Each has its own wall. The rule that ties them: **a plugin reaches only what its recorded grant says.** The grant is written when the person presses **Add**, pins the backend kind and the component's hash, and is the only thing the start configuration is computed from; the manifest on disk is never read at start.

## The layers
```mermaid
flowchart LR
    V["View<br/>(Web Worker)"] -->|"mutations, call"| S[App shell]
    S -->|"plugin.call, handler calls"| C[Core]
    C -->|"start config on stdin;<br/>JSON-RPC over stdio"| R["Runner<br/>(wasmtime)"]
    R <-->|"pre-opens, limits,<br/>checked answers"| B["Backend component<br/>(wasm)"]
    R -->|"granted programs<br/>(as the person)"| G[Programs]
    R -->|"wasi:http, wasi:sockets<br/>checked"| N[Network]
    G -->|"HTTPS_PROXY + credential<br/>(advisory)"| P[Core proxy]
    P --> N
    NB -.->|"HTTPS_PROXY (advisory)"| P
    R -->|"secret.read, secret: references"| K[Secret store]
    C -->|"power plugin: no runner"| NB["Native backend<br/>(no sandbox)"]
    classDef shell fill:#6496f026,stroke:#6496f0
    classDef core fill:#5abe7826,stroke:#5abe78
    classDef plugin fill:#c86ec826,stroke:#c86ec8
    class S shell
    class C,P,R,K core
    class V,B,G,NB plugin
```
Blue is the shell, green trusted Papote code (the runner included), purple the plugin's own code. Dotted arrows are advisory: a native backend may ignore the proxy variables.

| Layer | What is isolated | Mechanism | Detail |
|---|---|---|---|
| **Backend** (`wasm`) | The plugin's code: files, memory, time, its channel to the core | A component with no system interface except what the runner gives it: fixed-name pre-opens, file-root rules, app data and the compiled cache out of reach, handle identity checks, 256 MiB, 120 s and 15 s epoch timeouts, checked answers, 4 MiB lines; each file open, change and refusal reported as `activity` | [[Plugin sandbox#Which file roots are allowed]], [[Plugin sandbox#Limits]], [[Plugin sandbox#The protocol inside the component]] |
| **Native backend** (power plugins only) | A plugin that needs any language or a native library | **None.** The reader accepts `kind: "native"` only with `power`; the grant pins both, refuses a start without them, and the add card says **Power plugin**. Its `permissions` are parsed but not enforced | [[Plugin sandbox#Power plugins]], [[Plugin manifest#3. Backend and views]] |
| **Interface code** (power plugins only, built 2026-12-08) | Page-runtime views and the `ui` section, which run in Papote's own window | **None around the code**; three guards in the window (the token, secret values, consent cards), drawn only for a grant that records `power`, never in safe mode, and listed on the add card | [[Plugin sandbox#The line]] |
| **Views** | A view's code, from the page, the token and the socket | One **Web Worker per view**, from a Blob URL whose module first imports the prelude `/view-prelude.js`, served from `'self'` (`shell/public/view-prelude.js`): it removes the worker's network (`fetch`, `XMLHttpRequest`, `WebSocket`, `WebSocketStream`, `EventSource`, `WebTransport`, WebRTC, the Direct Sockets classes `TCPSocket`, `UDPSocket` and `TCPServerSocket`, and **any other global whose name contains "socket" or "transport"**, so a connection API a later WebView2 ships is taken before a list names it) and shared storage (`indexedDB`, `caches`, `BroadcastChannel`, `cookieStore`, Chromium's `webkitRequestFileSystem` family, `navigator.storage`, `storageBuckets`, `locks`, `serviceWorker`, `usb`, `hid`, `serial`…) before the view's body runs, in a module scope the view's own code cannot shadow, and the view fails to start if one survives; the worker sends a tree of library components and the shell draws it, checking every message (1,000,000 bytes, rate limits); a watchdog stops a stuck view; the CSP allows only `worker-src 'self' blob:` | [[Plugin runtime#Views: code in a worker, drawn by the app shell]], [[Remote rendering]] |
| **Programs** | What git, cargo and the like can reach | **Nothing**: they run **as the person**, by granted name only, from paths recorded at add time, in a clean environment (`Spec::env_clear()`, which on Windows keeps only `SystemRoot`, `SystemDrive` and `windir`; a denylist of names), through the runner's `papote:process` (`spawn`, `run`, streams, kill). Large permissions are flagged on the add card; **Detect again** and a `--version` check record the programs' versions in the grant | [[Plugin sandbox#Programs]] |
| **Network** | Plugin code's and programs' connections | The runner's `wasi:http` (its own send handler, every hop checked) and `wasi:sockets` (`tcp://` grants) against `permissions.network`; the core proxy (`papote-proxy`), with a credential per plugin start, for programs and, advisory, for native backends | [[Plugin sandbox#Host interfaces]], [[Plugin runtime#Network]] |
| **Secrets** | Values a plugin must not hold | `secret:<plugin id>/<secret id>` references resolved by the runner in headers and program `env`; `secret.read` answered from the recorded grant and logged. A plugin's process starts with an empty environment plus an allow-list (OS essentials and `PAPOTE_*`, `native_env.rs`), so a `PAPOTE_*` variable on the server reaches plugins | [[Secrets]] |
| **Host capabilities** | What a plugin's views may make the shell and the desktop app do: capture the window or the screen, write the clipboard, take a system-wide key | `permissions.host` values (`capture.window`, `capture.screen`…), recorded in the grant; the shell's widget acts only with them and only after a gesture of the person; **the pixels never reach the plugin**; screen capture and a global key are flagged **large** on the add card | [[Screenshot plugin]], [[Plugin manifest#7. Permissions]] |
| **The app's own commands** (the Tauri app) | A plugin's render frame, which runs inside the main webview and so has the main window's label, calling the desktop app's commands (launch, window and system-key commands…) | Today a frame is kept from the commands by its policy (`default-src 'none'`), its sandboxed opaque origin and the webview hearing only the top frame's messages. As a second wall, the whole command handler is wrapped (`main_window::shell_only`, `crates/papote-app/src/`): a request that carries an `Origin` other than the main page's own (a frame's is `http://papote-frame.localhost`) is refused, "Only Papote's own page may call Papote's commands.", before any command runs; each command also answers the main window only. A request with no `Origin` (the `postMessage` path, which only the top frame reaches) is let through. Checked on Tauri's mock IPC; that `__TAURI_INTERNALS__.invoke("launch")` from a real frame fails has not been tried on a running app (*unconfirmed*) | [[Deployment]] |
| **Run capability** (`run`, `run.person`) | A plugin that starts the project's commands through the core's `run.*` requests, one process tree per run | **No sandbox around the program**: it runs as the person, with their environment and network. The walls are the recorded grant (large, on the add card), who may ask (an agent's tool call, or a view marked `actsForPerson` with `run.person`), the plugin's per-script digest and **Allow**, the approval-mode card for an agent's start, and on Windows the plain-argument rule for `.cmd` launchers. The core checks `cwd`, `env` names and sizes but **cannot check command text** | [[Runner plugin#Security]], [[Threat model]] |
| **Plugin to plugin** | One plugin's data and views from another | Everything goes through the core ([below](#plugins-talking-to-each-other)). A native backend may ask the core `settings.get`, `slot.call`, `slot.list` and `processes.owners` (who owns each process Papote started, [[Plugin sandbox#Power plugins]]) and nothing else (anything else is answered `-32601`, `native()` in `papote-plugin-host/src/requests.rs`); a runner may also ask `secret.read` | [[Plugin runtime#Slots that plugins offer]] |
| **The grant** | What the person agreed to | `PluginGrant` in SQLite records permissions, the backend kind, the component's SHA-256 and program paths; the start configuration is computed from it. A different kind at start is refused ("add it again"); a changed hash is an update, logged | [[Plugin sandbox#The grant pins the backend]] |
| **What the person is shown** | The decision itself | The add card and the store page list what the plugin may touch, with the sandbox lines and large-permission flags; `unusableHere` names roots that would fail here (`os`, `appData`, `noHome`, `noFolder`); a start that cannot proceed says why; the `permission-refused` card | [[Plugin sandbox#What the person sees before the start: unusableHere]], [[Core tools and cards#add-plugin]], [[Core tools and cards#permission-refused]] |

## Plugins talking to each other
All through the core, never plugin to plugin ([[Plugin runtime#Everything goes through the core backend]]).
- **Links:** any plugin writes one; the scheme's owner opens it and Papote rings it.
- **Lent panes:** added beside another's tab, never changing it.
- **Slots a plugin offers** (*many*, *one* or *chain*): each contributor's view in its own worker, its data reached only through its owner; `slot.call` for data slots ([[Plugin runtime#Slots that plugins offer]]).
- **Dependencies:** soft, by contributing to another's slot (inactive while it is absent); hard, through `requires` with a semver range ([[Plugin manifest#6. Dependencies]]).

Not possible by design: a plugin drawing its own window, or reaching another's data uncontrolled.

## Where the walls are not
The accepted risks ([[Threat model]]):

- **wasmtime and the runner are trusted code**, like the core: a flaw in either breaks the wall.
- **A hard link reaches content outside a root**: the runner does not check link counts ([[Plugin sandbox#Measured on Windows]]).
- **Programs run as the person** and can read what the person can read. `HTTPS_PROXY` is advisory: a program may connect directly.
- **A run started through `run` is a program as the person**, outside any sandbox; the core cannot read the command, so the plugin's digest check is the gate ([[Runner plugin#Security]]).
- **A native backend runs as the person**, with no sandbox and no enforcement of its `permissions`, only advisory proxy variables with a credential.
- **A power plugin has no wall at all**: accepted because its main use is a plugin the person writes for themself; it is labelled wherever it is offered. Its interface code shares Papote's window with the shell, so Papote guards only three things there: the backend's token (the launch seam taken and deleted at boot, a per-start launch key, the `WebSocket` functions kept at boot), and secret values and consent cards (a closed shadow root in the top layer, answered only by trusted presses nobody covers). A guard, not a wall: a determined plugin can still read and change everything else the window shows, and with effort look for a way around them. Safe mode starts Papote without any interface code. In full: [[Plugin sandbox#The line]].
- **The component's own DNS lookups are not checked.**
- **A folder grant reaches everything under it**, for reading or writing. Permissions are all-or-nothing at add time; a careless **Add** grants all that was shown.
- A timeout or a trap loses the component's in-memory state; a plugin keeps what matters in `${data}`.
- A folder on a file system with no file index (FAT, exFAT, some shares) is refused at start rather than trusted ([[Plugin sandbox#Which file roots are allowed]]).

## Styles: `'unsafe-inline'` is kept in `style-src`
**Decided 2026-12-03, checked in the code that day.** Two policies carry `style-src 'unsafe-inline'`, and both stay.

- **The app's CSP**, in `crates/papote-app/tauri.conf.json` (`style-src 'self' 'unsafe-inline'`). CodeMirror 6, through `style-mod`, injects its base and theme CSS as `<style>` elements in the document; `style-mod` uses constructed stylesheets only for shadow roots without a head.
- **Plugin frames**, in `policy()` of `crates/papote-app/src/frame_protocol.rs`: `style-src 'unsafe-inline'` in a sandboxed frame (`sandbox allow-scripts`, an opaque origin). The frame's rendered content (diagrams and the like) adds its own `<style>` elements, so it stays for the same reason.

**A nonce was considered and turned down.** Tauri does not give its per-load nonce to page code, so the nonce would have to be fixed at build time and shipped in `shell/index.html`, where any injected HTML could copy it: little gain. And a nonce in `style-src` makes the browser ignore `'unsafe-inline'`, which would break every other inline style at once.

**The risk that remains is small:** `script-src` is `'self'` only, so injected CSS can change how the page looks but cannot run code. And a drawing someone else made (a view's `ui-svg`, a fence diagram) is put in a shadow root of its own (`shell/src/ui/lib/diagrams/drawingRoot.ts`), so the `<style>` inside its SVG applies to the drawing only and cannot style, hide or relabel the shell.

The second lines (a separate OS user for programs, per-OS walls around the runner, the hosted work box) are on the [[Roadmap#7. Sandbox, second line]].
