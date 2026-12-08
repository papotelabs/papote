# Log widget

**`ui-log` is a rich widget drawn by the app shell: a scrolling, searchable, colour-aware view of lines of text that grow over time. A plugin's view places it and feeds it lines; the lines are never sent twice.** It is for people who work on the shell widget and for authors of plugins that show output. The only plugin that uses it today is the demo plugin's Log tab ([[Plugin SDK]]). The widget family is described in [[Widgets]], the way a view reaches a rich widget in [[Remote rendering]].

The contract is `packages/plugin/src/log.ts`; the view helper is `packages/plugin/src/view/logAppender.ts`; the widget is in `shell/src/log/`; the cap settings card is `shell/src/ui/settings/LogSettings.tsx`.

The widget is **read-only**. It is not a terminal (no stdin, no cursor addressing).

## Where the lines live
```mermaid
flowchart LR
    B["Plugin backend"] -->|"view event (feed), at most 64 KiB"| S["App shell"]
    S -->|"routed straight to the log store"| W["ui-log"]
    V["Plugin's view (worker)"] -->|"command append"| W
    W -->|"events: follow, link, scroll, find"| V
```

The buffer lives in the shell's log store, not in the view. The store is keyed by workspace, plugin and the node's `log` id, so a tab switched away and back finds its lines, scroll place and filter. It is in memory only, and it forgets: the logs (and the feed notices waiting) of a workspace that was deleted, once the workspace list has been read whole, and of a plugin that was uninstalled, unless a node still shows the log; and, past **200 logs** (`LOGS_KEPT`), the empty logs no node shows, longest idle first. A view sends new lines and commands; it never holds or re-sends the log. History of a long run is the plugin backend's business.

## The node
`<ui-log>`, no children. It fills the room its parent gives; only the log scrolls.

| Prop | Type | Meaning |
|---|---|---|
| `log` | string, required | The log's id. Two nodes with one id show one buffer. A node whose `log` changes gets a new widget for the other log, with that log's own find and filter state, not the old one's |
| `label` | string, required | The accessible name |
| `feed` | string | Name of a view event (`plugin.event`) whose `data` goes straight to the widget (see below) |
| `wrap` | bool | Wrap long lines. Default false |
| `timestamps` | `"off"` \| `"time"` \| `"elapsed"` | A column before each line. Default `off` |
| `lineNumbers` | bool | Line number column. Default true |
| `follow` | bool | Stay on the newest line. Default true |
| `ansi` | bool | Read ANSI escapes. Default true; false strips them |
| `detectLevel` | bool | Guess `level` of a line that has none (a leading `ERROR`, `WARN`, `error:`…). Default false |
| `maxLines` | number | Lines held: 100 up to the Settings maximum; a larger value is clamped, not refused. Default: the Settings value |
| `density` | `"compact"` \| `"regular"` | Row height 22 or 28 px. Default `compact` |
| `toolbar` | string[] | Controls drawn: `find`, `filter`, `levels`, `wrap`, `time`, `follow`, `copy`. Default all; `[]` draws none |
| `cwd` | string | Workspace-relative folder that relative paths in lines resolve against |
| `placeholder` | string | Shown while empty |
| `announce` | `"off"` \| `"summary"` | Periodic summaries for screen readers. Default `off` |

A person's change to `follow`, `wrap` or `timestamps` shows at once and is reported by an event; setting the prop again puts it back.

## How lines arrive
A line is `{ text, level?, ts?, stream? }`: `level` is `error`, `warn`, `info`, `debug` or `trace`; `ts` is epoch milliseconds; `stream` is `stdout`, `stderr` or `system` (notes and prompts, drawn muted). Lines are numbered from 1 since the last `clear`.

Two ways in, with the same arguments:

- **`append`**, a view command (`view.command`). Works for any view.
- **`feed`**: a backend's view event named by the node's `feed` prop. The shell hands its `data` (`LogFeedData`: the `append` arguments plus `log`) to the store without the worker, so it skips the worker's limits and keeps filling while the tab is hidden. The route is set when a node naming the feed is first drawn and kept until the page reloads or the plugin is removed from the workspace (removing it drops its routes). A notice for a log no node has opened waits: 32 per log, 16 logs, the oldest log's dropped. A view event is at most 64 KiB.

