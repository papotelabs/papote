# Files search redesign

Build spec for the Search side of the Files tab (Ctrl ⇧ F, "Search in all files"). Decided on 2026-12-28. Slice 1 is built, checked on screen on 2026-12-29; slices 2 and 3 are not. Mockups: folder `files/search-redo` in the Mockups tab.

## Problem

Checked in `plugins/files/views/searchSide.ts` on 2026-12-26:

- The search runs only on Enter or when a checkbox changes. When the field is cleared, the old count stays ("6,108 matches in 1,040 files" over an empty field) until Enter.
- The controls take three rows: a tall labelled field, a row of two checkboxes, and the count.
- File rows show the whole path, so a long folder hides the file name. Line rows read "line: text", with no highlight of the match.
- There is no clear button, no collapse all, no include or exclude filter, and no designed empty, searching, no-result, error or too-many state. A regex error shows as "Search failed: invalid regex: …" in the count line.

## Who uses it and how

The person looks for text across the workspace, usually from a narrow left side (280 to 380 px), often by keyboard. They type, scan which files match, open one or two, and jump to a line. The same side also shows Find references. Its header and rows stay as they are, and they get the new row look.

## Behaviour (every slice)

- **Search as you type.** A search runs 300 ms after the last key; Enter runs at once. Clearing the field empties the results and the count at once. Escape in the field clears it. Each search drops the answer of an earlier one (the `seq` check already does this).
- **Controls.** The field (hidden label "Search in all files", placeholder the same, `search: true`) sits in one row with three toggles at its end: Aa (Match case), ab (Whole word, slice 3) and .* (Regular expression). Each toggle is a `ui-chip` with `selected`, which sets `aria-pressed`. Its name is the full word, and its tooltip gives the shortcut (Alt C, Alt W, Alt R).
- **Summary row.** The count on the left ("16 matches in 5 files", `role=status`). On the right: Filters (slice 3), Collapse all, and Search again.
- **File rows.** The file name first, then its folder dimmed, then the count badge. The folder shrinks first, cut at its start ("…backend/src/tests"); the name is cut only after that. The tooltip gives the full path.
- **Line rows.** The line number dimmed and right-aligned, the text trimmed, and the match highlighted (slice 2). When the match would fall out of view, the text is cut before it ("…`maximum` of `searchMaxMatches`").
- **Keyboard.** ↑ ↓ move, → ← open and close a file, Enter opens a file or a line. The focused row shows an outline.
- **Nothing hides at 280 px:** the same controls, in the same places.

## States

| State | What shows |
|---|---|
| Before any search | `ui-empty` "Search every file", "Results appear as you type. Excluded, .gitignored and binary files are skipped." Recent searches as chips (this session only, at most 5). |
| Searching | A spinner and "Searching…" in the summary row. The last results stay, dimmed, until the new ones arrive. |
| No result | `ui-empty` "No match for “…”". It names what narrowed the search (filters, Match case) and offers buttons to undo each one ("Search all files", "Turn off Match case"). |
| Invalid regular expression | The field's `error`, tied to the field: "Not a valid regular expression", with the reason, and a "Search as plain text" button. The last good results stay, dimmed. |
| Too many results | A warning `ui-callout`: "Only the first N files are listed; M more files match." (from `moreFiles`), with "Add a filter". When the answer is `partial` (it stopped at its time limit): "The search stopped before the end; narrow it to see every match." |
| Search failed (other) | A danger toast with the reason and Retry; the results' place says "Search results not loaded", with Retry. |

## Slice 1: view only (no backend or shell change)

Files: `plugins/files/views/searchSide.ts`, `searchModel.ts`, `strings.ts`, `plugins/files/shared/types.ts`, and their tests under `plugins/files/test/`.

