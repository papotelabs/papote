# Data table component

Spec of `ui-data-table`, a new component of the UI library (`shell/src/ui/lib/`) and of the plugin contract (`packages/plugin/src/components.ts`). Design only: nothing is built. It follows [[UI component guidelines]]; the contract rules are in [[Remote rendering]] and the list of what the library has in [[UI lib gaps]].

## Purpose

A plugin or the shell has rows of values (a CSV in the Files tab, a Markdown table in a doc, a sheet of an Excel file, a query result, an array its code built) and wants the person to **look through them** (sort, filter, search, page) and, when the plugin allows it, **fix them in place**. Today each caller would build that over `ui-table`. `ui-data-table` is that work done once.

Who uses it: a plugin author (one tag, a data source and a few events) and the person looking at the table (the same controls everywhere).

## How it relates to `ui-table`

`ui-table` (`Table`, `TableRow`, `TableCell`, `TableLead` in `shell/src/ui/lib/display.tsx`; bridge `RemoteTable.tsx`; look in `displayLook.ts`) stays the **drawing of rows and columns**. `ui-data-table` **composes it and does not copy it**:

| Reused from `ui-table` | Added by `ui-data-table` |
| --- | --- |
| Column headings with `sort`, `onSort`, `aria-sort` | Sort state of several columns, sort and filter menu on each heading |
| Virtual rows for long tables | Row model: parse, typed columns, filter, sort, page, then hand `ui-table` the rows to draw |
| Selectable rows as an ARIA grid, one tab stop, arrow keys | Cell focus inside the grid (← →) and cell editing |
| `hide: regular \| wide` columns by container size class | Column visibility menu; hidden columns shown in a row detail when narrow |
| Sideways scrolling when too wide | Toolbar, filter chips, pagination footer, Save bar |
| Total and group rows, tree rows | Not used in v1 (see Out of scope) |

If `ui-table` lacks a hook the data table needs (cell focus, a header slot for the menu button, a no-wrap option), the hook is added to `Table` and `ui-table`, not worked around. The data table's own look goes in `shell/src/ui/lib/dataTableLook.ts`, class lists written whole.

Controls inside it are all existing library parts: `ui-text-field` (search), `ui-chip` (source, filter chips, page numbers), `ui-select` (page size, enum editors), `ui-segmented` (sort), `ui-checkbox` (value filter, boolean editor, row selection), `ui-button`, `ui-icon-button`, `ui-badge`, `ui-tabs` (sheet picker), `ui-popover` and `ui-menu` (column menu, overflow), `ui-empty`, `ui-progress`, `ui-switch`. Nothing new is invented except the table itself.

## Mockups

All in the folder `ui-lib/data-table`, drawn with the real components.

- Default view: toolbar, typed header, rows, pagination footer. [Default view](mockup:ui-lib/data-table/Default%20view)
- Column menus (number range, distinct values, date range) and the filter chips above the table. [Column menu and filters](mockup:ui-lib/data-table/Column%20menu%20and%20filters)
- Editing: a cell with an error, dirty and deleted markers, a new row, the Save bar. [Edit mode](mockup:ui-lib/data-table/Edit%20mode)
- A container of 360 px, with a row detail and the overflow menu. [Narrow container (360)](mockup:ui-lib/data-table/Narrow%20container%20%28360%29)
- Loading, no match, parse warning, Excel sheet picker, unreadable file, no rows. [Empty, loading and error states](mockup:ui-lib/data-table/Empty%2C%20loading%20and%20error%20states)

The `ui` kind has no popover or menu: the mockups draw a menu as a panel where it would open.

## Data sources and the normalized model

### One model

Whatever the source, the component works on one **normalized model**:

```
Table  = { columns: Column[], rows: Row[], source?: SourceInfo }
Column = { key, label, type, align, width?, editable, sortable, filterable, hidden?, format? }
Row    = { id, cells: Record<key, Value> }   // id: stable for the life of the table, not the index
Value  = string | number | boolean | Date (ISO string on the wire) | null
type   = "text" | "number" | "date" | "boolean" | "enum"
```

`null` is an empty cell, drawn as a quiet "—", sorted last in both directions, matched by the filter "empty". Row ids are stable so that edits, selection and focus survive sorting and filtering.