| Form | Args | Meaning |
|---|---|---|
| Raw chunk | `{ text, stream?, ts?, level? }` | Output as read from a pipe. Split at `\n` and `\r\n`; the last unfinished line stays open per stream and is completed by the next chunk. The chunk shares `ts` and `level` |
| Lines | `{ lines: LogLine[] }` | Lines the view already built |
| Close | `{ close: true, stream? }` | Finishes the open line of a stream, or of every stream. The widget never closes one by a timer |

- One `append` is at most **256 KiB** of JSON text (`LOG_APPEND_MAX_BYTES`). A larger one, or one whose arguments do not read, is refused with an `error` event (`too-large`, `bad-args`) and nothing is added.
- A worker message is capped at 1,000,000 bytes and a busy view is stopped by the watchdog ([[Remote rendering]]). A view must batch: `logAppender(node, { flushMs: 50 })` collects text and sends at most 20 `append`s a second.
- Commands from one view apply in order; one sent before the widget is drawn waits (32 per node).

Other commands (`LOG_COMMANDS`; any other name is `bad-command`):

| Command | Args | Effect |
|---|---|---|
| `clear` | | Empties the buffer, restarts numbering at 1, sends `cleared` |
| `divider` | `{ label, tone? }` | A full-width rule with words, counted as a `system` line. `tone`: `neutral`, `success`, `danger` |
| `reveal` | `{ line, align? }` | Scrolls to a line; stops following unless it is the newest |
| `follow` | `{ on }` | Turns following on or off |
| `find.open` / `find.close` | `{ query?, options? }` | Opens or closes the find bar. `options` takes `caseSensitive` and `wholeWord`; a view's `regexp` is ignored and a query it sends is literal text, even when the person had regular expressions on (`shell/src/log/args.ts` `viewMatchOptionsOf`) |
| `filter.set` | `{ text?, options?, levels? }` | What is given replaces, what is left out stays; `levels: []` shows every level. As for `find.open`, a view's `regexp` is ignored and its `text` is literal |
| `select` | `{ from, to }` | Selects shown lines and reveals `from` |

A view that restarts hears `ready { first, total, held }` and resumes from `total`.

## The cap
- The widget holds at most `maxLines` lines **and** a byte cap; whichever is reached first drops the oldest whole lines. Bytes are counted in UTF-16 code units plus 48 per line.
- A line over **20,000 characters** is cut and ends with a marker saying how many characters were left out.
- A marker row at the top says how many earlier lines were dropped. It is not a line: no number, not copied, not found.
- `dropped { count, first }` tells the view (at most one a second). While the person is scrolled back, the first line on screen stays where it is.
- All logs together are held to 64 MiB (`TOTAL_MAX_BYTES`); past it the longest-idle log is emptied from the top.

The person sets two caps on **Settings › General**: lines per log (default 10,000, range 100 to 100,000) and memory per log (1, 2, 4, 8, 16, 32 or 64 MiB, default 8). They are per computer, kept in the browser's `localStorage` under `papote.logs` (`shell/src/state/logPrefs.ts`) and read live across windows. A view's `maxLines` can only lower the line cap. A change applies at once to held logs. The byte cap has no prop.

## ANSI colours
Escapes are parsed as the text arrives, with state kept between chunks and between lines. Lines are stored raw; parsing happens per drawn row and is cached.

| Sequence | Drawn as |
|---|---|
| SGR `0`, `1`, `2`, `3`, `4`, `7`, `9`, `22`–`29` | Reset, bold, dim, italic, underline, reverse, strike, and their offs |
| SGR `30`–`37`, `90`–`97`, `40`–`47`, `100`–`107` | The sixteen theme tokens `--log-ansi-0` to `--log-ansi-15`, one set per theme |
| SGR `38;5;n`, `38;2;r;g;b` (and `48;…`), also in the colon form (`38:2::r:g:b`, with or without the colour-space slot) | The colour asked, adjusted to a 4.5:1 contrast against the row's ground |
| `\r` not followed by `\n` | Overwrites the line from its start, so a progress bar is one line |
| `ESC [ K`, `ESC [ 2 K` | Erase to the line's end, or the whole line |
| OSC 8 hyperlink | A link under the rules below |
| DCS, SOS, PM and APC strings (`ESC P`, `ESC X`, `ESC ^`, `ESC _`: sixel, kitty graphics, tmux passthrough) | Dropped up to their ST or BEL, as an OSC is |
| Any other CSI or OSC, BEL, other control characters | Dropped, never drawn as debris |

