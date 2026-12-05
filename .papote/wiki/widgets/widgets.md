# Widgets

**A widget is a component the app shell draws for a plugin's view; the view only names it (a `ui-*` tag with props) and listens to its events, because a worker cannot follow the pointer or stream fast enough to draw it itself** ([[Remote rendering]], [[Plugin runtime#What a view can draw]]). The big self-contained ones, the **rich widgets**, keep their state in the shell (a buffer, a scroll, a drag); only props, events and commands cross the worker boundary.

Tags and props are the contract in `packages/plugin/src/components.ts` (`COMPONENTS`). A new widget kind arrives with a Papote release: the library is part of the versioned contract ([[Updates and distribution]]).

## Rich widgets

| Tag | For | Page |
|---|---|---|
| `ui-code-editor` | The CodeMirror 6 editor: buffer owned by the shell, save, find, inline proposals, huge files, extension points | [[Code editor widget]] |
| `ui-diff` | Two sides compared on `@codemirror/merge`, side by side or inline, read-only or resolving | [[Diff widget]] |
| `ui-log` | Streaming lines with ANSI colours, following the tail, find and filter | [[Log widget]] |
| `ui-terminal` | An interactive terminal on xterm.js for a session the core owns: bytes streamed between the core and the shell, never through the view; input, resize, find, links, replay on attach. Not built yet (design, 2026-12-04) | [[Terminal widget]] |
| `ui-markdown` | A Markdown document: links and anchors, GFM, `[[wiki links]]`, and fenced blocks drawn by a plugin (`shell.fence`: the Diagrams plugin's Mermaid and Salt); large texts parsed in a worker | [[Remote rendering#`ui-markdown`, a Markdown document]], [[Diagrams plugin]] |
| `ui-svg` | An SVG the view made, cleaned and drawn with zoom, pan and maximise (`svg`, `label`, `fit`, `zoom`) | [[Diagrams plugin#The widget: `ui-svg`]] |
| `ui-graph` | Boxes and arrows given as data, laid out and drawn by the shell | [[Graph widget]] |
| `ui-grid`, `ui-grid-cell`, `ui-grid-handle` | A column grid; with `editable`, the shell moves and resizes cells by pointer and keyboard (the Dashboard) | [[Grid widget]] |
| `ui-list`, `ui-tree`, `ui-list-item` | Virtual lists and trees (up to 500,000 rows) with selection, type-ahead, menus and keys | [[Remote rendering#Virtual lists]] |
| `ui-path-field`, `ui-file-dialog` | Pick a file or folder through the server's `fs.list`, limited to the plugin's grants | [[File selector]] |
| `ui-capture` | A veil to select an area, a sketch modal and a PNG to the clipboard | [[Screenshot plugin]] |
| `ui-slot` | Hosts another contribution's view in its own worker: `shell.viewer`, or a slot of the hosting plugin's own view (a Dashboard panel); any other slot draws the fallback, and a *many* slot is not drawn whole | [[Remote rendering#Hosting a lent view, and the editable grid]] |

## Plain components

Each is a tag the shell draws, with props and the `tone`, `size` and `emphasis` design props, never CSS ([[Remote rendering#Styling: design props, no CSS]]).

| Group | Tags | Notes |
|---|---|---|
| Layout | `ui-stack`, `ui-row`, `ui-divider`, `ui-scroll`, `ui-panel`, `ui-splitter` | [[Remote rendering#Choices, pickers, pane rails and splitters]] |
| Text | `ui-text`, `ui-heading`, `ui-code`, `ui-link` | `ui-link` takes in-app routes, `papote:` links and a plugin's schemes |
| Controls | `ui-button`, `ui-icon-button`, `ui-text-field`, `ui-text-area` | The shell owns a text field's value ([[Remote rendering#Text fields: the shell owns the value]]) |
| Choices | `ui-select`, `ui-segmented`, `ui-checkbox`, `ui-switch`, `ui-radio-group`, `ui-listbox` | |
| Navigation | `ui-tabs`, `ui-tab`, `ui-rail`, `ui-rail-item` | Tab strip with reorder ([[UI component guidelines#Drag to reorder]]); pane rail |
| Overlays | `ui-menu`, `ui-menu-item`, `ui-popover`, `ui-dialog`, `ui-tooltip` | Drawn above everything, so Ctrl K and focus keep working |
| Data display | `ui-badge`, `ui-chip`, `ui-table`, `ui-table-row`, `ui-progress`, `ui-spinner`, `ui-empty`, `ui-avatar` | `ui-table` is not virtual ([[Remote rendering#The rest of the first component set]]) |

Rules every shell component follows, and the library the shell draws its own screens with: [[UI component guidelines]]. How the contract relates to the plugin SDK: [[Plugin SDK]].
