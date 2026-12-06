Audit of what the UI lib, the SDK view helpers, the shell and the core lack for every Papote plugin to be built from lib components alone. It is for whoever extends `@papote/plugin` or `shell/src/ui/lib`, and for the plugin writers who today copy code between plugins.

**Audited 2026-12-06**, against all 18 plugins under `plugins/`, the music/piano app (`C:\projects\music`, an AIDE plugin) and AIDE's Docker plugin. Items marked **(guess)** were inferred, not confirmed in the code. File references come from the audit and were not all re-checked; line numbers drift. See [[Plugin SDK]] for the SDK and [[UI component guidelines]] for the rules a component follows. What only the music plugin needs (instruments, audio, MIDI) is on [[Music plugin needs]].

## Rule
**Every UI component lives in the lib. When a plugin needs one member of a family, the whole family is added** (a bar chart brings line, area, sparkline and the axes with it), so that no plugin draws or re-implements what another needs.

## UI lib (`@papote/plugin` + `shell/src/ui/lib`)

### Charts
Monitor hand-draws them as SVG strings (`monitor/views/shared/chart.ts`: `areaChart`, `meter`, `niceMax`, `palette`; used in `overview/tiles.ts`, `memory/byKind.ts`, `processes/drawer.ts`, `panels/health/draw.ts`). The music plugin needs them too (`training-ui.js`, `plugin.js`; see [[Music plugin needs]]).

- Line, area (stacked), bar (stacked/grouped), sparkline, donut (guess, family), heatmap / level grid.
- Axis with ticks, legend with colour swatches, tooltip/crosshair, threshold/reference line, peak marker, "nice" scale, theme-aware categorical palette.
- Prerequisites in the shell: send theme tokens to views (`RemoteView.tsx:97` always sends `tokens: {}`; monitor hard-codes hex in `palette.ts`; diagrams keeps a copy of the shell's `diagramTheme.ts`); allow `ui-svg` under 48 px without a frame (`DiagramViewer.tsx:202`).

### Meters and status
- `ui-progress` with a threshold and segments (monitor `tiles.ts:6`: "ui-progress draws no threshold"), a labelled meter (claude `draw.ts:110`), a radial gauge (guess).
- Status dot (monitor `processes/table.ts:126` uses a "●" text).
- Status badge on one shared state vocabulary (running/succeeded/failed/stopped…). Today each maps state to tone itself: runner `rows.ts`, docker `rows.ts` (3 maps) and `model.ts`, security `tab.ts:179`, claude `model.ts`, git `letterTone`. The shell already has `statusIcons.tsx`.
- Self-updating time `ui-time`: relative ("4 s ago"), duration, countdown (runner redraws on 30 s / 1 min timers; AIDE docker `useNow.ts`).

### Data display
- **`ui-table`:** sortable headers with `aria-sort` (monitor `processes.ts:53` uses a select and a direction button); row selection and events (none today); tree rows with guides and expander (monitor `table.ts:26` draws "│ ├ └"); total/group rows (`disk/storage.ts:93`); columns that hide when narrow (runner `history.ts:66`, monitor `storage.ts:52`); virtual mode.
- **Key-value list:** claude `cliFacts`, runner `detail.ts:81`, docker `rows.ts:52`, security `tab.ts:254`, monitor `drawer.ts:39`, AIDE docker `ServiceDetail` (`<dl>`).
- **Stat/KPI tile with delta:** about 5 copies (monitor `tiles.ts`, `health/draw.ts`, `storage.ts`, demo `panel.ts`, demo `tab.ts`).
- **Card with header** (title, subtitle, actions): monitor `byKind`/`consumers`/`side`/`tiles`, dashboard `frame.ts`, wiki `listing.ts`, mockups `mockupsTab.ts`.
- **Findings/problems list:** grouped, counts, severity, location link (security `tab.ts:380`, git `pane.ts:124`; rust/typescript diagnostics have no view, and probably need one (guess)).
- **`ui-list-item` that can hold links and several lines:** runner `panel/runs.ts:63` avoids `ui-list` because "a list's row holds no link"; also security, wiki search `pages.ts:253`, mockups `pane.ts:84`.
- **File-type icon from a path:** files `address.ts:68` and the backend `kind.rs` keep the same table in TS and Rust.
- **Sorting, paging and drag-reorder for `ui-list`:** the shell has `SelectList`, `SelectListBar`, `listOrder.ts`, `rowDrag.ts`/`dragGhost.ts`, but plugins cannot use them.

### Feedback
- **Callout/banner** with dismiss and a Details toggle: git `branchView.ts:30,215`, runner `tab.ts:340`, docker `tab.ts:210`, files `diskSync.ts:242`, monitor `health/draw.ts:163`, wiki/mockups notice lines.
- **Error state with Try again**, a `ui-empty` variant (5 copies): wiki `wikiTab.ts:237`, mockups `mockupsTab.ts:132`, git `pane.ts:105` / `gitTab.ts:104`, runner `panel/runs.ts:73`, claude `draw.ts:87`.
- **Confirm dialog and form dialog with an error line** (7 copies): runner `detail.ts:224`, `history.ts:95`; docker `tab.ts:222`; terminal `dialog.ts`; wiki `listing.ts`; mockups `mockupsTab.ts:185`; dashboard `dialogs.ts`; files `dialogs.ts`.
- **Disclosure/accordion:** docker `tab.ts:215`, wiki `pageView.ts:53`, mockups `pane.ts:110` (▸/▾), AIDE docker (3× `<details>`).

### Navigation
- Breadcrumb (wiki `listing.ts:55`, mockups `mockupsTab.ts:136`).
- Toolbar with overflow menu (git `gitTab.ts:150`, browser `tab.ts:94`, docker `scanBar`, security `tab.ts:356`); split button start/stop/restart.
- Tabs that collapse into a picker when narrow (dashboard `bar.ts:83`); a segmented control that switches to a select when compact (demo `panel.ts:36`).
- Picker button: chip + popover + listbox (dashboard `bar.ts:104`, git `branchView.ts:66`).

### Forms
- **`ui-slider`:** the shell's `Slider.tsx` exists but is not offered to plugins. Also a range slider and a number field (the music plugin's seek, volume and fade settings).
- **Combobox** (wiki `forms.ts:74`, mockups `forms.ts:39`: folder field + chips); **multi-select picker with filter** (AIDE docker `FocusPicker.tsx`; `ui-listbox` is single-choice); tag input.
- **Key-value editor for env vars:** runner `form.ts:132` (field pairs); terminal `profiles.ts:110` and `custom.ts:125` (a KEY=VALUE textarea and a parser).
- **Hint and error text on fields:** runner `form.ts:125`, wiki `forms.ts:86`, mockups `forms.ts:57`, terminal `profiles.ts:121`; a truncation prop on `ui-text` (terminal `profiles.ts:60`).
- **Icon picker and icon catalogue:** dashboard `model.ts:176`, terminal `custom.ts:39`, mockups `model.ts:110` each keep their own list.