Tab stops are at 8 columns; wide characters take two cells (`Intl.Segmenter`). Colour is never the only carrier of meaning: a `level` adds a hidden text prefix and a gutter icon.

## Following the tail
- Following means being at the newest line. New lines scroll in at most once per frame.
- Scrolling back (wheel, scrollbar, ↑, Page Up, Home, a find jump) turns following off and sends `follow { on: false }`. The view stays put whatever arrives.
- While not following, a **Jump to latest** button shows the count of new lines. It, or End, scrolls to the end and follows again. No smooth scrolling under `prefers-reduced-motion`.
- A filter does not change the following state; new matching lines follow.

## Find and filter
**Find** (Ctrl F in the log, or the toolbar button) moves among matches in the shown lines. It searches the buffer in the shell, with the editor's query code (`editor/find.ts`, over CodeMirror's `SearchQuery`): case, whole word, regular expression, "Invalid regular expression". Counts up to 10,000 matches. Enter and Shift Enter, F3 and Shift F3 step one match each time (F3 in the find field moves one match, not two); Esc closes. A jump turns following off. Matches are marked on the scroll bar. Lines are searched as they arrive.

**Filter** (the toolbar's field and level chips) decides which lines are shown. The text is a case-insensitive substring with the same options as find: while the field holds text, the match case, whole word and regular expression toggles show beside it, and the whole-word toggle keeps only lines where the text stands as a whole word. Only the person's own toolbar turns regular expressions on, for find and for the filter: a view never runs one (it would run on the UI thread, out of the watchdog's reach), so a view's `regexp` is dropped and the text it sets is literal. Level chips (`error`, `warn`, `info`, `debug`, `trace`; a line with no level counts as `info`) show the chosen levels; all five are drawn whenever `levels` is in the toolbar, with counts on Errors and Warnings only. Line numbers stay the lines' own. The filter is applied to held lines and to each new line, with incremental indexes. A filtered row after hidden ones has a dashed edge and a hidden "n lines hidden by the filter" prefix.

## Selection and copy
- Text is real DOM text, so the mouse and keyboard select as in any page. Line numbers and the time column are `user-select: none`.
- A selection spanning rows that scroll out of the DOM pins the rows at its two ends, and `copy` is intercepted: the text is built from the model, so the copy is complete.
- Ctrl A selects every shown line as a state. **Copy** and the context menu copy the selection, or all shown lines when none.
- Copied text has no ANSI escapes and no line numbers, includes the time column when shown, and joins lines with `\n`.
- The right-click menu has Copy, Copy all, Select all, Copy line and, over a link, Open link and Copy link ([[UI component guidelines]]).
- The `selection { from, to, lines }` event carries line numbers, never text; `lines: 0` when none.

## Timestamps and wrapping
- The view or backend supplies `ts`. A line without it has a blank time cell; the widget never invents one. A view that wants arrival time passes `Date.now()`.
- `"time"` draws `HH:mm:ss` in the active locale, with the full date as the cell's `title`. `"elapsed"` draws the time since the first held line (`+1.2 s`). The toolbar's Time control cycles `off`, `time`, `elapsed`.
- `wrap: false`: one row per line; a long line scrolls sideways, number and time columns sticky. `wrap: true`: lines wrap at the widget's width, long tokens break anywhere. Row heights are estimated and corrected by measurement, anchored on the first line on screen.

## Links
The widget never builds HTML from a line. Detection runs only on drawn rows, on lines up to 4,000 characters, at most 20 links per line.

| Kind | Matches | Activation |
|---|---|---|
| URL | `https://…`; `http://` only for `localhost`, `127.0.0.1` and `[::1]`. OSC 8 links follow the same rule | Opened outside Papote by the shell. Other schemes are not links |
| Path | `path`, `path:line`, `path:line:col`, `path(line,col)`, as rustc, Node and Python print them; relative or absolute; a bare file name is a link only with a line number | Sent as a `link` event; the view decides what to open |

For a path, `resolved` is `path` against `cwd` (percent-decoded, no `?query`); it is absent for an absolute path and for one that climbs above the root. In the desktop app, loopback `http:` links are allowed by `crates/papote-app/capabilities/default.json`. The log is one tab stop with a current line (↑ ↓); Enter opens the current line's first link, or a menu when there are several. A drag that selected text never activates a link.

## Very long output
- Rows are virtual: the widget draws the rows on screen plus two screens. With `wrap: false` every row has the same height, so a position is arithmetic.
- Appending costs the chunk's size; the DOM is touched once per animation frame. While scrolled back, the DOM does not change.
- ANSI parsing and link finding are lazy and per drawn row.
- A unit test pushes 200,000 lines in 2 MiB chunks into a 100,000-line buffer in under 2 s.
- A tab switched away removes the node; the store keeps taking lines from `feed`. A view's `append` stops with its worker.
- See [[Frontend performance principles]].

## Accessibility
- The scroller is `role="log"` with `aria-live="off"` and the view's `label`. It is not a live region.
- The widget's own polite region, paced like `announce` (300 characters, one per 500 ms, the latest wins), says the person's own actions: following on or off, "n of m lines" after a filter, find counts, "Copied n lines".
- With `announce: "summary"`, at most one message every 10 s while lines arrive and the log has focus ("128 new lines, 2 errors"). A view announces what matters itself.
- A row with `level` `error` or `warn` has a hidden prefix and a gutter icon. Rows are not focusable.
- Keys: ↑ ↓, Page Up and Down, Home, End (follows), Ctrl F, F3, Esc, Enter on a link, Ctrl A, Ctrl C, then the toolbar in order. Line numbers and the time column are `aria-hidden`.
- Contrast is 4.5:1 for text and the ANSI palette in both themes (`shell/test/logTokens.test.ts`). Motion respects `prefers-reduced-motion`.

## Look
Colours are tokens: `--log-ansi-0` to `--log-ansi-15` and the ground, in `base.css` and `theme.css`, with class lists in `shell/src/log/look.ts`. `level` tones reuse the shell's: `error` bad, `warn` pending, `info` accent, `debug` and `trace` muted, `system` muted italic. The widget is its own container: the toolbar keeps Filter, Find and Follow and moves levels, Time, Wrap and Copy into a **⋯** menu (`More log tools`) when narrow. Toolbar buttons are the library's `IconButton`. See [[UI component guidelines]].

## Events
Sent only for names in the node's events list. None carries line text.

| Event | Payload | When |
|---|---|---|
| `ready` | `{ first, total, held }` | The node is drawn and the store known, also after a view restart |
| `follow` | `{ on }` | Following switched |
| `scroll` | `{ first, last }` | Lines on screen; throttled 100 ms |
| `selection` | `{ from, to, lines }` | Selection changed; throttled 100 ms |
| `link` | `{ kind: "url", href, text, at }` or `{ kind: "path", path, resolved?, line?, col?, text, at }` | A link was activated; URLs are opened by the shell as well |
| `find` | `{ query, options, open, count? }` | Find bar changed; throttled 250 ms |
| `filter` | `{ text, options, levels, shown, held }` | Filter changed |
| `options` | `{ wrap, timestamps, lineNumbers }` | The person toggled one |
| `dropped` | `{ count, first }` | The cap dropped lines; at most one a second |
| `cleared` | `{}` | After `clear` |
| `error` | `{ code, message }` | `too-large`, `bad-args` |

## The demo plugin's Log tab
`plugins/demo/views/log.ts` places one `ui-log` with every toolbar control. It fills it both ways: **Generate** plays a fake build through `logAppender`, and a ticker and a flood send `log.feed` notices from the backend. Its link handling is in `views/logLinks.ts`. See [[Plugin SDK]].
