# Mockups

A **mockup** is a proposed screen, kept as one file under `.papote/mockups/` in the workspace folder. Use mockups to show the person a UI before anyone builds it: a new screen, a change to an existing one, alternatives side by side.

## Tools

- `mockups.list`: every mockup's `id` (`folder/Name`), `name`, `dir`, `kind`, `path` and size.
- `mockups.read { id }`: its `source`, `kind`, `path` and `fence` (the fenced-block language that draws it).
- `mockups.write { name, dir?, kind, source, replace? }`: writes one. Refused if a mockup of that name (any kind, any case) is already in that folder, unless `replace: true`. The answer has `notes` on what the picture will leave out: read them. The person sees the picture in the conversation as a card.
- `mockups.show { id }`: shows a mockup's picture to the person in the conversation, unchanged.
- `mockups.move { id, name?, dir? }`: renames or refiles.
- `mockups.delete { id }`: deletes the file. The person confirms it.

A refusal says what to fix; fix it and call again. Names are file names: no `/ \ : * ? " < > |`, not starting with `.` or `~`, at most 100 characters. Folders are `/`-separated (`settings/plugins`).

## Choosing a kind

| Kind | File | Use it for |
|---|---|---|
| `ui` | `.ui.json` | A screen of **Papote** or of a **Papote plugin**: it is made of Papote's own components, so the Mockups tab draws it live with the real ones. |
| `wireframe` | `.salt` | A **quick sketch** of any screen: layout and controls, no styling. |
| `html` | `.html` | Any **other product**, or when the look matters: full HTML and CSS. |

When the person names a kind, use it. Otherwise: Papote or one of its plugins → `ui`; a rough idea or an early stage → `wireframe`; anything else → `html`.

## `ui`: Papote's components as JSON

```json
{
  "width": 960,
  "root": { "tag": "ui-stack", "props": { "gap": 3, "pad": 4 }, "children": [
    { "tag": "ui-heading", "props": { "level": 1 }, "children": ["Sign in"] },
    { "tag": "ui-text-field", "props": { "label": "Email", "placeholder": "you@example.com" } },
    { "tag": "ui-row", "props": { "gap": 2, "justify": "end" }, "children": [
      { "tag": "ui-button", "children": ["Cancel"] },
      { "tag": "ui-button", "props": { "tone": "primary" }, "children": ["Sign in"] }
    ] }
  ] }
}
```

- The top is `{ "width": <pixels, 240 to 2400, default 960>, "root": <node> }`, or a node alone.
- A **node** is a string (text) or `{ "tag", "props", "children" }`. `ui-` may be left out of `tag` (`"stack"`). `children` is a list of nodes.
- Props a component does not list below are dropped. Values are text, numbers and true/false; `options` is a list of `{ "value", "label", "detail"?, "badge"? }` (or of strings); `columns` a list of `{ "label", "align"?: "end" }` (or of strings).
- **Spacing** (`gap`, `pad`, `padInline`, `padBlock`) is a step 0 to 6 (0, 4, 8, 12, 16, 24, 32 px). **Tones**: `neutral`, `primary`, `success`, `warning`, `danger`. **Sizes**: `small`, `large`. **Emphasis**: `low`, `high`. **Align**: `start`, `center`, `end`; **justify**: `start`, `between`, `end`.
- **Icons** are Lucide names (`plus`, `search`, `settings`, `trash-2`, `pencil`, `folder`, `file-text`, `refresh-cw`, `x`, `check`, `chevron-down`…). In the live view they are drawn; in pictures, a few are drawn as symbols and the rest as a small ring.

Components and their props (those marked *leaf* hold no children):

| Tag | Props | Notes |
|---|---|---|
| `ui-stack` | `gap`, `align`, `pad`, `padInline`, `padBlock` | A column. |
| `ui-row` | `gap`, `align`, `justify`, `wrap`, `pad`, `padInline`, `padBlock` | A row; items centred by default. |
| `ui-divider` | | *leaf*; a line. |
| `ui-text` | `tone`, `size`, `emphasis` | A paragraph; children are text or inline nodes. |
| `ui-heading` | `level` (1 to 6), `tone`, `size`, `emphasis` | `level: 1` is a page title. |
| `ui-code` | | Inline code. |
| `ui-badge` | `icon`, `tone` | A small pill. |
| `ui-chip` | `icon`, `tone`, `selected`, `disabled`, `caret`, `size`, `label`, `mono`, `dashed` | A filter or picker pill. |
| `ui-button` | `tone`, `size`, `emphasis`, `icon`, `disabled`, `label` | Children are its text. `emphasis: "low"` for a quiet one. |
| `ui-icon-button` | `icon`, `label`, `tone`, `size`, `disabled` | *leaf*; `label` is its name. |
| `ui-link` | `tone`, `emphasis`, `truncate` | Children are its text. `emphasis: "low"` for a quiet one (muted, underlined on hover); `truncate: true` for one line with an ellipsis. |
| `ui-text-field` | `label`, `labelHidden`, `placeholder`, `value`, `disabled`, `search`, `keyHint` | *leaf*. |
| `ui-text-area` | `label`, `placeholder`, `value`, `disabled`, `rows` | *leaf*. |
| `ui-select` | `label`, `options`, `value`, `placeholder`, `disabled` | *leaf*. |
| `ui-segmented` | `label`, `options`, `value`, `disabled` | *leaf*; a few exclusive choices in a row. |
| `ui-radio-group` | `label`, `options`, `value`, `disabled` | *leaf*. |
| `ui-checkbox` | `label`, `checked`, `indeterminate`, `detail`, `badge`, `disabled`, `done` | *leaf*; `done: true` strikes the label through (a done to-do). |
| `ui-switch` | `label`, `checked`, `disabled` | *leaf*. |
| `ui-tabs` | `label` | Holds only `ui-tab`. |
| `ui-tab` | `label`, `icon`, `current`, `dot`, `lock`, `preview`, `closable` | *leaf*; only in `ui-tabs`. |
| `ui-rail` | `label`, `side`, `orientation` | Holds only `ui-rail-item` and `ui-divider`: a bar of pane buttons. |
| `ui-rail-item` | `label`, `icon`, `pressed`, `detail`, `badge`, `badgeTone` | *leaf*; only in `ui-rail`. |
| `ui-splitter` | `label`, `value` (first share, %), `direction` (`row`, `column`) | Its first two children side by side. |
| `ui-panel` | `label`, `tone`, `missing` | A card. No padding of its own: put a padded `ui-stack` in it. With a `tone`, a notice box. |
| `ui-grid` | `columns` (1 to 12), `gap`, `fold` | Equal columns. |
| `ui-grid-cell` | `column`, `row`, `columns`, `rows` | Only in `ui-grid`: places and spans a cell. |
| `ui-scroll` | `label` | A box that scrolls both ways, at most 24rem tall; in a page that fills its window (one holding a `ui-splitter` or a `ui-markdown`) it takes the room it is given instead. |
| `ui-table` | `label`, `columns` | Holds only `ui-table-row`. |
| `ui-table-row` | | Only in `ui-table`: each child is a cell. |
| `ui-progress` | `label`, `value`, `max`, `tone` | *leaf*; no `value` is an unknown progress. |
| `ui-spinner` | `label` | *leaf*. |
| `ui-empty` | `title`, `text`, `icon` | An empty state; children are its action buttons. |
| `ui-avatar` | `name`, `shape`, `size` | *leaf*; initials on a colour from the name. |
| `ui-markdown` | `text` | *leaf*; a Markdown document. |