- Search as you type (300 ms; a timer the tests drive with fake timers), Enter at once, an empty field clears, Escape clears.
- A clear `ui-icon-button` (`x`, "Clear the search") right after the field, since `ui-text-field` has no clear button. The checkboxes become chips (Aa, .*).
- The summary row with Collapse all (a new `closeAll` on `SearchResults`, which `TreeRows.closeAll` already provides) and Search again.
- File rows: `label` is the file name, `detail` the folder. Check how `ui-list-item` draws `detail` in a `ui-tree`, and whether it can cut at its start. If it can't, cutting at the start becomes a small shell change in this slice; say so in the PR.
- The states in the table above. A regex error is today a plain string from the backend, `invalid regex: …` (`search.rs:42`). Slice 1 recognises that prefix, and slice 3 replaces it with a typed answer.
- `SearchRun` gains `partial?: boolean` (the backend already sends it; the view ignores it today).
- Recent searches: view state, cleared when the tab closes.

## Slice 2: match highlight

- **Backend:** each line of `search.file` gains `ranges: [from, to][]`, as UTF-16 columns. `find.rs` already converts byte ranges to UTF-16 (`utf16_columns`). rg already runs with `--json`, whose `submatches` give the ranges; the walk fallback gets them from the same `Regex`. Add the field to `SearchLine` in `shared/types.ts` and check it in `isSearchFile`.
- **Component:** `ui-list-item` gains `marks: [from, to][]` over its `label`, drawn as highlighted spans (a token for the match colour, readable in both themes). Put it in `packages/plugin/src/componentSpecs.ts` and the component types, the shell's list item, and the Mockups `ui` kind if it lists props. The plugin contract changes, so follow its version rules.
- **View:** sends `marks` on line rows, trims leading spaces (shifting the ranges), and cuts the text before the first match when it would fall out of view.

## Slice 3: filters and whole word

