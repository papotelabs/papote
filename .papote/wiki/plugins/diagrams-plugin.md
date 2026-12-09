# Diagrams plugin

A plugin that, once added to a workspace, draws fenced `mermaid` and `salt` blocks in every Markdown document Papote shows (the Files tab's Rendered mode, Wiki pages, Dashboard notes, any `ui-markdown`, an agent's settled reply), with **zoom, pan and maximise** on each drawing. Without it, those blocks show as code.

It is built on two things the core offers every plugin, never this one alone:

- **`shell.fence`**, a core slot: a plugin draws the fenced blocks of the languages it names.
- **Render frames**: a plugin's own drawing code, run in a hidden sandboxed iframe, which turns text into an SVG the shell shows.

The next plugin of this kind (Graphviz, PlantUML, KaTeX, a chart language) is a plugin and needs nothing new in the core. The [[Mockups plugin]] reuses this plugin's `shell.fence` slot and render frame, and bundles this plugin's Salt drawing into its own frame.

## Why it is a plugin with a frame

- **Mermaid cannot draw in the main page.** Mermaid assigns `valueOf` on an object that inherits it, which throws when `Object.prototype` is frozen (JavaScript's "override mistake"). The app freezes it in the main frame for safety, so Mermaid draws in a frame whose realm is not frozen (see [[#The frame's realm]]).
- **A plugin cannot draw by itself.** A view is a Web Worker that sends a tree of library components ([[Plugin runtime]]). It has no DOM, and Mermaid needs one to measure text.
- **The core does not grow for each language.** Mermaid is about 5 MB; keeping it in the shell would cost one parser per diagram language. A slot and a frame are written once. The shell keeps only the frame host, the SVG cleaner and the viewer.

## What the person sees

```salt
{+
  {* Rendered | Text }
  ## Request flow
  {+
    . | . | [−] | [+] | [Fit] | [⤢]
    "        (the diagram)        "
  }
}
```

- **In the document:** the drawing is fitted to the column's width, never wider than drawn, its box at most 70% of the window's height, with its language in the corner. A toolbar shows on hover and on keyboard focus: **Zoom out**, **Zoom in**, **Fit**, **Maximise**. The wheel scrolls the document. **Ctrl + wheel** (or pinch) zooms around the pointer. Dragging pans (with pointer capture). Double-click fits.
- **Maximised:** a modal `<dialog>` in a Portal, with the same toolbar plus **Actual size (100%)** and **Close**. The same SVG element is moved into it, from the column's shadow root to the dialog's (`drawInShadow` in `drawingRoot.ts`), not copied, so its ids stay unique; the document shows "Shown maximised." meanwhile. The plain wheel zooms there, and fit may go up to 4×. **Escape** or Close returns to the document, and focus goes back to the Maximise button.
- **Keyboard** (the figure focused): `+`/`=` and `-` zoom, `0` fits, arrows pan by 40 px, `Enter` maximises. Zoom runs from 10% to 800%. Buttons have names, and the figure keeps the diagram's `aria-label`.
- **While drawing:** "Drawing the diagram…". **On failure:** the block as code with the reason under it (`Undrawn`).
- **Plugin missing or off:** the block is plain code, with no note. A language whose plugin goes away mid-document is drawn as code too.

The zoom math is pure functions in `ui/lib/diagrams/zoom.ts` (`fitScale`, `fitView`, `clampView`, `zoomAt`, `panBy`, `naturalSize`); the viewer is `ui/lib/diagrams/DiagramViewer.tsx`, and `ui/lib/diagrams/drawingRoot.ts` puts each drawing in a shadow root of its own. Tests: `shell/test/zoom.test.ts`.

## The core: `shell.fence`

A core slot of kind **one per language**, like `shell.viewer` is one per type ([[Plugin manifest]]).

| Field | Meaning |
|---|---|
| `id`, `title` | Bare id; title shown in Settings when two plugins claim a language |
| `langs` | Fence languages, lower case (`["mermaid"]`, `["salt"]`) |
| `frame` | The render frame module that draws them |
| `priority` | Tie-break, as `shell.viewer` |

