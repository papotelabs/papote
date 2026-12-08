# UI component guidelines

Rules for every component of the SolidJS shell (`shell/src/`) and every plugin view or card. For the agents and people who build them. Five rules (text, slots, width, the component library, styling), the right-click menus, then a checklist to run before a component is reported done. They sit on [[Design principles]] and [[Frontend performance principles]] and do not replace them.

## 1. Text: i18n

**Rule: no user-visible string is written in a component.** Every label, title, placeholder, tooltip, `aria-label`, empty state, error and toast goes through a translation function, by key, with one catalogue per locale.

| Case | Rule |
|---|---|
| Plurals | A key with plural forms, chosen by the i18n layer (`Intl.PluralRules`), never `n === 1 ? "file" : "files"` |
| Interpolation | Named placeholders (`{name}`), never string concatenation: word order differs per language; an element inside a sentence (a link, a command): a `{name}` placeholder in the text, drawn by `RichText` (below) |
| Dates, times, numbers, sizes, durations | `Intl.DateTimeFormat`, `Intl.NumberFormat`, `Intl.RelativeTimeFormat`, in the active locale; never built by hand |
| Sorting, search | `localeCompare` with the locale, or `Intl.Collator` |
| Layout | Survive translations 30–50 % longer, and right-to-left: wrap or ellipsize, no fixed widths on text; **logical CSS properties** (`margin-inline-start`, `padding-inline`, `inset-inline-end`, `inline-size`, `text-align: start`), never `left`/`right`/`margin-left` |
| Icons that show direction | Mirror them in RTL (arrows, chevrons) with `MIRROR_RTL` (`rtl:-scale-x-100`, `shell/src/ui/lib/look.ts`); keep those that are not directional (a clock, a check) |
| Text from data | A name or a message that comes from a plugin, a file or a model is shown as it is; the chrome around it is translated |

```tsx
// Not this
<button>Delete {n} file{n === 1 ? "" : "s"}</button>
<span>{new Date(ts).getDate() + "/" + (new Date(ts).getMonth() + 1)}</span>

// This (t and formatDate are illustrative: the shell has no translation function yet)
<button>{t("files.delete", { count: n })}</button>
<time>{formatDate(ts, { dateStyle: "medium" })}</time>
```
```css
.row-icon { margin-inline-end: var(--space-2); }   /* not margin-right */
```

### How the shell does it
- **The shell has no i18n layer** (no translation function, no locale setting). Its strings are not literals in the components: each area keeps a **per-area catalogue** of English strings in a file of its own, and a component reads it through the area’s short wrapper (`cvt`, `dmt`, `bt`…). The catalogues: `state/*Strings.ts` (the conversation, dock, cards, plugins, workspace, tabs, updates, secrets, prepared conversations…), `ui/settings/` (`generalStrings.ts`, `levelStrings.ts`, `installStrings.ts`, `permissionStrings.ts`, `limitStrings.ts`, `storeStrings.ts`…), `ui/lib/` (`libStrings.ts`, `listStrings.ts`, `fileStrings.ts`, `formStrings.ts`, and one per folder: `data/dataStrings.ts`, `charts/chartStrings.ts`, `diagrams/diagramStrings.ts`, `nav/navStrings.ts`…) and `editor/strings.ts`.
- **`shell/src/state/catalog.ts` is what a catalogue is built on.** `catalogue(table)` gives a catalogue its `t(key, values)`, `count(base, n, values)` (the `<base>.one` or `<base>.other` form) and `around(key, slot, values)` (the text cut around a `{slot}`); under it, `fill(template, values)` fills the named `{placeholders}`, `pluralForm(count)` picks `one` or `other`, and `listText(items)` joins a list ("A, B, and C"). All of them follow **English** rules (`CATALOGUE_LOCALE`), not the system’s, since the text is English: on a French system 0 would otherwise read as singular and 1000 as "1 000" in the middle of a sentence.
- **An element inside a sentence** (a link, a command) is drawn by `RichText` (for now in `ui/settings/WithPart.tsx`; `WithPart` is its one-part form): it cuts the sentence at its `{key}` placeholders first and then fills the other words, so a name that holds `{link}` stays text. A catalogue’s `around` is the older way, for a single slot.
- **Until a layer exists:** write each new string through one wrapper function per component (so the later change is one name), keep the English in one place (a constants object at the top of the module), and do not concatenate.
- **Already logical:** the look tables use `inline-*`, `block-*`, `ps-*`, `border-be` and the like, and `tailwind.css` says to write no `w-*`, `h-*`, `size-*`, `pl-*` or `left-*` (rule 5).
- **`Intl` is used in places, with the default locale:** `localeCompare` and `Intl.Segmenter` in `state/marketplace.ts`; `toLocaleDateString` / `toLocaleTimeString` in `state/format.ts` and `state/activity.ts`. `formatCost` builds `$0.21` by hand with a fixed `$`; `settingsForm.ts` has an English sentence and a fixed `"en-US"` number format.
- **The locale reaches views:** `init` carries `locale` ([[Remote rendering]]). `RemoteView.tsx` sets it from `navigator.language` when the view starts; `ViewRuntime` defaults to `"en"`. The shell resends `init` when the browser's language changes (`shell/src/state/locale.ts`, on `languagechange`), and a view hears it with `onEnvironmentChange` ([[Plugin SDK]]).
- **A plugin's strings:** `title` in a manifest is one string. A plugin view translates its own text from the `locale` of `init`, and redraws it when `onEnvironmentChange` reports `"locale"` in `changed`; the SDK offers no translation helper. Text an agent writes is in the person's language through the model, not through catalogues.