- **Backend:** `search.run` and `search.file` accept `include` and `exclude` (lists of globs, read as rg reads `--glob`, with `path_glob_match` in the walk fallback), `wholeWord`, and `skipIgnored` (default true: the `exclude` setting and `.gitignore`). Today only `query`, `regex` and `caseSensitive` are accepted (`plugin_util.rs:78-90`). Answer a regex error as a typed error (for instance `{ error: "regex", message }`) rather than a string. Bound the number and length of globs as the other inputs are.
- **View:** the Whole word chip; the Filters chip, `selected` while open and showing how many filters are set while closed; and a panel under the summary row with "Files to include", "Files to exclude" (comma-separated globs), "Skip excluded and .gitignored files" (its detail lists the setting's globs) and "Clear filters". The filters search as they change, like the query. Escape in a filter field closes the panel and keeps the filters.

## Mockups

### Results

```mockup-html
<!doctype html>
<html><head>
<meta name="mockup-size" content="360x620">
<style>
*{box-sizing:border-box}
body{margin:0;background:#1e1f22;color:#d8dade;font:13px/1.35 "Segoe UI",system-ui,sans-serif}
.pane{width:360px;min-height:620px;background:#1e1f22;border-right:1px solid #33353a}
.tabs{display:flex;gap:2px;padding:0 8px;border-bottom:1px solid #33353a}
.tab{padding:7px 10px;color:#9ba0a8}
.tab.cur{color:#e6e7ea;box-shadow:inset 0 -2px 0 #5b8def}
.top{padding:8px 8px 4px;display:flex;flex-direction:column;gap:4px}
.row{display:flex;align-items:center;gap:2px}
.q{flex:1;min-width:0;display:flex;align-items:center;height:28px;background:#2b2d31;border:1px solid #5b8def;border-radius:6px;padding:0 2px 0 8px;margin-right:4px}
.q .ico{color:#8b8f98;margin-right:6px}
.q input{flex:1;min-width:0;background:none;border:0;color:#e6e7ea;font:inherit;outline:none}
.tg{height:24px;min-width:26px;padding:0 4px;border-radius:5px;border:1px solid transparent;color:#9ba0a8;font:12px/22px Consolas,monospace;text-align:center}
.tg.on{background:#2f4a7a;border-color:#5b8def;color:#e6ecff}
.clr{width:22px;height:22px;border-radius:4px;color:#8b8f98;text-align:center;line-height:22px;font-size:12px}
.bar{display:flex;align-items:center;justify-content:space-between;height:24px}
.sum{color:#8b8f98;font-size:12px}
.acts{display:flex;gap:2px}
.ib{width:24px;height:22px;border-radius:4px;color:#9ba0a8;display:flex;align-items:center;justify-content:center;font-size:13px}
.list{font-size:12.5px}
.f{display:flex;align-items:center;height:24px;padding:0 8px 0 6px;gap:5px}
.f .chev{width:12px;color:#8b8f98;font-size:10px}
.f .fi{color:#8fb3ff;font-size:11px;width:16px;text-align:center}
.f .name{color:#e6e7ea;white-space:nowrap}
.f .dir{color:#7d828b;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;direction:rtl;text-align:left;flex:1;min-width:0;font-size:12px}
.f .n{background:#34373d;color:#c6c9cf;border-radius:9px;padding:0 6px;font-size:11px;line-height:16px}
.l{display:flex;height:22px;align-items:center;padding:0 8px 0 23px;gap:8px;white-space:nowrap}
.l .ln{color:#6f747c;width:26px;text-align:right;font:11.5px Consolas,monospace;flex:none}
.l .tx{overflow:hidden;text-overflow:ellipsis;font:12px Consolas,monospace;color:#b9bcc2}
mark{background:rgba(234,179,8,.28);color:#fff3c4;outline:1px solid rgba(234,179,8,.55);border-radius:2px;padding:0 1px}
.more{padding:0 8px 0 57px;height:22px;display:flex;align-items:center;color:#7d828b;font-size:12px}
.sel{background:#2a3550;outline:1px solid #5b8def;outline-offset:-1px}
.note{margin:10px 8px 0;padding:8px;border:1px dashed #44474d;border-radius:6px;color:#8b8f98;font-size:11.5px}
</style></head><body>
<div class="pane">
  <div class="tabs"><div class="tab">▤ Explorer</div><div class="tab cur">⌕ Search</div></div>
  <div class="top">
    <div class="row">
      <div class="q">
        <span class="ico">⌕</span>
        <input value="searchMaxMatches" aria-label="Search in all files" placeholder="Search in all files">
        <span class="clr" title="Clear (Esc)" aria-label="Clear the search">✕</span>
      </div>
      <span class="tg on" title="Match case (Alt C)" aria-pressed="true">Aa</span>
      <span class="tg" title="Whole word (Alt W)" aria-pressed="false"><u>ab</u></span>
      <span class="tg" title="Regular expression (Alt R)" aria-pressed="false">.*</span>
    </div>
    <div class="bar">
      <span class="sum" role="status">16 matches in 5 files</span>
      <span class="acts">
        <span class="ib" title="Files to include and exclude" aria-pressed="false">⧩</span>
        <span class="ib" title="Collapse all">⊟</span>
        <span class="ib" title="Search again">↻</span>
      </span>
    </div>
  </div>
  <div class="list" role="tree" aria-label="Search results">
    <div class="f"><span class="chev">▾</span><span class="fi">rs</span><span class="name">limits.rs</span><span class="dir">plugins/files/backend/src</span><span class="n">12</span></div>
    <div class="l"><span class="ln">23</span><span class="tx">/// `<mark>searchMaxMatches</mark>`: matches returned for one file.</span></div>
    <div class="l"><span class="ln">97</span><span class="tx">/// The manifest's `maximum` of `<mark>searchMaxMatches</mark>`.</span></div>
    <div class="l sel"><span class="ln">136</span><span class="tx">take_count("<mark>searchMaxMatches</mark>", 1, MAX_MATCHES, &amp;mut…</span></div>
    <div class="l"><span class="ln">180</span><span class="tx">("<mark>searchMaxMatches</mark>", before.search_max_matches…</span></div>
    <div class="l"><span class="ln">232</span><span class="tx">assert_eq!(s["<mark>searchMaxMatches</mark>"]["default"], l.s…</span></div>
    <div class="more">7 more matches in this file</div>
    <div class="f"><span class="chev">▾</span><span class="fi">rs</span><span class="name">search_tests.rs</span><span class="dir">plugins/files/backend/src/tests</span><span class="n">1</span></div>
    <div class="l"><span class="ln">207</span><span class="tx">// The default cap is <mark>searchMaxMatches</mark>, 50.</span></div>
    <div class="f"><span class="chev">▸</span><span class="fi">rs</span><span class="name">tools.rs</span><span class="dir">plugins/files/backend/src</span><span class="n">1</span></div>
    <div class="f"><span class="chev">▸</span><span class="fi">{ }</span><span class="name">plugin.json</span><span class="dir">plugins/files</span><span class="n">1</span></div>
    <div class="f"><span class="chev">▸</span><span class="fi">js</span><span class="name">runner-smoke.mjs</span><span class="dir">plugins/files/scripts</span><span class="n">1</span></div>
  </div>
  <div class="note">Design notes · Searches while typing (300 ms after the last key), Enter at once; an empty field clears the results. File name first, folder dimmed and cut at its start so the nearest folders stay (full path in the tooltip). Each toggle is a button with a name, its shortcut in the tooltip and a filled pressed state. ↑↓ move, → ← open and close a file, Enter opens the line.</div>
</div>
</body></html>
```

[1 Results (recommended)](mockup:files/search-redo/1%20Results%20%28recommended%29)

### Filters open

```mockup-ui
{
  "width": 360,
  "root": { "tag": "ui-stack", "props": { "gap": 1 }, "children": [
    { "tag": "ui-tabs", "props": { "label": "Explorer and search" }, "children": [
      { "tag": "ui-tab", "props": { "label": "Explorer", "icon": "folder" } },
      { "tag": "ui-tab", "props": { "label": "Search", "icon": "search", "current": true } }
    ] },
    { "tag": "ui-stack", "props": { "gap": 1, "padInline": 2, "padBlock": 1 }, "children": [
      { "tag": "ui-row", "props": { "gap": 1 }, "children": [
        { "tag": "ui-text-field", "props": { "label": "Search in all files", "labelHidden": true, "search": true, "placeholder": "Search in all files", "value": "searchMaxMatches" } },
        { "tag": "ui-chip", "props": { "label": "Match case", "selected": true, "mono": true, "size": "small" }, "children": ["Aa"] },
        { "tag": "ui-chip", "props": { "label": "Whole word", "mono": true, "size": "small" }, "children": ["ab"] },
        { "tag": "ui-chip", "props": { "label": "Regular expression", "mono": true, "size": "small" }, "children": [".*"] }
      ] },
      { "tag": "ui-row", "props": { "justify": "between" }, "children": [
        { "tag": "ui-text", "props": { "emphasis": "low", "size": "small" }, "children": ["15 matches in 4 files"] },
        { "tag": "ui-row", "props": { "gap": 0 }, "children": [
          { "tag": "ui-chip", "props": { "icon": "filter", "label": "Files to include and exclude", "selected": true, "size": "small" }, "children": ["2"] },
          { "tag": "ui-icon-button", "props": { "icon": "chevrons-down-up", "label": "Collapse all", "size": "small" } },
          { "tag": "ui-icon-button", "props": { "icon": "refresh-cw", "label": "Search again", "size": "small" } }
        ] }
      ] },
      { "tag": "ui-panel", "props": { "label": "Filters" }, "children": [
        { "tag": "ui-stack", "props": { "gap": 2, "pad": 2 }, "children": [
          { "tag": "ui-text-field", "props": { "label": "Files to include", "placeholder": "src/**/*.ts, *.md", "value": "plugins/files/**" } },
          { "tag": "ui-text-field", "props": { "label": "Files to exclude", "placeholder": "**/tests/**", "value": "**/tests/**" } },
          { "tag": "ui-checkbox", "props": { "label": "Skip excluded and .gitignored files", "checked": true, "detail": "From the Files settings: target/, node_modules/, *.lock, .env*, dist/" } },
          { "tag": "ui-row", "props": { "justify": "between" }, "children": [
            { "tag": "ui-text", "props": { "size": "small", "emphasis": "low" }, "children": ["Globs, comma-separated"] },
            { "tag": "ui-button", "props": { "size": "small", "emphasis": "low", "icon": "x" }, "children": ["Clear filters"] }
          ] }
        ] }
      ] }
    ] },
    { "tag": "ui-stack", "props": { "gap": 0, "padInline": 2 }, "children": [
      { "tag": "ui-row", "props": { "justify": "between" }, "children": [
        { "tag": "ui-text", "props": { "size": "small" }, "children": [{ "tag": "ui-text", "props": { "emphasis": "high" }, "children": ["▸ 📄 limits.rs"] }, "   plugins/files/backend/src"] },
        { "tag": "ui-badge", "children": ["12"] }
      ] },
      { "tag": "ui-row", "props": { "justify": "between" }, "children": [
        { "tag": "ui-text", "props": { "size": "small" }, "children": [{ "tag": "ui-text", "props": { "emphasis": "high" }, "children": ["▸ 📄 tools.rs"] }, "   plugins/files/backend/src"] },
        { "tag": "ui-badge", "children": ["1"] }
      ] },
      { "tag": "ui-row", "props": { "justify": "between" }, "children": [
        { "tag": "ui-text", "props": { "size": "small" }, "children": [{ "tag": "ui-text", "props": { "emphasis": "high" }, "children": ["▸ 📄 plugin.json"] }, "   plugins/files"] },
        { "tag": "ui-badge", "children": ["1"] }
      ] },
      { "tag": "ui-row", "props": { "justify": "between" }, "children": [
        { "tag": "ui-text", "props": { "size": "small" }, "children": [{ "tag": "ui-text", "props": { "emphasis": "high" }, "children": ["▸ 📄 runner-smoke.mjs"] }, "   plugins/files/scripts"] },
        { "tag": "ui-badge", "children": ["1"] }
      ] }
    ] },
    { "tag": "ui-text", "props": { "size": "small", "emphasis": "low" }, "children": ["The filter button shows how many filters are set (2) while the panel is closed, so a narrowed search is never mistaken for a full one. The fields search as they change, like the query; Escape in a field closes the panel and keeps the filters."] }
  ] }
}
```

[3 Filters open (recommended)](mockup:files/search-redo/3%20Filters%20open%20%28recommended%29)

### States

The picture is wide: open it from the link under it.

[4 States (recommended)](mockup:files/search-redo/4%20States%20%28recommended%29)

### At 280 px

[5 Results at 280 px (recommended)](mockup:files/search-redo/5%20Results%20at%20280%20px%20%28recommended%29)

## Not chosen

- [2a Results grouped by folder](mockup:files/search-redo/2a%20Results%20grouped%20by%20folder%20%28alternative%29): a folder tree, better when many files sit in a few folders, but it adds rows and indent. It could come later as a List / Tree switch.
- [2b Results with match preview](mockup:files/search-redo/2b%20Results%20with%20match%20preview%20%28alternative%29): one row per match with a code preview, but it needs a side wider than about 560 px.
- Replace: left out. Later, a row under the field.

## Open

- Whether `ui-list-item`'s `detail` can be cut at its start in a `ui-tree`, or needs a shell change (slice 1).
- The highlight colour token and its contrast in the light theme (slice 2).
- Shortcuts Alt C, Alt W, Alt R: check that they don't clash with the editor's find panel or the shell's keys.