- `FenceEntry` and `check_fence_langs` are in `crates/papote-core/src/plugin/slots.rs`. `Contributions::fences` and `frames()` are in `contribute.rs`; a language may be named only once in a plugin, and `named()` lists the fences for the add card. `PluginView::fences` is in `view.rs` (optional, defaults to empty) and is filled in `crates/papote-plugin-host/src/added.rs`. Bindings: `bindings/FenceEntry.ts`.
- **Who draws a language:** `fenceOwners(snapshot)` in `shell/src/plugins/fences.ts`. The highest `priority` wins, then the first plugin added. A failed plugin, or one not added, draws nothing.
- `useFenceDiagrams()` in `ui/lib/diagrams/fenceDiagrams.tsx` is shared by `ui-markdown` (`Markdown.tsx`) and an agent's settled reply (`MessageMarkdown.tsx`). It answers `undefined` when no plugin draws a language, so the block stays code. Outside a workspace nothing is drawn.
- `FrameDiagram` (in `MarkdownDiagram.tsx`) draws the block with the viewer, and draws again when the source, the drawer or the theme changes.
- Tests: `contribute_tests.rs` (`fences_are_typed_…`, `bad_fences_are_refused`).

## The core: render frames

A **render frame** is a plugin module that runs in a **hidden** iframe and turns text into a picture. The shell never shows the frame. It shows the SVG the frame answers, after cleaning it. The shell therefore still draws everything the person touches ([[Plugin runtime]]: the shell cannot draw into a frame).

**Manifest:** the `frame` key of each `shell.fence` entry names the module (`"frame": "dist/frame/draw.js"`); entries may share one. The catalog lists them as the plugin's frames (`Contributions::frames()`). Each is one self-contained file of at most **8 MiB** (`MAX_FRAME`, in `api.rs`; `plugin.view` serves it). Views keep their 2 MiB. The catalog refuses a manifest whose frame file is missing (`catalog.rs`), and `named_files.rs` counts frames among the plugin's files.

### The loader page: the `papote-frame` scheme

The frame is **one static loader page** served by the app under a custom URI scheme, `papote-frame`, in `crates/papote-app/src/frame_protocol.rs` (registered in `main.rs` with `register_uri_scheme_protocol`). The shell fetches the plugin's frame module with `plugin.view`, exactly as for a view, and posts its text to the loader. The loader makes a Blob URL in its own opaque realm and imports it. The app never needs to know where plugins live, and the server has no HTTP route for it.

- It serves `GET /` (the page) and `/loader.js`; any other path is 404 and any other method 405. Every answer carries `nosniff` and `no-store` and the frame's own CSP:
  - `sandbox allow-scripts`, so the page is opaque even if an iframe leaves out `sandbox`;
  - `default-src 'none'`, with no `connect-src` and no `unsafe-eval`, so the frame makes no request at all;
  - `script-src` for the scheme's two origins and `blob:`; `style-src 'unsafe-inline'`; `img-src data:`; `font-src data:`;
  - `frame-ancestors` for the shell's origins only (`tauri.localhost`, `tauri://localhost`, and, in a debug build that loads the Vite dev server, the one origin of `devUrl` in `tauri.conf.json`, not both `127.0.0.1:1420` and `localhost:1420`).