## 2. Slots: components that plugins can extend

**Rule: a component that holds a list of actions or content, or a place where a plugin's knowledge would help, offers a slot rather than special-casing a plugin.** The shell's own parts use the same public slots as any plugin.

### When to offer one
- The component shows items another plugin could add to: a menu, a toolbar, a header, a card's footer, a list row (decoration, item menu).
- The component's data could come from several sources (search results, hover text, formatters).
- Do **not** offer a slot for the component's own behaviour, for consent and trust surfaces (questions, confirmations, add-plugin and secret cards, the Needs you badge), or for styling (a view cannot send CSS: [[Remote rendering]]).

### How a slot is named
- **Core slots:** `shell.*` and `conversation.*`: `shell.tab`, `shell.pane`, `shell.status`, `shell.command`, `shell.link`, `shell.widget`, `conversation.card`, `conversation.workingFolder` ([[Plugin manifest]]). `shell.menu` and `shell.viewer` are in the manifest and served (`shell/src/ui/plugins/ShellMenu.tsx`, `ui/plugins/RemoteSlot.tsx`, `plugins/contributions.ts`).
- **A plugin's slot:** declared under `offer` in its manifest, full id `<owner id>.<name>`, for example `files.editor.gutter`. Names are small; each slot is one kind ([[Plugin runtime]]).
- **An item menu** is an owner-named `menu` slot placed by the list's owner (`files.tree-row`) ([[Plugin manifest]]).

### Kind and content
| Choose | When | Context |
|---|---|---|
| `many` | all contributions show, merged (markers, panes, cards, menu entries) | the fields of `context` in `offer`, named and typed |
| `one` | one is active, the person picks; `by` names the field the choice is made per (a formatter per language) | as above, including the `by` field |
| `chain` | each contribution takes the previous output | the owner's `args` |
| `accepts: "view"` | the contributor draws UI, in its own worker | the context goes in `init` |
| `accepts: "data"` | the owner draws, from data the contributor's `handler` returns; the default for lists, hovers, diagnostics: cheaper, one look | `slot.call` `args` ([[Plugin runtime]]) |

- **Context is minimal and stable:** ids and small values (a path, a language, a record id), never whole objects or secrets. A field is part of the contract: adding is safe, renaming is not.
- **A slot never makes the component wait:** the component draws first, contributions arrive and fill in ([[Frontend performance principles]]). A failed view keeps its size and shows "this plugin failed" with **Reload** (`shell/src/ui/plugins/RemoteView.tsx`); it never breaks the owner.

### When no plugin fills it
The component looks complete: **an empty slot draws nothing**: no heading, no empty frame, no "no extensions" text, and the layout does not jump when contributions arrive. A contribution to a slot whose owner is absent or off is inactive without error ([[Plugin manifest]]). The exception is a core slot whose emptiness the person must understand (an empty tab bar), which gets the core's own empty state.

### What the shell serves
- `shell/src/plugins/slots.ts` reads the `workspace/<slug>/plugins` snapshot and lists what plugins lend the core slots: tabs (`pluginTabs`) and status items (`statusItems`); `shell/src/plugins/contributions.ts` adds panes (`tabPanes`, `rightPanes`), menus (`menuBlocks`), viewers (`viewersFor`), commands (`commandList`), search providers (`searchProviders`) and link owners (`linkOwners`). `RemoteView.tsx` draws a view with the context per slot (tab `{ tab }`, card `{ id, kind, data }`, status view `{ id }`).
- **`offer` is read and kept, not served:** a plugin cannot call another plugin and `slot.call` does not exist (`crates/papote-core/src/plugin/manifest.rs`). The handlers of `shell.link` and `conversation.workingFolder` are in [[Core slot handlers]]. `shell.widget` and `conversation.workingFolder` are not served.
- So a component can offer only the slots served (those above, `shell.menu` and `shell.viewer` included). Build the component so a slot is one more child, and say in a comment which slot it will offer.

```json
"offer": {
  "tree-row": { "kind": "menu" },
  "editor.gutter": { "kind": "many", "accepts": "data", "context": { "path": "string" } }
}
```

## 3. Width: responsive by container

**Rule: a component adapts its structure to the width it is given, not to the window's.** A panel docked beside the conversation is narrow in a wide window.