### Sources

| Source | How it is read |
| --- | --- |
| **Array of objects** (`data`) | Keys of the first 100 rows give the columns, in first-seen order. |
| **Array of arrays + header** (`data`, `header`) | `header` names the columns. Without `header`, columns are "A", "B", "C"… and the first row is data. |
| **CSV / TSV** (`csv`, text or bytes) | Delimiter guessed from the first lines (`,` `;` tab `\|`), overridable with `delimiter`. Quotes follow RFC 4180 (`""` inside quotes, newlines inside quotes). Header detected when the first row is all text and the next rows hold a number, date or boolean in a column where it is not; overridable with `header`. UTF-8 with or without a BOM; UTF-16 by its BOM; else Windows-1252 (the label says which was used; `encoding` overrides). Rows with a different cell count are kept, padded, and reported (see Errors). |
| **Markdown pipe table** (`markdown`) | The first table of the text (`table` selects another). Escaped pipes (`\|`) are kept. The alignment row (`:---`, `:---:`, `---:`) gives each column's `align`; `---:` also hints a number column. Inline Markdown in a cell is shown as text in v1. |
| **Excel `.xlsx`** (`xlsx`, bytes) | One sheet at a time, chosen by a **sheet picker** (tabs under the toolbar; a single sheet shows no picker). The first row is the header (a switch turns it off). Numbers stay numbers, dates (cells with a date format) become dates, formulas show their last computed value, merged cells show their first cell. Old `.xls` is not supported in v1. |