- The app's CSP (`tauri.conf.json`) and the shell's dev meta tag (`shell/index.html`) both have `frame-src http://papote-frame.localhost papote-frame://localhost http: https:`: the first two are this frame's origins (the first on Windows, the second elsewhere), and `http:` and `https:` let `ui-frame` load other sites. A shell test (`shell/test/csp.test.ts`) checks that the two `frame-src` directives name the same sources. The CSP does not limit a frame to one plugin's origins: the shell does that per plugin (`planFrame` in `shell/src/plugins/frameOrigin.ts`, see [[Plugin sandbox#ui-frame and frames]]).
- Tests: `frame_protocol_tests.rs` (what is served, the policy on every answer, that the loader talks only to its parent and never evals).

### Isolation

- `sandbox="allow-scripts"` only: an opaque origin, with no same-origin, popups, forms, top navigation, storage or cookies. The frame cannot reach the page, the token or the socket.
- The frame is `aria-hidden`, out of the tab order, laid out off-screen at 1600×1200 and `visibility: hidden`, so Mermaid can measure its text.
- **Permissions:** none. A frame reads nothing and reaches nothing. The add-plugin card says "draws Mermaid and Salt blocks; reaches nothing".

### The frame's realm

Tauri's own `freezePrototype` freezes `Object.prototype` in **every** frame, so it is `false` in `tauri.conf.json`. The app freezes the main frame itself: `FREEZE_SCRIPT` in `main.rs` (`if (window.top === window) Object.freeze(Object.prototype);`) is an `initialization_script` that runs before the page's own scripts. `INIT_SCRIPT` (the `__PAPOTE_LAUNCH__` seam) has the same `window.top === window` guard. Neither reaches a render frame, whose `Object.prototype` is not frozen. The loader reports `ready { frozen }`, and the host refuses a frozen realm.

### What the frame gets, and what stops a call from it

From the sources of tauri 2.11.6, tauri-runtime-wry 2.11.4 and wry 0.55.1 (the versions in `Cargo.lock`):

- On Windows, every Tauri initialization script reaches sub-frames (wry: "scripts are always added to subframes regardless of the `for_main_frame_only` option"). So the frame has `window.__TAURI_INTERNALS__`, its `invoke`, the per-launch invoke key and `window.ipc.postMessage`. The `window.top === window` guards only keep out the freeze and the launch seam; they are not what protects the IPC.
- **What stops a call:**
  1. The custom-protocol path (`fetch` to `http://ipc.localhost`) is blocked twice. The frame's CSP has no `connect-src`, so the fetch is never sent. If it were, a sandboxed frame's `Origin` is `null`, and `ipc/protocol.rs` refuses an Origin that does not parse as a URL.
  2. The postMessage path: wry listens only to `ICoreWebView2::WebMessageReceived`, which takes messages from the top-level document. A frame's `chrome.webview.postMessage` goes to `CoreWebView2Frame`, which wry never registers. This is from WebView2's documentation; *unconfirmed in the app*.
  3. Tauri's `ipc.js` forwards `message` events into the IPC only under the `isolation` pattern. The app uses the default (`brownfield`), so a frame's `postMessage` to the shell reaches only the frame host, which checks the sender and the shape.
- **Latent weakness:** Tauri's `is_local_url` counts any registered custom scheme as local, `papote-frame` included. If a message from the frame reached the IPC handler (point 2 failing), it could call the app's commands, among them `launch`, which checks only the webview's label (shared by the frame) and answers the server's port and token. Point 2 is the one that matters.

### Protocol

Loader ↔ shell, `{ papoteFrame: 1, kind, … }`, to and from `window.parent` only:

- `ready { frozen }`, sent when the loader starts;
- `load { source }`, answered by `loaded` or `failed { error }`. The module must export `draw({ lang, source, theme })`, returning an SVG string or `{ svg }`;
- `draw { id, lang, source, theme }`, answered by `drawn { id, svg | error }`, one draw at a time in the order asked.

`theme` holds the app's tokens and font, from `diagramTheme.ts`: `dark`, `font`, `surface`, `surface2`, `text`, `muted`, `border`, `accent`, `accentSoft`. The drawing is drawn again on a theme switch.

### The frame host

`shell/src/plugins/frameHost.ts` has `FrameHost` and `mountIframe`; `shell/src/state/frames.ts` holds the page's instance (`drawInFrame`, `stopFrames`) and fetches the module with `plugin.view`. `forgetViews` and `forgetViewsEverywhere` stop a plugin's frames. It is kept apart from `state/plugins.ts`, so a Markdown block does not load all the plugin state.

| Rule | Value |
|---|---|
| Frames | One hidden frame per workspace, plugin and module, started on the first draw (`ready` → `load` → `loaded`) |
| Concurrency | One draw at a time |
| Time | 15 s to start, 10 s per draw; an overrun stops the frame and the next draw starts a new one |
| Idle | The frame stops after 5 minutes idle |
| Source cap | 256 KiB |
| SVG cap | 2,000,000 characters |
| Messages | Taken only from the frame's own window |

**The cleaner** is `svgClean.ts`: the SVG is parsed in an inert document and cleaned by the shell, with no scripts, handlers, foreign elements or links that are not `#fragments`. It drops attributes with a non-`#` `url()`; `<style>` blocks with `@import`, `@property`, `@font-face`, an at-rule name written with an escape (`@\69mport`) or a non-`#` `url()` (a custom property and a font face are global even from a shadow root); and a `<set>` or `<animate>` whose `attributeName` is a link (`href`, `src`…) or a handler (`on…`). It keeps `foreignObject` for Mermaid's labels. The cleaned SVG is drawn in a shadow root of its own (`drawingRoot.ts`), so a `<style>` it keeps styles the drawing only; the graph widget's own drawing (`RemoteGraph`, `inPage`) is the exception, drawn in the page. Tests: `shell/test/svgClean.hostile.test.ts`. Tests: `shell/test/frameHost.test.ts` (the picking rule, the URL per platform, the start, load and draw sequence, order, refusals, timeouts, caps, idle stop and plugin stop).

## The widget: `ui-svg`

A plugin view may show an SVG it made itself (a chart, a picture) with the same viewer. Props: `svg` (the markup, at most 2,000,000 characters, cleaned with `svgOf`), `label`, `fit` (`width`, default, or `none`), `zoom` (default `true`: the toolbar and maximise). It sends no events and has no children. It is declared in `packages/plugin/src/components.ts`, drawn by `ui/plugins/RemoteSvg.tsx` (a bad picture shows why in its place) and listed in [[Widgets]]. The viewer's icons (`zoom-in`, `zoom-out`, `scan`, `minimize-2`, `maximize-2`) are in `ui/lib/zoomIcons.tsx`, spread into `Icon.tsx`.

## The plugin: `plugins/diagrams`

- **id `diagrams`, name "Diagrams"**, version 0.1.2, category Writing. No permission, no backend and no view. Files: `plugin.json`, `GUIDE.md`, `package.json`, `tsconfig.json`, `vitest.config.ts`, `.gitignore` (`dist/`).
- `contribute` has two `shell.fence` entries, `mermaid` and `salt`, each with its own `frame` key naming the same module, `dist/frame/draw.js`.
- **The frame** `frame/draw.ts` exports `draw({ lang, source, theme })`. Mermaid is bundled whole, with `securityLevel: 'strict'`, `suppressErrorRendering`, the `base` theme fed from `theme`, and one render at a time. Salt goes through `frame/salt.ts` (the parser) and `frame/saltSvg.ts`. The parser reads `{` as a plain group, `{+` as a framed group and `{#` as a framed group with lines between cells; the other marks after `{` (`!`, `-`, `*`, `/`, `T`, `^`, `S`) are read as a plain group. A mark is recognised by the class `/[+!-*/T^S#]/`, with the `-` escaped: unescaped, `!-*` is a range that takes `"`, `(` and `#` for marks, so a `{` followed by `"` or `(` (`{ {"field" | [Go] } }`) would lose that character from its first widget. Only a mark in the class is taken; any other character after `{` stays the first cell's text.
- **The Salt SVG:** `saltSvg.ts` is pure, so it is tested in Node. Each group is a grid whose columns line up, text widths are estimated from the characters, framed groups are boxed, `{#` groups have lines between cells, a row of one separator spans the group, and every text is escaped.
- **The theme:** `frame/theme.ts` has `themeOf`, which takes each colour and the font from the shell and refuses any value with markup or `url(`.
- **The bundle:** `pnpm build` runs esbuild (`--bundle --minify --format=esm`) into one file with no `import()`, 5.14 MiB, under `MAX_FRAME`.
- **Tests:** 29 tests in 3 files: `test/salt.test.ts` (the widgets, column alignment, escaping, nested and lined groups, the theme check), `test/parser.test.ts` (the Salt parser, the group marks included) and `test/hostile.test.ts` (hostile input to the frame's Salt path).
- **Salt in the Mockups frame:** `plugins/mockups/frame/draw.ts` imports `salt.ts` and `saltSvg.ts` from this plugin at build time, so the Mockups plugin's wireframes are drawn by the same parser and drawing, bundled into its own frame ([[Mockups plugin]]); a change to either file changes both.
- **Known limit:** the bundle holds one `new Function(...)`, in d3-dsv's CSV reader, used only by Mermaid's `sankey-beta`. The frame's CSP allows no eval, so a sankey diagram fails with an eval error shown under its block. The frame stays without `unsafe-eval`.
- `GUIDE.md` says a `mermaid` or `salt` fenced block is drawn as a diagram in every Markdown document. The Wiki plugin's guide says the blocks are drawn when the Diagrams plugin is added ([[Wiki plugin]]).

## What the shell no longer holds

Mermaid and Salt are not in the shell: no `mermaid` dependency, no `mermaid.ts`, `SaltView.tsx` or `state/salt.ts`, and no `DIAGRAM_LANGS`. `state/diagram.ts` keeps only `drawSafely` and `drawingError` (tests in `shell/test/diagrams.test.ts`). `MarkdownDiagram.tsx` keeps `FrameDiagram`, `Undrawn` and the busy frame. See [[Remote rendering]] for how the shell draws other Markdown.

On a remote backend ([[Deployment]]), the frame module is served like view modules.