### Graph (`ui-graph`)
- Minimap (AIDE docker `GraphViewport.tsx:266`).
- Right-click menu per node (only `select` today; AIDE docker `ConnectionsGraph` `onMenu`, `serviceMenu.ts`).
- Node badges and a second line; edge labels for the selected node; legend (`ConnectionsView.tsx:936`); focus/neighbour highlight; collapsible groups.

### Copy
- Copy button; code block with copy (needs the clipboard API under [[#Shell and core]]).

### Git
From `plugins/git/README.md`: a whitespace option on `ui-diff`; several icons per gutter line and gutter actions (popover/handler); blame column; commit list; commit graph; conflict view.

## SDK helpers (`@papote/plugin/view`)
Each is copied many times today.

| Helper | Copies today |
|---|---|
| i18n `supported` / `fill` / plurals | 10 (`strings.ts` of files, dashboard, demo, runner, git, wiki, claude, terminal, mockups; monitor `shared/i18n.ts`) |
| Poller that pauses when hidden, never overlaps and drops stale answers | about 11: monitor `poller.ts` and `panels/health/poll.ts` (the same class twice); files `diskWatch.ts`; terminal `poll.ts`; runner `tab.ts:90`, `panel/runs.ts:134`; docker `tab.ts:107`; git `branch.ts:28`; security `tab.ts:122`; claude `refresher.ts`; browser `tab.ts:218` |
| Formatters: bytes, duration, relative, when | 4+, and they disagree (see below) |
| Keyed partial redraw (`LiveText`/`LiveProp`/`Holder`, `Box`, `Place`, `Region`, refill) | 8+: monitor `live.ts`, files `box.ts`, dashboard `bar.ts`, claude `draw.ts:73`, terminal `agentbar.ts`/`ended.ts`, runner `place.ts`, git `branchView.ts:17`. Wiki, mockups, security and docker rebuild the whole root |
| Checked backend call returning ok-or-reason (`ask`) + `errorMessage` | 5 (git, wiki, mockups `data.ts` identical; claude; docker) + about 10 one-liners |
| Shape guards `isObject` / `reason` | 10+ |
| Tree flattening model for `ui-tree` | 3 (files `tree.ts`, `searchModel.ts`, `referencesModel.ts`) |
| Link to a file at a line | 4 (demo `logLinks.ts`, runner `logModel.ts`, git `model.ts`, wiki `wikiTab.ts`) |
| Debounce; path helpers `dirOf`/`nameOf`/`splitPath`; cleaning control/bidi characters from text (docker `answers.ts` `plain`) | several |

**The formatters disagree:**
- Bytes: binary with 3 significant digits (monitor `format.ts`), binary with 1 decimal (files `strings.ts:164`), decimal kB/MB (runner `strings.ts:262`), "kb" (dashboard).
- "When": within a week (monitor) against same day (runner).
- "Ago": separate versions in git `branchModel.ts:168` and claude `strings.ts:158`.

## Shell and core
- **Clipboard write from a view.** Monitor dropped Copy PID/command line; docker falls back to a text area; the mockups embed snippet. The `clipboard.write` grant exists but only shell widgets use it.
- **File watch** `papote:watch`: files polls `editor.version` every 2 s; git polls every 60 s.
- **Events instead of polling:** the terminal session list, `ui-browser` navigation and agent pages (only live/held/error today), security scan progress, docker containers.
- **Rail badge update** `badge.changed` (git README).
- **Reveal a local folder outside the workspace** ("Show in Explorer", monitor `storage.ts`).
- **Small fixes:** a hosted view's `navigate` is ignored (runner `panel/runs.ts:8`); `ui-panel` clips its content (runner `form.ts:166`); sub-views in the tab header like AIDE's `useTabViews` (guess, no equivalent found).
- **Render a `ui` tree as a static picture.** Mockups re-implements every component in HTML/CSS (`frame/uiTags.ts`, `uiHtml.ts`, glyphs instead of Lucide icons in `uiParts.ts`) and imports diagrams' code directly.

## Code in Papote plugins to merge into the lib
- **Wiki and mockups are near twins:** model (`FOLDER_PART`, `routeOf`, `folderTree`, `findFolder`, `crumbs`), breadcrumb, folder/item cards, inline delete confirm, `failure()` with Try again, folder field, `data.ts`. Mockups builds its own tree (`pane.ts:103`) instead of using `ui-tree`.
- **Docker:** log lines as separate `ui-text` (`tab.ts:289`) instead of `ui-log` + `createLogAppender`; `ui-chip` toggles (`tab.ts:344,386`) instead of `ui-segmented`/`ui-tabs`; `ui-row` rows instead of `ui-table`; it rebuilds its whole view on each update (`tab.ts:408`).
- **Runner** redeclares the SDK's `Tone` (`rows.ts:8`) and maps status to tone three times (`rows.ts:22`, `logModel.ts:164`, `history.ts:38`).
- **Monitor** has two identical poller classes.
- **Runner** (`form.ts:171`) and **terminal** (`profiles.ts:115`) use a plain text field for folders where `ui-path-field` exists.
- **Dashboard** keeps layout placement in both TS (`shared/layout.ts`) and Rust (`backend/src/layout.rs`), synced by shared tests; the shell grid could own it (guess).
- **Clean:** screenshot and dice-faces (backend only). Diagrams' only gap is the theme copy.

## Possible bug (unverified)
`plugins/claude/views/refresher.ts:13` uses `setInterval` and never checks visibility, though its comment says it reads only while the view is shown.

## Status
**Audit only, 2026-12-06.** Nothing in this page is built; each item is a gap in the code as audited.
