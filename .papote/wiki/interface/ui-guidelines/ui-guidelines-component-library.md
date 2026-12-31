# UI guidelines › Component library

**Rule: the shell draws its UI only with the components of `shell/src/ui/lib/`, the same drawing plugin views get through the contract** ([components.ts](file:packages/plugin/src/components.ts)). Screens then look and behave alike (focus, keys, ARIA), and a fix reaches both. Part of [[UI component guidelines]].

- **A missing component is added to the contract, not drawn by hand:** an entry in `ComponentProps` ([components.ts](file:packages/plugin/src/components.ts)), `ComponentEvents` ([componentEvents.ts](file:packages/plugin/src/componentEvents.ts)) and `COMPONENTS` ([componentSpecs.ts](file:packages/plugin/src/componentSpecs.ts)), its drawing in `shell/src/ui/lib/`, its bridge in `shell/src/ui/plugins/`, and tests. [Slider.tsx](file:shell/src/ui/lib/Slider.tsx) is the bare track; the contract's `ui-slider` and `ui-range-slider` are drawn by [SliderFields.tsx](file:shell/src/ui/lib/SliderFields.tsx) and bridged in [RemoteForms.tsx](file:shell/src/ui/plugins/RemoteForms.tsx).
- **The library** is [index.ts](file:shell/src/ui/lib/index.ts): controls, navigation, overlays, layout and text, data display, charts, git views, splitting, `FileDialog` / `PathField` (strings in [fileStrings.ts](file:shell/src/ui/lib/fileStrings.ts)), lists.
- **Lint enforces it:** [eslint.config.js](file:shell/eslint.config.js) errors on a raw `<button>`, `<input>`, `<select>`, `<textarea>` or `<dialog>` in `src/ui/**/*.tsx`. `src/ui/lib/**` is exempt, and so is [Palette.tsx](file:shell/src/ui/keys/Palette.tsx) (list `NOT_MIGRATED`): remove a file from it once migrated.

## Which component for which job

The contract has more than a hundred components; for a plugin tab these are the ones to reach for first. The frame is in [[UI guidelines › Plugin tab anatomy]], the situations in [[UI guidelines › Patterns]].

| Job | Component |
|---|---|
| Title, facts and actions of a page or pane | `ui-page-header` with `ui-page-meta` and `ui-page-toolbar` |
| Pages of one subject | `ui-tabs` (`ui-tab`) |
| How the same content is shown | `ui-segmented` |
| List and detail side by side | `ui-splitter` |
| Selectable rows, a hierarchy, records in columns | `ui-list` (or `ui-item-list`), `ui-tree`, `ui-table` |
| Facts, a number, a state | `ui-kv`, `ui-stat`, `ui-status`, `ui-badge` |
| Loading, empty | `ui-empty` (with `ui-spinner` for loading); `compact: true` inside a card, a panel or a pane with other content |
| A notice about the subject | `ui-callout` |
| A form, a short one in a dialog | `ui-form-dialog` with `ui-text-field`, `ui-select`, `ui-switch` and the typed fields |
| A deletion or other act that cannot be undone | `ui-confirm` with `tone: danger` |
| Read-only content or a three-way choice in a dialog | `ui-dialog` |
| Long output, code, a diff | `ui-log`, `ui-code-block`, `ui-diff` |
| Content wider than the room (a mockup at its own width) | `ui-scroll` with `contentWidth` |