| Use | For |
|---|---|
| **Container queries** (`@container name (width < 30rem)`) | every component, panel and page |
| **Media queries** | only the app shell's top-level layout (header, toolbars, panes, dock), and preferences (`prefers-reduced-motion`, `prefers-color-scheme`) |

- **Size classes** from [[Remote rendering]]: `compact`, `regular`, `wide`. One set of breakpoints, **defined once** in `shell/src/styles/breakpoints.ts`: **compact** under 48rem, **regular** 48rem to under 75rem, **wide** 75rem and up. Class lists use the variants `regular:`, `wide:`, `max-regular:` and `max-wide:` (the window) and their `@` forms (`@max-regular:`, `@wide:`, the nearest container; rule 5); a plain stylesheet writes `bp(regular)` / `bp(wide)` in a query, never a literal; the same numbers give the `size` of a view's `init`. A view gets the class, never pixels, and follows it with `onEnvironmentChange`.
- **Never hide functionality at a small width; move it:** an action that does not fit goes into an overflow menu (**⋯**), a tab into a list, a column into the row's detail. The same actions exist at every width ([[Design principles]]).
- **Prefer fluid units:** `rem`, `%`, `fr`, `minmax()`, `clamp()`, `flex-wrap`, `auto-fit` grids; spacing from `--space-*`; `min-inline-size: 0` on flex children that hold text. A query changes structure (columns to a stack); it does not tune a size.

```css
.files-tree { container: tree / inline-size; }
.files-toolbar { display: flex; flex-wrap: wrap; gap: var(--space-2); }
.files-more { display: none; }
@container tree (width < 30rem) {              /* compact */
  .files-toolbar .secondary { display: none; } /* allowed because the same actions are in .files-more */
  .files-more { display: inline-flex; }
}
```

