What the UI lib, the SDK view helpers and the shell still lack for every Papote plugin to be built from lib components alone, and where plugins still keep their own copy of something the lib now offers. It is for whoever extends `@papote/plugin` or `shell/src/ui/lib`, and for the plugin writers who move a plugin onto the lib.

**Checked 2026-12-07** against `packages/plugin/src` and the views of the 18 plugins under `plugins/`, after the first audit (2026-12-06). Line numbers drift. See [[Plugin SDK]] for the SDK and [[UI component guidelines]] for the rules a component follows. What only the music plugin needs (instruments, audio, MIDI) is on [[Music plugin needs]].

## Rule
**Every UI component lives in the lib. When a plugin needs one member of a family, the whole family is added** (a bar chart brings line, area, sparkline and the axes with it), so that no plugin draws or re-implements what another needs.

## What the lib offers now
Most of the first audit's list is in the lib (`packages/plugin/src/components.ts`, 92 tags):

- **Charts:** `ui-chart` (line, area, bar, sparkline, donut, heatmap), `ui-legend`, `niceMax`/`niceScale`, a theme palette. A series' `null` is a missing sample (`ChartSeries.values` is `(number | null)[]`): a line or an area breaks there, a lone sample between two gaps is a dot, a bar is not drawn, a donut slice counts it as 0, and the tooltip says "no sample". The shell sends theme tokens to views (`RemoteView.tsx`, `themeTokens`).
- **Meters and status:** `ui-progress` with segments, `ui-meter`, `ui-gauge`, `ui-status-dot`, `ui-status` on one state vocabulary (`STATUS_STATES`, `toneOfState`, `iconOfState`), `ui-time` (relative, duration, countdown).
- **Data display:** `ui-table` with sort, row kinds (total, group), span rows, row events (`rowclick`, `rowcontextmenu`, a row `menu`) and rows that move (`reorderable`), `ui-list` rows that move, `ui-kv`, `ui-stat`, `ui-card` (optional title, `ui-card-header`), `ui-badge` `mark`, `ui-findings`, `ui-file-icon` (`fileIconOf`), `ui-item-list` (rows with links, sort).
- **Menus:** `ui-menu-heading` and submenus (a `ui-menu-item` holding items, 3 levels at most).
- **Feedback:** `ui-callout`, `ui-error-state`, `ui-confirm`, `ui-form-dialog`, `ui-disclosure`.
- **Navigation:** `ui-breadcrumb`, `ui-toolbar` with overflow, `ui-split-button`, `ui-picker`; `ui-tabs` and `ui-segmented` collapse when narrow. `ui-page-header` (with `ui-page-meta`) and `ui-page-toolbar` (built 2026-12-11, [[Remote rendering]]): the one head of every plugin tab and sub-view; no plugin uses them yet, each still draws its own `ui-heading` and `ui-toolbar` head until moved onto them.
- **Forms:** `ui-slider`, `ui-range-slider`, `ui-number-field`, `ui-combobox`, `ui-multi-picker`, `ui-tag-input`, `ui-kv-editor`, `ui-icon-picker` (`ICON_CATALOGUE`), field hints and errors (`FieldNotes`), `truncate` on `ui-text`.
- **Graph:** `ui-graph` has groups, a legend, toggles and a context menu.
- **Copy:** `ui-copy-button`, `ui-code-block`.
- **Git:** `ui-commit-list` (with graph), `ui-blame`, `ui-conflict`, a whitespace option on `ui-diff`.
- **SDK helpers (`@papote/plugin/view`):** i18n (`catalogue`, `fill`, `pluralKey`), `poller`/`createPoller`, `formats` (bytes, ago…), `LiveText`/`LiveProp`/`Region`/`refill`, `ask`, `isObject`/`reason`/`errorMessage`, `flattenTree`/`TreeRows`, `fileLink`, `debounce`, `dirOf`/`nameOf`/`splitPath`, `plain`, `folderTree`/`crumbs`, `virtualRows`, `logAppender`.
- **Shell:** `watchPaths` (file watch), `revealFolder`.

Most plugins use them: wiki and mockups (breadcrumb, confirm, form dialog, combobox, error state, `ui-tree`), git (commit list, blame, conflict, toolbar, callout), runner (status, time, item list, kv editor), monitor (chart, status dot, kv), claude (meter, status, kv), demo (stat, table), docker (table, status, callout, toolbar, graph, code block), terminal (confirm, kv editor, icon picker, path field), dashboard (form dialog, confirm, icon picker), files (form dialog, callout, copy button). The pollers of monitor, claude and files run on the SDK's.

## Still open in the lib, the SDK and the shell
- **Rail badge update** `badge.changed` (git README): no badge call in the SDK.
- **Events instead of polling** for the terminal session list, `ui-browser` navigation, agent pages, security scan progress and docker containers. Not checked again on 2026-12-07.
- **`ui-panel` clips its content:** runner `form.ts:155` still avoids it for that reason.
- **A hosted view's `navigate` is ignored** (runner `panel/runs.ts`). Not checked again.
- **Sub-views in the tab header** like a `useTabViews` hook (guess, no equivalent found).

## Plugins still off the lib
- **Security** (`views/tab.ts`): findings drawn as `ui-stack`/`ui-badge`/`ui-text` rows instead of `ui-findings`; Mark safe and the TruffleHog consent built on `ui-dialog` instead of `ui-form-dialog`/`ui-confirm`; section filters as `ui-chip`s instead of `ui-segmented`; "show more" buttons instead of `ui-disclosure`; the whole view rebuilt by `render()` on each change.
- **Runner:** the Folder field is a `ui-text-field` (`form.ts:160`) where `ui-path-field` exists; `tab.ts` rebuilds the whole view (`render()`).
- **Docker:** rebuilds its whole view on each update (`tab.ts`, `render()`).
- **Git:** the branch picker is a `ui-chip` plus popover (`branchView.ts:53`) where `ui-picker` exists.
- **Dashboard:** keeps its own `catalogue()` in `views/strings.ts` instead of the SDK's i18n; layout placement is kept in both TS (`shared/layout.ts`) and Rust (`backend/src/layout.rs`), synced by shared tests (the shell grid could own it; guess).
- **Monitor:** still two poller classes (`shared/poller.ts`, `panels/health/poll.ts`), both on `createPoller`.
- **Files:** the backend's `kind.rs` keeps a file-type table beside the SDK's `fileIconOf`; no view uses `ui-file-icon`.
- **Diagrams and mockups** keep a default theme (`frame/theme.ts`, hex colours) used when the shell sends none; mockups' `html` kind draws its own HTML as an SVG picture (`frame/picture.ts`), which is its job, not a gap.
- **Clean:** screenshot and dice-faces (backend only).

## Lib components no plugin uses yet
`ui-findings`, `ui-gauge`, `ui-picker`, `ui-split-button`, `ui-slider`, `ui-range-slider`, `ui-number-field`, `ui-multi-picker`, `ui-tag-input`, `ui-legend`, `ui-file-icon`. Some wait for the music plugin (sliders, number field); the others are listed above under the plugin that should use them.