- **`ui-scroll`:** `contentWidth` (px, at most 4000, `MAX_SCROLL_CONTENT_WIDTH` in [display.ts](file:packages/plugin/src/display.ts)) lays the content out at least that wide; the box scrolls sideways, never widens what holds it, and is as tall as its content, so the page scrolls up and down. In a tab's page, a box taller than the room left is cut to that room (its panel keeps at least 17rem, the page scrolling below that) and scrolls both ways, so its sideways bar stays in view (`WIDE_PAGE` in [viewLook.ts](file:shell/src/ui/plugins/viewLook.ts)); a live mockup is one. In a page that fills, a `ui-scroll` inside a `ui-disclosure` is capped at 12rem and a Markdown document above that fold keeps 8rem (`FOLD` in [viewLook.ts](file:shell/src/ui/plugins/viewLook.ts)).
- **`ui-tabs`:** with `addLabel` (the button's name) and a listener for `add`, a "+" button, not a tab, stands at the strip's end on every look, always in view, beside the picker once `collapse` has folded the strip. A strip wider than its room scrolls sideways (a vertical wheel too), its cut edges faded ([Tabs.tsx](file:shell/src/ui/lib/Tabs.tsx), [stripScroll.ts](file:shell/src/ui/lib/stripScroll.ts)). When the strip's own width changes (its layout settling, a narrower pane, a "+" come or gone), the current tab is brought back clear of the fade, unless the person scrolled it out of view ([stripKeep.ts](file:shell/src/ui/lib/stripKeep.ts)).
- **`ui-checkbox`:** `done` strikes the label through in the muted text colour (a done todo), still readable.
- **`ui-text-field`:** `autoFocus` focuses the field, its text selected, when it is inserted, when it is set `true` again on a field already drawn (set it `false`, then `true`), or each time the `ui-dialog` it is in opens. Outside a dialog the field takes the focus only when the focus is already in the view or on nothing, within about a second of the person's key or click in the view, or within about a second of the person's key that ran one of the plugin's commands, for its views in a tab or a pane, unless the person moved to a text field since ([focusGate.ts](file:shell/src/ui/lib/focusGate.ts)).
- **`ui-icon-button`:** `autoFocus` focuses it when inserted, under `ui-text-field`'s rule: a pencil put back when an editor closes keeps the focus in the view.
- **`ui-diff`** ([diff.ts](file:packages/plugin/src/diff.ts)): `wrap` (default `true`) wraps long lines in both layouts, the two sides of `split` staying level; `false` scrolls each side sideways. `controls` (default `true`) draws the sides' labels or legend and the bar "Change 2 of 3"; `false` hides both, for a view that draws them itself from the event `current { index, count }` (`index` from 0, -1 on none yet, sent whatever `controls` is) and the commands `next-hunk` and `previous-hunk`; F7 and Shift+F7 still move. With `controls: false` those commands never move the focus, so the view's single-key commands keep working. `fill` (default `false`, a bordered box 70 % of the window high) takes the height its parent gives it, with no border; the parent must be a column of bounded height.
- **`ui-markdown` with `wikiLinks`:** an HTML `<a href="file:…">` (any plugin's scheme) is a link chip, as `[words](file:…)` is, counted in the same allowance; a `file://` address is never one ([markdownHtml.ts](file:shell/src/state/markdownHtml.ts)).
- **`ui-page-header`:** `wandSlot` draws the wand of the nearest enclosing `menu` place at the end of its title row, after the actions, where it stays when the header folds ([pageHeader.ts](file:packages/plugin/src/pageHeader.ts)). `lead: "tabs"` (default `"title"`) makes the toolbar's `ui-tabs` the header: one 48 px row that never folds, the tabs from its start edge, the current one underlined in the accent, the strip's "+" after them, then `meta`, the actions and the wand at the row's end. The title, icon and badge are not drawn; the title stays a visually hidden heading that names the header. When narrow, the meta gives way first, then the tabs scroll under a fade while the "+", the actions and the ⋯ stay; below 24 rem an action shows its icon alone, keeping its accessible name. Give such a strip no `collapse` and each action in the bar an `icon` ([PageHeader.tsx](file:shell/src/ui/lib/nav/PageHeader.tsx), [MetaRoom.tsx](file:shell/src/ui/lib/nav/MetaRoom.tsx), [pageHeaderLook.ts](file:shell/src/ui/lib/nav/pageHeaderLook.ts)).
- **`ui-code-block`:** its language and copy button sit beside the code, at the top of the end edge, never over a line ([Copy.tsx](file:shell/src/ui/lib/copy/Copy.tsx)).

## SelectList (shell-only)

[SelectList.tsx](file:shell/src/ui/lib/SelectList.tsx) is not in the contract; plugins use `ui-list` or `ui-item-list` (which the shell draws with it). It lists rows the caller draws, flat or grouped, and is not virtual (`VirtualList` is the long list's).

- Click selects; Ctrl/Cmd+click toggles; Shift+click ranges; ↑ ↓ Home End Page Up/Down move focus; Space toggles; Ctrl/Cmd+A selects all; Escape clears.
- `onActivate` (Enter, double-click) and `onMenu` (right-click, Menu key, Shift+F10) are apart from selection.
- `activateOn` is `"double-click"` (the default) or `"click"`, for a navigation list ([[UI guidelines › Patterns#Lists]]): with `"click"` a plain click selects and activates, a Ctrl/Cmd or Shift click only selects, and a double-click activates once. The conversation list uses `"click"`.
- `treegrid` (off by default) draws the list as a `treegrid` instead of a `listbox`, for rows that hold controls of their own: axe refuses a control inside an `option`. Each row is a `row` with one `gridcell`, each group a `rowgroup` under a header row; the caller gives each row's `level` and `expanded`. Keys, selection and looks stay the same. The conversation list uses it.
- Optional and off by default: sorting (`sortOptions`), pages (`pageSize`), and moving rows (`onReorder`; the caller applies the move, `applyMove` computes it).
- Used by the dock's conversation list, All tabs ([AllTabs.tsx](file:shell/src/ui/frame/AllTabs.tsx)) and `ui-item-list`.

## Drag to reorder

One pointer-driven behaviour in [rowDrag.ts](file:shell/src/ui/lib/rowDrag.ts) (with [dragGhost.ts](file:shell/src/ui/lib/dragGhost.ts)): a floating copy follows the pointer, a line marks the drop, Escape cancels, a press moving a few pixels stays a click, and the list scrolls at its edge. It uses pointer events, not native HTML drag and drop, because the desktop app's webview takes native drags. Keyboard: Alt+↑/↓ in a list, Ctrl+Shift+←/→ in `Tabs`. Used by `SelectList`, the workspace's tabs, in the rail and the compact top bar's strip ([tabsModel.ts](file:shell/src/ui/frame/tabsModel.ts)) and [Tabs.tsx](file:shell/src/ui/lib/Tabs.tsx).