### How the shell does it
- **Breakpoints are defined once** in `shell/src/styles/breakpoints.ts`. `tailwind.css` writes `bp(regular)` / `bp(wide)` into the theme (`--breakpoint-*` and `--container-*`), and so does `keys.css`; `breakpointsPlugin` in `shell/vite.config.ts` expands them to `rem` before any other CSS step, Tailwind's included (an unknown name fails the build). `sizeClassOf` in the same file gives a view its class. PostCSS custom media is not used: `@custom-media` does not work inside `@container`, and a CSS custom property cannot sit in a query condition either.
- **Containers:** the shell names `page` (`@container/page` in `ui/frame/Layout.tsx`, read by `@max-regular:` in `WorkspaceView.tsx` and `HomePrompt.tsx`), `dock` (`DOCK` in `ui/dock/look.ts`, queried at `@max-[26rem]/dock` and `@max-[28rem]/dock`), `lpane` (`ui/plugins/Panes.tsx`), `choices` (`ui/look.ts`) and the code editor's own (`editor/look.ts`, 26rem). The keys pass's `ks` is in `keys.css`.
- **Breakpoints in use:** the frame's layout answers the window (`max-regular:`, `max-wide:`, `regular:` in `Layout.tsx`, `Topbar.tsx`, `PanelChrome.tsx`, `Toasts.tsx`, `statusLook.ts`); what is inside a page answers its container (`@max-regular:`). Widths that are not size-class breakpoints (26rem and 28rem on the dock, the choices and the editor) are arbitrary container values, `@max-[26rem]/name`. The shell's layout is described in [[App shell and workspace]].
- **Tokens:** `shell/src/styles/base.css` (light palette, `--space-1`…) and `theme.css` (dark palette), mapped to utilities by `tailwind.css` (rule 5). A component takes colours and spacing from them, never literals.
- **`size` in `init`:** a view is told about size, theme and locale by a repeated `init`, not by separate messages: one path in the toolkit for everything the shell tells a view about its surroundings ([[Remote rendering]]). `shell/src/ui/plugins/viewSize.ts` measures the view's container with a `ResizeObserver` and gives `sizeClassOf(width)`; `RemoteView.tsx` passes it, with the theme mode and the locale, to `ViewRuntime.setEnvironment` (`shell/src/plugins/runtime.ts`), which resends `init` when a slot's width crosses a class, the theme or the locale changes, and sends nothing when none of them changed. The toolkit applies it: `onEnvironmentChange` runs, `environment()` answers the new class (`packages/plugin/src/view/view.ts`). The demo's Dice tab switches its Sandbox buttons between a row and a column at `compact`.
- **For plugin authors:** read the class from `init.size` in `onInit`, and follow later changes with `onEnvironmentChange` ([[Plugin SDK]]); never measure the window.
- **A known limit:** a view that changes `ui-row` for `ui-stack` (as the demo's Dice tab does at `compact`) removes and inserts nodes, so a focused button loses focus.

## 4. The shell uses the component library

**Rule: the shell draws its own UI only with the components of `shell/src/ui/lib/`: the same drawing that plugin views get through the contract** (`packages/plugin/src/components.ts`, [[Remote rendering]]). The shell's screens and a plugin's views then look and behave alike (focus, keys, ARIA, tooltips), and a fix to a control reaches both. Before the rule, the shell and the plugin bridge drew the same control twice and the two drifted.

- **A missing component is added to the contract, not drawn by hand.** One entry in `ComponentProps`, `ComponentEvents` and `COMPONENTS` in `components.ts`, its drawing in `shell/src/ui/lib/` and its bridge in `shell/src/ui/plugins/`, and tests (a test holds `COMPONENTS` equal to the prop types). A screen that needs a control the library lacks waits for that, or ships it as a contract component; it does not keep a private `<button>`.
- **The library (`shell/src/ui/lib/index.ts`):** `Button`, `IconButton`, `TextField`, `TextArea`, `Select`, `Checkbox`, `SwitchControl`, `Segmented`, `RadioGroup`, `Listbox`, `SelectList` (shell-only, below), `Chip`, `Rail`, `Splitter` (and `SplitView`), `Dialog`, `Menu`, `Popover`, `Tabs`, `Tooltip`, `Link`, `FileDialog` and `PathField` (the file selector, [[File selector]]), the layout and text pieces (`Stack`, `Row`, `Text`, `Heading`, `Badge`, `Code`, `Divider`, `Spinner`), `Grid` and `GridCell`, `Scroll`, `Table` (`TableRow`, `TableCell`), `Progress`, `Empty` (the brand's `EmptyState` with an icon), `Avatar` (`display.tsx`) and `Panel`, the framed surface of `ui-panel`. `Listbox` takes `detailBelow` (an item's `detail` as a wrapping second line, as the contract's `ui-listbox` draws it); without it, the shell's own pickers keep a short note at the end of the label's line.
- **`SelectList` is shell-only, an explicit exception to the rule above** (`shell/src/ui/lib/SelectList.tsx`, exported from `index.ts`): it is **not** in the plugin contract (`components.ts` has no entry for it). A plugin that needs a list uses `ui-list`, the virtual one, or `ui-item-list`, which the shell draws with `SelectList` ([[Remote rendering]]). `SelectList` lists items whose rows the caller draws (`children`), flat (`items`) or in groups (`groups`, `groupItems`, `groupLabel`); it is not virtual (every row is drawn).
  - **Selection** (logic in `selection.ts`): a plain click selects one row; Ctrl/Cmd+click toggles; Shift+click takes the range from the anchor. ↑ ↓ Home End Page Up/Down move focus, Shift+arrows extend the selection, Space toggles, Ctrl/Cmd+A selects all, Escape clears. `onActivate` (Enter and a plain double-click; any click only selects, in every list: the conversations, All tabs, the Files explorer) and `onMenu` (right-click, Menu key, Shift+F10) are apart from the selection. ARIA: `role="listbox"`, `aria-multiselectable`, one tab stop (roving `tabindex`). The selection is the caller's (`selected` + `onSelectionChange`) or the list's own.
  - **Three optional features, all off by default** (the list then sits in a frame with its controls; `listOrder.ts`, `rowDrag.ts`, `SelectListBar.tsx`):
    - **Sorting**: `sortOptions`, `sort` / `onSortChange`. A group's rows sort within it; a new sort goes back to page 1.
    - **Pages**: `pageSize`, `page` / `onPageChange`. Pages cut the flat order and a group's label repeats on each page it reaches; Page Down on a page's last row turns to the next page (Page Up on the first, back); Ctrl+A and a Shift range select across pages.
    - **Moving rows**: `onReorder(keys, to)` with `ReorderTarget = { group, index, before }`. The list never reorders its own data: the caller applies the move, and `applyMove` (exported) computes it. Drag with a mouse or pen (a finger scrolls; see Drag to reorder) or Alt+↑/↓; a live region announces the move; the whole selection moves when the row is selected. Off while a sort is in force. `reorderAcrossGroups` (off by default) lets rows move into another group.
  - **Used by** the conversation list in the dock (`ui/dock/Dock.tsx`, with sorting and reordering), All tabs (`ui/frame/AllTabs.tsx`, with reordering) and a plugin’s `ui-item-list` through the bridge (`ui/plugins/RemoteData.tsx`, with the sorting and reordering the view asks for).
- **A lint rule enforces it.** `shell/eslint.config.js` sets `no-restricted-syntax` as an error on a raw `<button>`, `<input>`, `<select>`, `<textarea>` or `<dialog>` in `src/ui/**/*.tsx`, with the message to use the library. `src/ui/lib/**` is exempt (it is where they are drawn). The only other exempt file is the `NOT_MIGRATED` list: **`src/ui/keys/Palette.tsx`**, a modal combobox (a field driving a listbox) that the contract has no component for. Remove a file from the list once it is migrated, so the rule then holds it.
- **File and folder picking:** `ui-path-field` and `ui-file-dialog` (`shell/src/ui/lib/{PathField,FileDialog}.tsx`) are a server-side browser shared by the shell and plugins, used by Settings › This workspace › Folder (**Browse…**) and by a plugin's settings page (`"format": "glob"` and `"path"`) ([[File selector]]). Their strings are in `ui/lib/fileStrings.ts`, the catalogue pattern of `editor/strings.ts`.
- **Two contract gaps:** `ui-rail-item` has no `controls` prop (the shell's `Rail` takes `controls`, the id of the pane an item shows, and sets `aria-controls` on a pressed item; it is in `shell/src/ui/lib/Rail.tsx` only). `ui-splitter` keeps `value` in the view's tree only, and `Splitter`/`SplitView` have no persistence: a view that wants it saves the `change` value itself and sets `value` on start.

- **Built 2026-12-05, library controls that the contract now carries:** `TextField` takes `autoFocus` (focus and select on appearing, and on each opening of a `Dialog` it sits in; a plugin view's field passes its view's root as `focusRoot` and goes through the focus rule of [[Remote rendering#Menus, keys and focus]], the shell's own fields do not) and `maxLength`; `Tabs` renames a tab in place (`activate`, `rename`, `renamecancel`, a tab's `editing` and `maxLength`) and a tab with a `menu` has a ⋯ button; `Dialog` wraps a long title instead of widening. Details and keys: [[Remote rendering#Buttons, links, selects, tabs, overlays]]. Not checked: `dir="rtl"`.

### Drag to reorder

One pointer-driven behaviour for every reorderable list and strip, in `shell/src/ui/lib/rowDrag.ts` (with `dragGhost.ts`); the other pages link here instead of repeating it.

- **While dragging:** a floating copy of the item follows the pointer, keeping the offset where it was grabbed; several selected rows show as a stack with a count. The original stays in place, dimmed.
- **Drop mark:** an insertion line in the accent colour at the gap where the items will land: horizontal in lists, vertical in tab strips. No line when the drop would change nothing.
- **Cancel and click:** Escape cancels the drag. A press that travels only a few pixels stays a click (select, activate).
- **Edge scroll:** dragging near the edge of the list scrolls it.
- **Pointer events, not native HTML drag and drop:** the Tauri webview takes native drags for files, so a native drag would not reach the page.
- **Used by:** `SelectList` rows (when `onReorder` is on), the header tabs (`ui/frame/HeaderTabs.tsx`) and `ui/lib/Tabs.tsx`. `ui-grid` in editable mode keeps its own drag ([[Grid widget]]).
- The keyboard moves: Alt+↑/↓ in a list, Alt+Shift+←/→ on a header tab.

## 5. Styling: Tailwind CSS v4

**Rule: the shell is styled with Tailwind utilities, and nothing else.** One way to style, with the tokens and the breakpoints shared by the shell and the plugin views ([[Design principles]]).

- **Tokens stay CSS variables.** `base.css` (light) and `theme.css` (dark) own them. `@theme inline reference` in `shell/src/styles/tailwind.css` maps them to utilities (`--color-surface: var(--surface)`, `--spacing-3: var(--space-3)`, `--text-sm: var(--fs-sm)`): a utility writes `var(--surface)` itself and no variable is redefined, so the light and dark palettes still switch at run time. The spacing scale is the tokens' alone (`gap-3` is `--space-3`); any other length is an arbitrary value (`px-[0.45rem]`).
- **Class lists live in `look.ts` files, one table per design prop, written whole.** A class is never built by concatenation (`` `text-${tone}` ``): Tailwind finds classes by reading the source, so a built name draws nothing. `shell/src/ui/lib/look.ts` has the shared tables: `TONE_TEXT` and `TONE_FILL` (a `Record<Tone, string>`), `GAP` (a `Record<Gap, string>`), and `TOUCH`, `DISABLED`, `FOCUS_INSET`, `PANEL`, `CHOICE*`, the icon strokes. The others: `ui/look.ts`, `ui/frame/statusLook.ts`, `ui/cards/look.ts`, `ui/dock/look.ts`, `ui/settings/look.ts`, `storeLook.ts`, `marketLook.ts`, `ui/plugins/grantLook.ts`, `viewLook.ts` and `editor/look.ts`. A component joins the lists it needs.
- **Breakpoints:** `regular:` and `wide:` (from that width up), `max-regular:` and `max-wide:` (under it) for the window; the `@` forms (`@max-regular:`, `@wide:`) for the nearest container, named with `@container/<name>` and read as `@max-[26rem]/<name>`. The numbers are `BREAKPOINTS` (`shell/src/styles/breakpoints.ts`) through `bp()`; no `min-[…]`, `max-[…]` or `@[…]` width is written in `ui/lib/` (`shell/test/breakpoints.test.ts` holds it).
- **Logical utilities only:** `inline-*`, `block-*`, `min-inline-0`, `ps-*`, `mbs-*`, `inset-bs-*`, `border-be`, never `w-*`, `h-*`, `size-*`, `pl-*`, `left-*` (rule 1, text).
- **Preflight is on**, in its own `preflight` layer under `base`. The layer order (`theme, preflight, base, components, utilities`) is declared in both `base.css` and `tailwind.css`; `base.css`'s `@layer base` gives back what Preflight takes (bold headings, the link colour, the focus ring), and a utility wins over it.
- **All of `src/` is scanned** (`source("..")` in `tailwind.css`), so a class in any `.ts` or `.tsx` is found. A word that is not a class is excluded with `@source not inline(…)`.
- **`boot.css` stays plain CSS:** the boot screen paints before the bundle loads ([[Boot screen]]).
- **Plain CSS kept:** `keys.css` and `keys-kept.css` (unlayered, so they win over a utility) and the `bp()` Vite plugin serve the keyboard shortcuts and the Ctrl K palette (`ui/keys/*`). Do not add to them or use their helpers (`.row`, `.stack`, `.notice`, `.panel`…) elsewhere.
- **For plugins nothing changes:** a view sends design props, never CSS or a class; Tailwind is the shell's own ([[Remote rendering]]).
- **A test gap:** `breakpoints.test.ts` checks that `tailwind.css` writes `bp(regular)` and `bp(wide)`, not the numbers they expand to.

## 6. Right-click menus

**Rule: the WebView's own context menu never shows; every surface that has something to offer declares a menu of the shell's** (`shell/src/ui/lib/contextMenuListener.ts`, `contextMenu.ts`, `ContextMenuHost`). A person right-clicking gets the same kind of menu in every part of the app, with the same keys, and never the browser's Reload, Back or Inspect.

### What blocks the native menu

One window-level `contextmenu` listener, started in `main.tsx`, so it works from the boot screen on, before any component exists. It also handles the **Menu key** and **Shift+F10**, which open the menu at the focused element. The capture overlay (key capture in Settings) keeps blocking all menus. **In dev builds only,** Shift+right-click with the mouse still gives the native menu, for devtools' Inspect; a release build has no such exception. The terminal screen is the one place where Shift+right-click opens the shell's menu even in a dev build (`openMenuFor` in `contextMenuListener.ts`; [[Terminal widget#Selection and copy]]).

**Spelling suggestions (desktop app, Windows).** Only the WebView knows a misspelled word's suggestions, so a mouse right-click in a text field, textarea or contenteditable is let through to it once papote-app says its hook is in place (`native_menu_ready`). The app's `ContextMenuRequested` handler (`crates/papote-app/src/native_menu.rs`) hides the WebView2 menu, holds the request with a deferral and sends the spelling items (the menu items named `spellCheck`, and any item whose name contains `dictionary`) as the `native-menu` event. The shell's menu then opens with those items first, followed by a separator and the usual menu. When it closes, `native_menu_pick { id, command }` gives the WebView2 the command chosen, which it runs only when `command` is the id of one of the spelling items offered for that right-click (`allowed_command`); any other id (Paste, Print, Inspect…) is ignored. It runs: it replaces the word or adds it to the dictionary. If no item was chosen, it gets no command. If the event takes over 400 ms, the menu opens without the spelling items. Shell: `shell/src/ui/lib/nativeMenu.ts`, `contextMenuListener.ts`, `ContextMenuHost.tsx`. In a browser and on other platforms nothing is let through.

### Declaring a menu

A component declares its menu on an element with `contextMenu(el, (facts) => entries)` (`shell/src/ui/lib/contextMenu.ts`). The function runs when the menu is about to open, outside any tracking scope (read the current state in it), with the facts of that click, so a menu can depend on what was hit:

| Fact | Meaning |
| --- | --- |
| `target` | The element under the pointer (the focused one for the Menu key) |
| `via` | `"mouse"` or `"key"` |
| `at` | `{ x, y }`, where the menu opens, in window pixels |
| `selection` | The selected text the event is on, or `""` (Copy is added for it already) |

It returns entries:

| Entry | Fields |
| --- | --- |
| Action | `id` (its `data-menu-item`, e.g. `edit.cut`), `label`, `run`; optional `icon` (a Lucide name), `keys` (shown at the row's end, not bound), `detail` (a second, quieter line: why it is disabled), `danger`, `disabled`, `checked` (makes it a check item) |
| Submenu | `id`, `label`, `items` (to any depth); optional `icon`, `disabled` |
| Separator | `"separator"`, a line between groups |

A component that draws its own Menu (a list's `onMenu`, the header tabs and workspace items through `menuTriggers`) calls `preventDefault` on the event, and the shell's listener leaves it alone.

`tidy()` runs on every result: it drops leading, trailing and doubled separators and submenus left empty, so a menu built from conditions never needs to count its own separators.

### Which menu wins

```mermaid
flowchart TD
  A[right-click, Menu key or Shift+F10] --> B[walk from the clicked element outwards]
  B --> C{declared menu returns items?}
  C -- yes --> Z[this menu wins]
  C -- "no (null or [])" --> D{input, textarea or contenteditable?}
  D -- yes --> E[edit menu]
  D -- no --> F{a with href?}
  F -- yes --> G[link menu]
  F -- no --> H[parent element]
  H --> C
  E --> Z
  G --> Z
```

- **The innermost element that returns items wins.** Returning `null` or `[]` passes the click outwards, so a row can decline and let its list or pane head answer.
- **At each element, in this order:** its declared menu, then the edit menu (inputs, textareas, contenteditable), then the link menu (`<a href>`).
- **A widget that owns its text fields' menu** sets `data-menu-owns-fields` on its host: a text field inside it gets no edit menu, so the walk goes on to the host's declared menu. The terminal needs it for xterm's helper textarea, which the walk met before the terminal host. **Built 2026-12-05** (`shell/src/ui/lib/menuResolve.ts`; [[Terminal widget#Selection and copy]]).
- **Selected text outside an editable field:** **Copy** goes first (and **Select all** inside an element marked `data-select-scope`, such as a Markdown article), then a separator, then the menu found above, if any. It is left out when the pointer is not on the selection, in a field or editable region (the field's own selection), or under an element marked `data-no-selection-copy` (the secret card's value).
- **One menu at a time** (`ContextMenuHost`, id `context-menu`; its items carry `data-menu-item`). Opening one closes the other.

### Prepared-conversation items
A menu whose place has prepared presets ([[Prepared conversations]]) shows them as a block with the wand icon (`wand`, the two-tone wand, `shell/src/ui/lib/wandIcon.tsx`), under a separator, after the other items of the plugin's block; the person's own are in a block headed **Papote**, last; ids are `prepared.<plugin>.<entry id>`. A preset whose facts are missing is `disabled` with a `detail` saying what it needs ("needs lines"). The same presets are offered by a wand button the shell draws beside a surface's `⋯` button (on a list row only on hover or focus, out of the Tab order, since the row's Menu key offers the same presets); its accessible name is **Start a prepared conversation**, and its list ends with **Configure…**. Header tabs and `ui-tabs` tabs have no wand: their right-click menus carry the presets. Labels, like every text, go through i18n.

### The default menus

- **Edit menu:** Undo, Redo | Cut, Copy, Paste | Select all. An item that does not apply is greyed, not hidden: read-only field, no selection, empty field. **Password fields never allow Cut or Copy.** There is no "Paste as plain text": every paste is plain text already. The code editor and the diff get the same menu, run through CodeMirror's own history. Each item shows its shortcut (`Ctrl Z`, `Ctrl Y`, or `⌘⇧Z` on a Mac for Redo).
- **Link menu:** **Open link** (a click on the link) and **Copy link**, for an `<a>` with an `href`. Copy link copies the element's `data-link` (a `file:…` or `[[…]]` link) when it has one, else its `href`; it is greyed when both are empty.
- **A clipboard failure** (permission refused, no clipboard) shows a toast; it does not fail silently.

### Keyboard

Menu key and Shift+F10 open the menu below the focused element. Inside a menu: ↑ ↓ Home End move, Enter or Space picks, Escape closes and focus goes back to where it was. A **submenu** opens on hover (after 180 ms), click, Enter, Space or →; ← or Escape closes it and focus returns to its parent item. A submenu flips to the other side to stay on screen, as the menu itself does.

### What each surface offers

Each surface's menu offers the actions its own buttons already have, plus copy items. The labels are keys of `state/dockMenuStrings.ts` (`dmt`; the state items `state.*`, the shared items `item.*`) and the area's other catalogues, like every text. This is what each surface holds, from the code (`frameMenus.ts`, `settingsMenus.ts`, `fileDialogMenu.ts`, `editorMenus.ts`, `paneMenu.ts`, `dockMenus.ts`, `cardMenus.ts`) (`|` is a separator):

| Surface | Menu |
| --- | --- |
| Conversation row | Open, Open in full view, Move to a workspace…, the state items, Delete… | Copy link, Copy id ([[App shell and workspace]]) |
| Conversation header | Open in full view, Move to a workspace… | the state items | Delete… | Copy link, Copy id (the ⋯ menu's items) |
| Message | Copy text, Copy as Markdown | Copy link to message |
| Command step | Copy command, Copy output (at most 50,000 lines, the first ten pages of the saved output; a toast says when the copy was cut) | Show / Hide output |
| Images | Open | Copy image | Remove (drafts only) |
| Tag | Copy tag (as `#tag`) |
| Agent chip | Copy name |
| Empty conversation list | New conversation |
| Cards, waiting | The actions of the card's own buttons (question: Submit, Dismiss or Undo dismiss per question, in a submenu past three; confirmation: Copy text, then Confirm, Decline…; permission refused: Copy text, then Allow once, Always allow, Keep refused and, except for a file, Never, worded as the card's buttons are). On the confirmation and permission-refused cards Copy text comes first and the answers last, so the Menu key's focused first item and a habitual Enter cannot answer the card (`ConfirmationCard.tsx`, `PermissionRefusedCard.tsx`) | Copy text (first on those two cards) |
| Cards, answered | The same buttons, disabled with the reason | Copy text |
| Secret card | Show or Hide, Copy, through the card's clipboard guard ([[Secrets]]). Its value carries `data-no-selection-copy`, so the selection's own Copy never offers it |
| Unknown card | Copy text, Copy JSON |
| All tabs row | Show or Hide {title} (shown with Space, the key that does it on the row) | Reset order |
| Bell entry | A click on the row opens its conversation and marks it read; a button only for what else it does (a notify's own action, See Activity on a notice with no conversation) | Open conversation, Mark read |
| Bell header | Mark all read |
| Toast | Dismiss | Copy text |
| Activity row | Copy target, Copy reason (a refusal or failure) | Filter ▸ (outcomes | All plugins and each plugin; the chosen ones ticked) |
| Status bar item | Its settings page (the plugin's, the workspace's or the notifications'); a failed plugin: Reload | its settings |
| Right pane bar item | Show or Hide {pane} | Collapse to the bar |
| Pane head | Collapse to the bar (a right pane), Close pane, then the plugin's items |
| Editor | The proposal under the pointer (Accept, Reject; Dismiss when out of date) | the edit items | Find, Replace |
| Diff (resolve mode) | Use a, Use b on the change under the pointer, besides the edit items |
| Provider row (Settings) | Make default (where offered) | Detect again |
| Shortcut row | Change…, Reset (when yours) | Copy command id |
| Setting row | Reset to default (when the file overrides it) | Copy key |
| Secret setting row | Unlock…, or Set… / Replace…, Clear | Copy reference |
| Secrets page, a secret kept | Open {plugin}'s settings | Copy reference |
| Secret store card | Unlock… or Lock now |
| Marketplace card | Open, Open store page | Open settings, Reload | Add to {workspace}… or Remove… | Copy plugin id |
| File dialog: row | Open | Copy path | Show hidden files ✓ |
| File dialog: path field | The edit items | Go to this path | Show hidden files ✓ |
| File dialog: crumb | Open | Copy path | Show hidden files ✓ |
| File dialog: empty space | Copy path (the folder listed) | Show hidden files ✓ |

A plugin's `shell.menu` items reach only the places the plugin contract names (the header tab's title, a pane's head, a view's own `menu` node: [[Plugin manifest]]); the conversation row, message and the other shell menus above take none.

## Checklist: before reporting a component done

**Text**
- [ ] No literal user-visible string (label, title, placeholder, tooltip, `aria-label`, empty state, error).
- [ ] Plurals and values go through the i18n wrapper; no concatenation.
- [ ] Dates, times and numbers use `Intl`; sorting uses the locale.
- [ ] Only logical CSS properties; text wraps or ellipsizes; checked with a long string and with `dir="rtl"`.
- [ ] Directional icons mirror in RTL.

**Slots**
- [ ] Each place a plugin could add content or an action is a slot, or a comment says why not.
- [ ] The slot is named (`shell.*`, `conversation.*` or `<owner>.<name>`), has a kind and a small named context.
- [ ] Empty slot: nothing drawn, no layout jump; slow or failed contribution: the component still works.
- [ ] No consent or trust surface is offered as a slot.

**Library**
- [ ] The shell part draws only `shell/src/ui/lib/` components: no raw `<button>`, `<input>`, `<select>`, `<textarea>` or `<dialog>` (the lint rule passes; the file is not added to `NOT_MIGRATED`).
- [ ] A control the library lacks is added to the contract (`components.ts`: props, events, `COMPONENTS`), its drawing in `shell/src/ui/lib/`, its bridge and tests, not drawn by hand.

**Styling**
- [ ] Tailwind utilities only: no new `.css` rule, no inline `style` for a look.
- [ ] Class lists in a `look.ts`, one table per design prop, every class written whole (no `` `text-${x}` ``).
- [ ] Colours, spacing, radius and type from the theme tokens; logical utilities only (no `w-*`, `h-*`, `pl-*`, `left-*`).
- [ ] Widths by `regular:`, `wide:`, `max-regular:` or the `@` forms, no literal width in `ui/lib/`.

**Width**
- [ ] The component has its own container; no window variant (`max-regular:`) outside the app shell's layout.
- [ ] Looked at in the `compact`, `regular` and `wide` ranges, and as a narrow panel in a wide window.
- [ ] Nothing is hidden at small widths: it moved (overflow menu) and is reachable.
- [ ] Fluid units and `--space-*` tokens; colours from the theme tokens (light and dark).
- [ ] Reduced motion honoured; [[Frontend performance principles]] kept (long lists virtualized or `content-visibility`, no heavy work on the main thread).