Menus, popovers, dialogs, tooltips, editors, logs, lists and other plugins' views are not available: draw what such a thing would show as a `ui-panel` placed where it would open.

A tab's page in Papote is a `ui-stack` with `gap: 3, pad: 3`, its title a `ui-heading` `level: 1` in a `ui-row` with the page's actions at the end (`justify: "between"`). Panes are narrow (`width` about 280). Follow how existing Papote views are built (`plugins/*/views/*.ts`) when the mockup is of Papote.

## `wireframe`: PlantUML Salt

```salt
{
  Sign in
  ==
  Email    | "you@example.com  "
  Password | "****             "
  Role     | ^Editor^
  [X] Remember me
  {+ [Cancel] | [  Sign in  ] }
}
```

- `{ … }` is a group: each line is a row, `|` separates its cells, and the cells line up in columns. `{+ … }` frames a group; `{# … }` frames it with lines between the cells. Groups nest.
- Cells: `[Button]`, `"text field   "` (its width is the spaces), `[X] checked` and `[ ] unchecked`, `(X) chosen` and `( ) radio`, `^Dropdown^`, `.` an empty cell, and any other text as it is. `--`, `..`, `==` or `~~` alone on a line is a separator. A line starting with `'` is a comment.
- Only this subset is drawn: Salt's menu bars, tabs, trees and scroll bars (`{*`, `{/`, `{T`, `{S`) are read as plain groups. Draw a menu bar as a row of text, tabs as a row of `[buttons]`.
- At most 20,000 characters. It is drawn as the Diagrams plugin draws `salt` blocks: Mockups bundles that drawing, so a wireframe shows in a workspace without the Diagrams plugin.

## `html`: a page

- Write a whole page or a fragment; put all CSS in `<style>` elements. Set the size with `<meta name="mockup-size" content="390x844">` (width, and least height) or `content="1280"`; the default is 1024 wide, as tall as the content.
- **Nothing runs and nothing loads**: no script, no linked style sheet or font, no image file, no `url()`. Images, videos, canvases and frames are drawn as boxes of their size, named by their `alt` text: give them a width and a height. Draw icons as inline `<svg>` or characters.
- Media queries are decided for the mockup's width, and `prefers-color-scheme` follows the app's theme. Without your own colours, the page takes the app's font, text and background colours.
- Forms are drawn as they look; they do not respond. Use `value`, `placeholder`, `checked` and `selected` to show their state.

## Showing a mockup elsewhere

- **In your reply or a Wiki page:** a fenced block whose language is the mockup's `fence` (`mockup-ui`, `mockup-wireframe`, `mockup-html`), holding the mockup's text exactly, is drawn as its picture wherever Papote shows Markdown. If the text holds a run of three backticks, open and close the block with four. A copy in a page does not follow later changes to the file: say which mockup it is, and when it changes, update the page.
- **A link:** `[Sign in](mockup:auth/Sign%20in)` opens the mockup in the Mockups tab. Use the `link` that `mockups.read` and `mockups.write` answer as the target, as it is: every character a link cannot hold is already percent-encoded (spaces as `%20`).
- `mockups.write` and `mockups.show` already show the person the picture: do not paste the same mockup into your reply as well.

## Writing good mockups

- Show **real content**: plausible names, numbers and text, not "Lorem ipsum" or "Button".
- Show **one state per mockup**, the one that matters most (filled, not empty), or name the state in the mockup's name (`Sign in (error)`).
- Keep them **small and focused**: one screen or one part of it. Several alternatives are several mockups, in one folder (`Sign in (A)`, `Sign in (B)`).
- After writing, **say in your reply** what the mockup proposes and why, in a few lines, and what is left open.