Only one source attribute is set at a time; a second is an error. A plugin that already has rows sends `data`; a plugin that has a file sends the text or bytes, or a path (the shell reads it through the plugin's own file permission, never directly).

### Types and the `columns` override

Types are **inferred** from the first 1,000 non-empty cells of a column: all booleans (`true/false`, `yes/no`, `1/0` only when the column has nothing else) → boolean; all numbers in one locale-neutral form (`1234.5`, `-3`, `1e3`, `12 %`) → number; all ISO dates (`2025-03-12`, `2025-03-12T10:00`) → date; few distinct text values (under 20 and under 5% of the rows) → enum; else text. Ambiguous dates (`03/04/2025`) stay text unless `columns` says otherwise. A plugin overrides with `columns`:

| Field | Meaning |
| --- | --- |
| `key` | The object key, or the header text, or the 0-based index for arrays without a header |
| `label` | Heading text (from data, shown as it is) |
| `type` | One of the five types; skips inference |
| `align` | `start` or `end`; numbers default to `end`, the rest to `start` (from the Markdown alignment row when there is one) |
| `width` | A size class of the column (`narrow`, `normal`, `wide`), never pixels |
| `editable` | Default is the table's `editable`; a column can opt out (an id, a computed total) |
| `sortable`, `filterable` | Default true |
| `format` | `{ kind: "number", decimals, currency?, unit? }`, `{ kind: "date", style }`, `{ kind: "percent" }`: shown through `Intl` in the active locale; the stored value is unchanged |
| `options` | For `enum`: the allowed values, which the editor offers |
| `hide` | `regular` or `wide`: hidden below that container class, as in `ui-table` |

### Where parsing happens, and limits

- **Arrays** need no parsing; the shell receives them in the view tree.
- **CSV, TSV and Markdown** are parsed in the **shell**, in a Web Worker (never on the main thread), so a plugin can pass text without shipping a parser. The text is the plugin's; the shell does not fetch anything.
- **Excel** is parsed in the **shell worker** too, when the dependency question below is settled; otherwise a plugin backend converts to arrays and sends `data`. The sheet picker works the same either way.
- **Limits (v1, to tune):** 100 MB of text or 50 MB of xlsx; 1,000,000 rows and 256 columns in the shell; the contract caps a view tree's `data` at 5,000 rows, past that a plugin uses **remote mode** (below). A table over a limit shows the unreadable-file state with the reason, never a frozen window.
- Parsing is streamed in chunks: the header and the first page draw first, then the row count and the filters fill in (loading state in the last mockup).
- **Open question:** which xlsx reader (a small zip + XML reader of our own for values only, or an npm package such as SheetJS community or `exceljs`). Weigh bundle size, licence, speed on 50 MB, dates and formulas. Not decided.

### Errors and states

Loading (progress, Cancel), no match (the filtered set is empty: **Clear search and filters**), no rows (header only: **Add the first row** when editable), parse warning (ragged rows listed by line, short rows padded, the table still shows; **Show these rows**, **Change delimiter…**), unreadable (password, corrupt, too big: `ui-empty` with the reason, **Try again**, **Copy details**). A plugin failure is the shell's "this plugin failed" with Reload, as for any view.

## Sort, filter, search

- **Header.** Each heading shows its label, a sort arrow when sorted, a ▾ button for the column menu, and a dot when the column has a filter. Clicking the label sorts; Shift+click adds the column to a **multi-sort** (small number beside the arrow, 1, 2…). A third click clears. Keyboard: Enter or Space on a heading sorts, Shift+Enter adds, Alt+↓ opens the menu.
- **Sort order.** Numbers and dates by value; text with `Intl.Collator` in the active locale, numeric-aware; booleans false before true; empty last in both directions. Stable: ties keep the source order.
- **Column menu** (`ui-popover` holding a `ui-segmented` sort and the filter by type, then **Hide column** and **Reset**). Changes apply at once.
  - text: Contains, Equals, Starts with, with a case switch; for an enum or a low-cardinality text column, the checklist of **distinct values** with counts, a search box and Select all;
  - number: Min and Max, include empty;
  - date: From and To, with presets (Last 30 days, This year, Last year);
  - boolean: Yes, No, Empty.
- **Filter chips.** Active filters show as chips above the table (`Country: France, Spain`); a chip opens its column menu, its × removes it; **Clear all** removes them and the search.
- **Combination.** Filters of different columns combine with **AND**; the checklist's values within a column are **OR**. The **global search** (toolbar) is one more AND: a case- and accent-insensitive match on the displayed text of any visible column.
- **Count.** The toolbar shows "137 of 1,284 rows match" while any filter is on. A new filter or sort goes back to page 1; editing never changes the page.

## Pagination

Built in, **client side**. Footer: Rows per page (`ui-select`: 10, 25, 50, 100; default 25, the plugin may set `pageSize`), range text "41–50 of 1,284" (`Intl.NumberFormat`), First, Previous, page chips with ellipses (first, last, current ±1), Next, Last. Page keys: Page Up / Page Down move to the previous / next page when focus is on the first / last row, as `SelectList` does; Ctrl+Home / Ctrl+End jump to the first / last row of the table.

`pagination="none"` shows every row of the filtered set (no footer), and then the **virtual rows** of `ui-table` take over so a long table stays light. With pages, at most `pageSize` rows exist in the DOM, so virtualization is switched on only above 100 rows per page.

### Remote mode

For data the plugin owns (a database, a log, a table over the 5,000-row cap), set `mode="remote"` with `total` and the rows of the current page only. The component draws and **asks**; it does not sort or filter:

- `query` event: `{ page, pageSize, sort: [{ key, dir }], filters: [{ key, op, value }], search }`, sent (debounced 250 ms for typing) on every change. The plugin replies by setting `rows` and `total`.
- While waiting, the table keeps the old rows dimmed with a thin progress bar; a reply that arrives after a newer `query` is ignored (each carries a `seq`).
- Distinct values for the checklist come from the column's `values` prop, or the filter falls back to Contains.
- Editing in remote mode sends the same patches (below); the plugin applies them and replies with fresh rows.

## Editing

**Opt-in and off by default.** `editable` on the tag allows editing; the table is then read-only until the person presses **Edit** in the toolbar (so a stray key never changes data), and **Done editing** leaves it. A column or a row can opt out (`editable: false`, `lock` on a row).

- **Entering.** On a focused cell: Enter or F2 or a double-click starts the editor with the value selected; typing a character starts it with that character. Escape cancels the cell; Enter commits and moves down; Tab / Shift+Tab commit and move across; clicking elsewhere commits.
- **Editors by type.** text: `ui-text-field`; number: text field with numeric parsing in the active locale; date: text field accepting the locale format and ISO, with a date picker when the lib has one (open question); boolean: `ui-checkbox`, toggled by Space with no edit mode; enum: `ui-select` over `options`; the same editor type is used in the new-row form.
- **Validation.** On commit, per type (number parses, date parses, enum is in `options`, `required`, `maxLength`, `min`, `max`, a plugin `pattern`). An invalid cell stays in its editor with the message under it (`aria-invalid`, `aria-describedby`), is outlined in the danger tone, and **blocks Save**. Escape discards the cell edit. The plugin may add its own check: the `validate` event `{ rowId, key, value }` is answered with `setError` (remote validation, 1 s timeout, then accepted and sent to `change` as unchecked).
- **Dirty tracking.** The component keeps the original values and a **patch list**. A row with changes shows a ● in a narrow lead column; a changed cell is tinted; a row marked for deletion shows − and strikethrough; a new row shows a **New** badge. Editing a value back to its original removes the change.
- **Add and delete.** **Add row** inserts an empty row after the focused row (or at the end), focuses its first editable cell, and applies `default` values of the columns. **Delete N rows** (enabled with a selection; Delete key on a focused row) *marks* rows deleted; they go on Save. Deleting asks nothing, since Discard and Undo exist; **Delete rows** on more than 100 rows asks with `ui-confirm`.
- **Undo and redo.** Ctrl Z / Ctrl Y (and the toolbar buttons) over a history of edits, add, delete, paste; depth 200; cleared on Save or Discard. Inside a cell editor, Ctrl Z is the field's own.
- **Paste.** Pasting tab-separated text (from a spreadsheet) fills cells from the focused one, validating each; extra rows are added only after a confirm.
- **Save bar.** While there are changes, a bar sits under the table: a count ("3 edits in 2 rows · 1 row added · 1 row deleted"), the errors, **Discard changes** (asks `ui-confirm` over 10 changes) and **Save** (disabled with the reason while any cell is invalid). Leaving with unsaved changes follows the shell's dirty-tab rule (a dot on the tab).
- **Events** (below). The component **never writes a file**: it reports; the plugin saves. After Save, the plugin sets new `data` (or answers `saved`), the baseline resets and the markers disappear. A failed save keeps every change and shows the error in the bar.

### Round trip to CSV and Markdown

`exportAs` (also the **Export** button: CSV, TSV, Markdown, and Excel when the reader is in) produces text from the **current model**, with the options of the source: the same delimiter, quoting only where needed, line ending kept (CRLF or LF), BOM kept, header row kept; Markdown gets an alignment row from each column's `align` and pads cells to a column width. Dates and numbers are written in their **stored** form (ISO, dot decimals), not the displayed locale form, so a round trip does not drift. Export covers all rows or only the filtered and sorted ones (a choice in the menu, default: what the person sees). Cells that were never edited are written as they were read (a leading zero in `007`, `1.50`), by keeping the source text beside the parsed value.

## Plugin contract

A new entry in `ComponentProps`, `ComponentEvents` and `COMPONENTS`, its drawing in `shell/src/ui/lib/DataTable.tsx`, its bridge in `shell/src/ui/plugins/RemoteDataTable.tsx`, and tests (the existing test holds `COMPONENTS` equal to the prop types). The prop and event names are proposed; they follow how `ui-table` and `ui-combobox` are written.

### Props

| Prop | Type | Meaning |
| --- | --- | --- |
| `label` | string | Accessible name and the title shown in the toolbar (required) |
| `data` | array | Rows as objects or arrays (≤ 5,000 in the tree) |
| `header` | string[] | Column names for arrays of arrays |
| `csv`, `markdown` | string | Text sources |
| `xlsx` | bytes | Excel source (when the reader is in) |
| `delimiter`, `encoding`, `hasHeader` | string, string, boolean | CSV and Excel parsing overrides |
| `sheet` | string | Chosen sheet; the shell sends `sheet` when the person picks another |
| `columns` | Column[] | Overrides, as above (≤ 256) |
| `sort` | `{ key, dir }[]` | Initial sort, and set-back by the view |
| `filters`, `search` | list, string | Initial filters, and set-back |
| `pageSize`, `page`, `pagination` | number, number, `"pages"` \| `"none"` | Default 25; `page` is 1-based |
| `mode` | `"local"` \| `"remote"` | Default local |
| `total` | number | Row count in remote mode |
| `loading`, `error` | boolean, `{ message, detail? }` | Plugin-driven states |
| `editable` | boolean | Default false |
| `selectable` | `"none"` \| `"row"` \| `"multi"` | Default none; `multi` when editable |
| `toolbar` | string[] | Which toolbar items to show: `search`, `columns`, `export`, `count`; default all |
| `density` | `"compact"` \| `"regular"` | Row height |

### Events

| Event | Payload | When |
| --- | --- | --- |
| `query` | `{ seq, page, pageSize, sort, filters, search }` | Remote mode: any change; local mode: sent too when `reportQuery` is set, so a plugin can keep it in its state |
| `sort`, `filter`, `page` | the new state | Local mode, after the change, for plugins that mirror state |
| `select` | `{ keys }` | Selection changed |
| `activate` | `{ key }` | Enter or double-click on a row while not editing |
| `change` | `{ patches: Patch[], valid: boolean }` | Edits changed (debounced 150 ms). `Patch` = `{ op: "set", rowId, key, from, to }` \| `{ op: "add", rowId, index, cells }` \| `{ op: "delete", rowId }` |
| `validate` | `{ rowId, key, value, seq }` | Remote validation request |
| `save` | `{ patches, data }` | Save pressed: the patch list and the full resulting rows (as the source's own shape) |
| `discard` | none | Discard confirmed |
| `parse` | `{ columns, rowCount, warnings }` | A text or Excel source was read, so the plugin knows the inferred types |
| `export` | `{ format, text? }` | The plugin may take over the export (e.g. write a file) |
| `menu` | `{ rowId, key }` | Right-click (see below); the view's own `menu` node is drawn as for other components |

Names stay stable once shipped; adding a field is safe, renaming is not.

### Slots

The toolbar's end and each row's menu are places where a plugin would add actions. Per rule 2 these are served as a `many`, `accepts: "data"` slot named by the plugin that uses the table, not by special-casing. Core slots served today (`shell.menu`) carry the row menu; the toolbar slot waits until a slot for it is served. The code carries a comment naming `shell.menu` and `<owner>.data-table-toolbar`; an empty slot draws nothing.

## Accessibility and keyboard

- **ARIA grid** (`role="grid"`, `aria-rowcount`, `aria-colcount`, `aria-rowindex` when paged or remote, so a screen reader hears "row 41 of 1,284"). Headings are `columnheader` with `aria-sort`. A filtered table has `aria-description` "137 of 1,284 rows".
- **One tab stop** for the grid, the last focused cell; Tab leaves it. In read mode: ← → ↑ ↓ move by cell, Home / End start / end of the row, Ctrl+Home / Ctrl+End first / last cell, Page Up / Down a screenful or a page. Row selection as `ui-table`: Space toggles, Shift+arrows extend, Ctrl+A selects all of the page.
- **Entering edit mode:** Enter, F2, a double-click, or typing; the focus goes to the editor and the grid announces "editing, Revenue, row 42". Escape returns the focus to the cell. A change in the count or a validation error is announced in a polite live region ("1 cell is invalid").
- **Toolbar, menus, footer** are ordinary tab stops after the grid; the column menu is a popover that traps focus and returns it to the heading on close.
- **Colour is never the only sign:** dirty rows have ●, deleted rows − and strikethrough, invalid cells a message, filtered columns a dot.
- Reduced motion honoured (no animated dimming in remote mode).
- Touch targets as `TOUCH` in `look.ts`.

## Text and i18n

Every string is a key of a catalogue `shell/src/ui/lib/dataTableStrings.ts`, read through one wrapper, with plural forms through `count`: `rows.count.one/other` ("1 row", "{n} rows"), `range` ("{from}–{to} of {total}"), `match` ("{n} of {total} rows match"), `page.size`, `page.first/previous/next/last`, `sort.asc/desc/clear`, `filter.contains/equals/starts/range/from/to/yes/no/empty`, `filter.clear.all`, `columns.hide`, `columns.show`, `edit.start/done`, `row.add`, `row.delete.count`, `save`, `discard`, `changes.summary`, `error.number`, `error.date`, `error.required`, `state.loading/empty/nomatch/unreadable`, `warn.ragged`, `sheet.picker`, `export.csv/tsv/markdown/xlsx`, `copy.cell/row`. Interpolation uses named placeholders only. Numbers, dates and the range use `Intl`; sort and search use `Intl.Collator` and `Intl.Segmenter`-free accent folding in the active locale. Data (headings, cell values, sheet names, file names) is shown as it is. Logical CSS only; the sort arrow, chevrons and page buttons use `MIRROR_RTL`; numbers stay left-to-right inside an RTL table and are aligned to the end.

## Responsive behaviour

The component has its own container (`@container/datatable`) and reads the **container's** class, never the window's. Same actions at every width; what does not fit moves ([[UI component guidelines#3. Width: responsive by container]]).

| Container | Toolbar | Table | Footer |
| --- | --- | --- | --- |
| `wide` (75rem and up) | All items inline, filter chips on one row | All columns | Page size, range, full page chips |
| `regular` (48 to 75rem) | Columns and Export collapse to icon buttons | Columns with `hide: wide` move to the row detail | Page chips shortened |
| `compact` (under 48rem, down to about 360 px) | Source chip, search and one ⋯ button (Columns…, Rows per page, Export, Edit); filters in a popover button with a count | Columns shrink to the first (lead) column, the sort column and `hide`-free ones; the rest appear in a **row detail** opened by the ▸ at the row's end (key-value list) | Previous, "1–10 of 137", Next only; page size in ⋯ |

At every class the table scrolls sideways when columns still do not fit, and the heading row stays fixed while the rows scroll. The mockup "Narrow container (360)" shows this class. Edit mode at compact edits inside the row detail, one row at a time, with the same Save bar. Checked at `compact`, `regular`, `wide`, and as a narrow panel in a wide window.

## Right-click menus

Declared with `contextMenu(el, facts)`, per [[UI component guidelines#6. Right-click menus]]. On a cell:

- Copy cell (the displayed text), Copy value (the stored value), Copy row (tab-separated, `Ctrl C` on a selection does the same)
- separator, Sort ascending, Sort descending, Clear sort (by the cell's column)
- Filter by this value, Exclude this value, Clear filters on this column (greyed when none)
- separator, when editable and in edit mode: Edit cell, Paste, Insert row below, Delete row (danger)
- separator, the view's own `menu` items for this row

A heading's right-click opens the column menu. Items that do not apply are greyed, not hidden; each shows its shortcut where it has one; a clipboard failure shows a toast.

## Performance

Rows are not copied into a per-row component tree beyond the visible page; sort and filter work on typed arrays of column values in the worker above 50,000 rows, and results come back as an index array. Search is debounced (150 ms). The row detail, menus and editors mount on demand. A 1,000,000-row CSV opens to its first page in under a second after its first chunk (target, to verify). [[Frontend performance principles]] apply.

## Out of scope for v1

- Cell formulas, computed columns, conditional formatting, charts.
- Row grouping, trees, total rows, pivot (the `ui-table` row kinds are not exposed).
- Column reorder by drag and resizing by drag (the widths are classes); frozen columns.
- Old `.xls`, `.ods`, Excel styles, several sheets shown at once, writing back into the `.xlsx` (Export makes a new file).
- Rich Markdown in cells; images and links in cells beyond plain text (a cell may be a `link` type later).
- Real-time multi-user editing and conflict resolution.
- Saved views (named filters and sorts).

## Open questions

- Which xlsx reader: our own minimal one or an npm library? Size, licence, speed, date and formula handling.
- Is the Edit toggle right (read-only until pressed), or should `editable` start in edit mode? The spec chooses the toggle to protect data.
- Paging by default (25) versus a continuous virtual scroll: when a table has few thousand rows, do people prefer pages? Keep both, but which is the default?
- Does the lib get a **date picker**? The date editor is a text field until it does.
- Locale for number and date parsing in CSV: the file's (invariant, ISO and dot decimals) or the person's? Spec: invariant on read, locale on display and typing; the ambiguity (`1,5` or `03/04/2025`) needs a per-column override and perhaps a prompt.
- Row cap in the view tree (5,000) and the size limits: right numbers?
- Should a table with `editable` and no `save` listener be allowed (edits kept only in the view)? Spec: yes, with Save hidden and a "Discard" only.
- Do filters and sort persist per source (workspace state), so reopening a CSV keeps them? Not in v1 unless the plugin sets them.
- Toolbar slot: the kind and the name once slots other than `shell.*` are served.
