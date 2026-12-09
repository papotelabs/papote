# Terminal widget

**`ui-terminal` is a rich widget drawn by the app shell on xterm.js: an interactive terminal screen for a session the core owns. A plugin's view places it and names the session; the bytes travel between the core and the shell on the server's WebSocket and never pass through the view.** It is for people who build the shell widget and for authors of plugins that show a terminal. The only plugin that uses it is the [[Terminal plugin]]. The widget family is described in [[Widgets]], the way a view reaches a rich widget in [[Remote rendering]].

**Status, 2026-12-04: the node is built over a fake wire (step 12); the server's whole `pty.*` wire is built (step 9: attach, snapshot, ring replay, `pty.replayed`, flow control; step 10: input, resize, "Hold here"); the widget's real wire reader is built (step 13).** Measurements are partial ([Very long output](#very-long-output)); the two bugs found in them are settled (Ctrl C fixed, the flood speed accepted). The contract is `packages/plugin/src/terminal.ts` and a row in `COMPONENTS`; the widget is in `shell/src/terminal/`; `@xterm/xterm` 6.0.0, `@xterm/addon-webgl` 0.19.0, `@xterm/addon-search` 0.16.0 and `@xterm/addon-unicode11` 0.9.0 are in `shell/package.json`. What is built is under [Built](#built); what is not, in the sections below, is design. A statement about xterm.js that is not marked *verified* has not been checked against the library in this repository.

The log widget ([[Log widget]]) is **read-only** and "not a terminal (no stdin, no cursor addressing)". This is the terminal it points to; they are separate widgets with separate stores. The roadmap's line on "an interactive `ui-terminal` as a separate widget" ([[Roadmap]]) is this page.

When the widget or its tab fails in the person's window but not in an agent's browser (the shell's main frame freezes `Object.prototype`, which a browser run does not), an agent reads the window's console with `papote.window_console`: [[Core tools and cards#`papote.window_console`]].

## Where the bytes live

```mermaid
flowchart LR
    C["Core: papote-terminal<br/>session, VT emulator, byte ring"] -->|"pty.data (base64), ack-paced"| W["ui-terminal<br/>(xterm.js in the shell)"]
    W -->|"pty.input, pty.resize, pty.ack"| C
    V["Plugin's view (worker)"] -->|"props, commands"| W
    W -->|"events: title, bell, link, state…<br/>(never text typed or printed)"| V
    V -->|"plugin.call: create, rename, close"| P["Plugin backend"]
    P -->|"core request terminal.*"| C
```

As the [[Log widget]] keeps its lines in the shell's store, not in the view, the terminal's screen and scrollback live in the shell and the process lives in the core. **The view never sees what is typed or printed**: events carry sizes, titles and states, not text. The widget takes its input from the keyboard, the mouse and the clipboard of the person, and sends it to the core directly. No view command writes to the session, so a view cannot type into a shell (the plugin's backend can, through the core's rules: [[Terminal plugin#The person's control]]).

The widget reaches **only the sessions of the plugin whose view placed it**. The shell names the plugin and the view from where it mounted the node, never from a prop, as `ui-browser` does ([[Browser plugin]]); the core refuses an attach from a view the manifest does not declare, or for a session of another plugin or workspace.

## The node
`<ui-terminal>`, no children. It fills the room its parent gives.

| Prop | Type | Meaning |
|---|---|---|
| `session` | string, required | The session id (`t_7`). An unknown or ended session shows the placeholder or its last screen |
| `label` | string, required | The accessible name |
| `readOnly` | bool | Never sends input; a viewer. Default false |
| `fontSize` | number | 8 to 32. Default: the plugin's setting |
| `fontFamily` | string | Default: the shell's code font stack |
| `cursorStyle` | `"block"` \| `"bar"` \| `"underline"` | Default `block` |
| `cursorBlink` | bool | Default true; off under `prefers-reduced-motion` |
| `scrollback` | number | Lines held: 100 up to **50,000**; a larger value is clamped, not refused. Default 10,000. The core's emulator holds the same number of lines for every running session, about 30 MiB at 10,000 and 280 MiB at 100,000 ([[Terminal plugin#What happens to a session]]), which is why the maximum was lowered from 100,000 on 2026-12-04. `TERMINAL_SCROLLBACK.max` in `packages/plugin/src/terminal.ts` is still 100,000 and must follow |
| `bell` | `"off"` \| `"visual"` \| `"sound"` | Default `visual` |
| `copyOnSelect` | bool | Default false |
| `warnMultilinePaste` | bool | Default true |
| `links` | bool | Detect links. Default true. **Built 2026-12-05** (step 14, part 2) |
| `cwd` | string | Workspace-relative folder that relative paths in output resolve against (the log's rule). The widget learns it from this prop; with none, a path link has no `resolved`. **Built 2026-12-05** (step 14, part 2) |
| `toolbar` | string[] | Controls drawn: `find`, `copy`, `paste`, `clear`, `bottom`. Default `[]`: a terminal has no bar; the right-click menu and keys do the work |
| `placeholder` | string | Shown while there is no session |
| `autoFocus` | bool | Take focus when drawn, only under the focus rule of [[Remote rendering#Menus, keys and focus]] (`focusRoot` in `TerminalWidget.tsx`). Default false |

A person's change to a font size by the zoom keys shows at once and is reported by an event; setting the prop again puts it back (the log's rule).

## Attaching

A node starts a stream once it has a session, a size and a ready socket, as the Browser's reader does; the wire is the `pty.*` family of the core ([[Terminal plugin#Where the PTY lives]]), shaped on `screencast.*`:

| Message | Direction | Payload |
|---|---|---|
| `pty.attach` (request) | shell → core | `{ workspace, plugin, view, session, cols, rows, mode: "hold" \| "view", from? }`; `from` is the last offset the widget parsed. Answer `{ stream, holder, heldElsewhere, seq, state, exitCode?, cols, rows }`: `seq` is where live output continues, `state` is `running` or `ended`. **Built 2026-12-04** (step 9); who may attach is under the table |
| `pty.data` (notification) | core → shell | `{ stream, seq, data, snapshot? }`: bytes, base64, one chunk at most 64 KiB. On output `seq` is the offset of the chunk's first byte in the session's output (a ring replay counts from `from`). A **snapshot chunk** has `snapshot: true` and carries the offset live output continues at, the same on every chunk: it is not output and occupies no offsets |
| `pty.replayed` (notification) | core → shell | `{ stream, seq }`: the start of the stream (snapshot or ring replay) is all sent, and what follows is live from `seq`. The "snapshot complete" signal: the widget routes it to its sink's `replayed()` |
| `pty.ack` (request) | shell → core | `{ stream, seq }`, sent once xterm has **parsed** the bytes up to `seq` (exclusive). An older `seq` changes nothing; one past what was sent counts as what was sent. Answers `{}` |
| `pty.input` (request) | shell → core | `{ stream, data }`: what the person typed or pasted, **base64**, at most **64 KiB** once decoded (`-32602` over it, or when it is not base64). **The holder only**: a viewer's is refused `-32002`. Answers `{}` once the bytes are written to the terminal. It counts as the person typing (`personTyped` of an agent's reads), whatever the share or a take-over. **Built 2026-12-04** (step 10, `crates/papote-server/src/pty_input.rs`) |
| `pty.resize` (request) | shell → core | `{ stream, cols, rows }`: **20 to 400 columns and 5 to 200 rows** (`-32602` outside), the holder only (`-32002` for a viewer). Answers `{}` once the PTY and the emulator have the size; **every stream of the session** then gets it in `pty.state`. **Built** (step 10) |
| `pty.hold` (request) | shell → core | `{ stream }`: **"Hold here"**. This stream takes the hold, whether it attached to hold or to view; the widget that held becomes a viewer. The **stream stays**: no new snapshot is sent, only a `pty.state` with the new holder to every stream of the session. Answers `{}`. **Built** (step 10) |
| `pty.state` (notification) | core → shell | `{ stream, state: "running" \| "ended", exitCode?, holder?, heldElsewhere?, cols?, rows? }`: sent when the program ends; with `holder` and `heldElsewhere` when the holder changes (whether **this** stream holds, and whether **another** does); with `cols` and `rows` when the size changes (a viewer draws at that size). After a stream starts over, one carries every field. **Built** (steps 9 and 10); the widget applies it in `session.ts` (step 13) |
| `pty.detach` (request) | shell → core | `{ stream }`. Gives the stream's seat up. Answers `{}` |
| `pty.detached` (notification) | core → shell | `{ stream }`: the session was **closed** (not only ended) under the stream, or the connection may no longer attach to it (its view closed, its grant revoked). Nothing more comes on it, and an ack or detach of it is `-32001`; the sink's `lost` |

**Who may attach** (`PluginGateway::may_attach_terminal`, `crates/papote-core/src/plugin/gateway_terminal.rs`; `crates/papote-server/src/pty_methods.rs`), checked in this order:
1. The plugin is added to the workspace (else `-32001`, reason `not-added`).
2. The view is one the plugin's manifest declares (else `-32602`, as `plugin.call` answers).
3. The plugin's grant in that workspace holds `permissions.host: ["terminal"]` (else `-32001`).
4. **The connection that asks has a view of that plugin open** (`plugin.viewOpened`, not yet closed) in that workspace (else `-32001`).
5. The session is in **that plugin's registry** of that workspace (else `-32001`). A session of another plugin or workspace is not told apart from one that does not exist.

The view needs no `actsForPerson`, and the grant needs no `terminal.person`: a Dashboard panel the plugin lends is never `actsForPerson`, and the person types through the seat as themselves, not through a `terminal.*` request ([[Terminal plugin#Permissions]]). A **stream** belongs to the connection that attached it: only that connection may ack or detach it (`-32001` for any other), and its streams end when it closes. Each stream holds one seat on the session ([[Terminal plugin#Seats]]); detaching or closing drops it. **A connection holds at most 64 streams** (`MAX_STREAMS_PER_CONNECTION`, counted under the lock of the insert): an attach past it is `-32602`. A stream keeps what it was attached for (workspace, plugin, view): `pty.input`, `pty.resize` and `pty.hold` check again that the connection may still attach to it (the view still open, the grant still held), and `plugin.viewClosed` checks this connection's streams of the plugin. A stream that may no longer attach ends with `pty.detached` and is then not found (`-32001`).

**Who holds when it attaches** (`crates/papote-server/src/pty_methods.rs`, **built 2026-12-04**). `mode: "view"` never holds, even with nobody else there: `pty.hold` takes it. `mode: "hold"` holds when no other seat does. **Change (2026-12-04): an attach with `hold` while another widget holds joins as a viewer, and is not refused with `-32002`.** A reconnecting widget can arrive before the server has seen its old socket close, so it would find its own old seat holding; the answer says `holder: false, heldElsewhere: true`, and the widget offers **Hold here** (`pty.hold`) if it still wants it.

**Order of requests on the connection** (`crates/papote-server/src/stream_lanes.rs`, `connection.rs`, **built 2026-12-04**). The server answers most requests in tasks of their own, in any order; three groups are ordered. `pty.input`, `pty.resize` and `pty.hold` of **one stream** run in its **lane**, one after another in the order sent, so two keystrokes never swap and a resize never overtakes the input before it. The lane is per stream, not per connection: a program that stops reading its input holds back its own stream only. A lane holds at most **64** requests waiting (`MAX_LANE_QUEUED`): past that `pty.input`, `pty.resize` and `pty.hold` are answered `-32003` (busy) at once, never waited for, so the connection's other streams keep going. The widget sends one at a time, so only a client that does not wait for its answers reaches it. `pty.ack` and `pty.detach` are not in a lane, so a write that waits cannot hold back the acks that let output flow. And `pty.attach` runs in the same lane as `plugin.viewOpened` and `plugin.viewClosed`, so a widget may attach as soon as it has sent its view's open: rule 4 above never sees an attach before the open sent first.

**Order on the connection, for one stream:** the attach answer, then the start (snapshot chunks, or the ring's replay from `from`), then `pty.replayed`, then live `pty.data` and `pty.state`; `pty.detached` last, if the session is closed. A stream that **falls behind** (the server's event queue overflows) starts over: a new start and a new `pty.replayed`, then a `pty.state` carrying every field, since events may have been missed. The widget must accept `pty.replayed` more than once.

Transport is base64 in JSON on the one socket, as for `screencast.frame`, where the cost was measured on loopback as nothing worth a second format; binary frames can be added behind a field of `pty.attach` for a remote server (*proposed*). What base64 costs under a flood is in [Very long output](#very-long-output): the reader was 3% busy at 1.6 MB/s, so the limit is not on the shell's side.

- **Snapshot.** `attach` with no `from` first sends the core's **snapshot**: the escape sequences that repaint the screen the core's VT emulator holds, with its history and its alternate-screen state, as `pty.data` chunks marked `snapshot: true` (**built 2026-12-04**), then `pty.replayed`, then continues live from the `seq` the snapshot ends at ([[Terminal plugin#Decisions]], 4). The snapshot **begins with `ESC c`** (built, [[Terminal plugin#Built: the emulator]]), so the widget needs no reset of its own, and the spec asks for none. The widget paints with output held off screen until the snapshot ends (phase `replaying`), so there is no scroll flicker. **The widget cannot tell where the snapshot ends from the bytes**, so the server's wire sends a **"snapshot complete" signal**, `pty.replayed` (**built 2026-12-04**, step 9 of the plugin's [[Terminal plugin#Build order]]); the widget routes it to the sink's `replayed()` in `shell/src/terminal/wire.ts` and goes live only once that and the attach answer are both in. **`writeQueue.ts` does not count snapshot bytes as offsets** (built, step 13): a snapshot chunk's `seq` is where live output continues, so the queue takes `end = max(end, seq)` for a snapshot chunk instead of `seq + length`, or its acks would run ahead of the output. A snapshot cut by a drop is asked again whole (the session keeps no `from` for a start that did not finish). The screen is exact, full-screen programs included: the widget needs no garbage start and no resize nudge, and the old byte-replay case is gone. `attach` with `from` (a reconnect) resumes from the byte ring; a `from` the ring no longer holds gets a snapshot instead.
- **Flow control** (**built 2026-12-04**, `crates/papote-terminal/src/session/flow.rs`). The count is **per seat**: the bytes the session has read since the seat's start, less what the widget acked. Past **1 MiB** un-acked the seat pauses the session's reader, and it lets go once it is back to **256 KiB or less**, or when the seat leaves (a detach, a closed connection), or for good once the session is being closed (`flow.rs`); the reader waits while **any** seat holds it. A snapshot costs no ack: the count starts at the offset the snapshot ends at, and after a ring replay at the offset it began. **Built 2026-12-05:** the seat also counts its **un-acked `pty.data` messages**, so a stalled window cannot fill the connection's 8,192-message outbox before the program is paused: it pauses the reader past **256** messages and resumes at **64** or fewer (and 256 KiB or less). A message counts as acked once an ack reaches its **end** (an ack inside a message does not count it); replay pieces of 64 KiB count as messages, snapshots and `pty.state` do not. The widget needed no change, as it acks once per frame ([[Terminal plugin#Built: sessions]], [[Terminal plugin#Decisions]], 15). Nothing already read is lost (the gate stops the next read, so the emulator, ring and log stay whole). The child then blocks on its own write, as on a real terminal, so a flood (`yes`, a huge `cat`) cannot grow memory in the core or the shell, and Ctrl C, which travels the other way, still arrives. The widget acks from xterm's write callback, not on receipt.
- **Phases:** `attaching`, `replaying`, `live`, `ended`, `detached` (hidden or the socket dropped), `refused`. A dropped socket forgets the stream and attaches again once `hello` succeeds, with `from` the last `seq` parsed, so the screen is not painted twice; a gap beyond the ring gets a snapshot. A refusal shows the core's words and **Try again**. **If xterm.js itself cannot be loaded** (it is loaded the first time a terminal is drawn), the widget shows the note "The terminal could not be loaded" with the reason and **Try again**, which loads it again; it does not say "No terminal session".
- **Hidden.** A node out of sight (`observeShown`, a second) or a hidden document stays attached for 5 s more (`HIDDEN_DETACH_MS`), then detaches and the xterm instance is disposed; on return it attaches and is given a snapshot. **Built** (step 13). Memory then follows what is on screen, not the number of sessions ([[Frontend performance principles]]). Scroll position and selection are not kept.
- **Holder and viewer.** `mode: "hold"` sends input and sets the size; `view` does neither and draws the holder's `cols × rows`, with scroll bars if its box is smaller. The widget shows **Held elsewhere** and **Hold here** on a viewer whose session has a holder (`heldElsewhere` on the attach answer and in `pty.state`); **Hold here** is `pty.hold { stream }`, which takes the hold and keeps the stream, with no new snapshot and no second attach. The viewer bar says (`shell/src/terminal/strings.ts`): **Read only** (a `readOnly` node), **Held elsewhere: another window types here** (another stream holds), **Nobody is typing here** (no one holds), the last two with the **Hold here** button while the stream is live (a `readOnly` node never offers it). A viewer follows the holder's size, with scroll bars when its box is smaller. **Built** (step 13). **Not built: `pty.release`**, a way to give the hold up and stay attached; the Dashboard panel's "Type here" switched off may want it ([[Terminal plugin#Build order]], step 25).

## Size
- The widget measures its box with a `ResizeObserver` (container-based, never the viewport: [[UI component guidelines]]) and fits whole cells: `cols = floor(width / cellWidth)`, `rows = floor(height / cellHeight)`, minimum 20 × 5. The fit is its own code, not an add-on, so a hidden or zero-sized box never produces a size.
- A resize is sent when the size has held still for 50 ms, and only by the holder, as one `pty.resize`. Sizes in the core are the last one received.
- A zoom (Ctrl `+`, Ctrl `-`, Ctrl `0` over the terminal) changes the font size, refits and sends a resize.
- **Widths are Unicode 11.** The widget loads `@xterm/addon-unicode11` and sets `unicode.activeVersion = "11"` (`shell/src/terminal/xtermLoad.ts`, built). The core's emulator measures characters with Unicode 11 tables or later; xterm.js's default, Unicode 6, makes most emoji one cell, and the two would wrap rows at different columns.

## Input

All keys go to the program, with a **short reserved list** the widget keeps:

| Keys | Do |
|---|---|
| Ctrl Shift C, Ctrl Shift V | Copy the selection, paste |
| Ctrl Shift F | Open find (not Ctrl F, which programs use) |
| Ctrl Shift ↑ / ↓ , Shift Page Up / Down, Ctrl Home / End | Scroll the buffer by a line, a page, to the top or bottom |
| Ctrl `+` / `-` / `0` | Zoom |
| F6, Shift F6 | Leave the terminal, so keyboard users are never trapped ([[Browser plugin]] does the same). **Built early, 2026-12-04**, with step 12. Papote's own Ctrl K is **not** reserved: it goes to the program (decided 2026-12-04, [[Terminal plugin#Decisions]], 6) |
| Plain Ctrl C | Always the program's interrupt, never a copy |

- Text input, IME composition (xterm's hidden textarea) and dead keys go through xterm.js's own handling; Alt is sent as Escape-prefix Meta, as shells expect.
- **Mouse reporting** (vim, tmux, htop) is passed to programs that ask for it; holding Shift selects text anyway.
- **Paste** is wrapped in bracketed-paste markers when the program asked for them. Where it did not, a paste containing a newline asks first (`warnMultilinePaste`), showing the first lines; it is cut into 64 KiB pieces; one over 1 MiB is refused with a note. The dialog is drawn in [[mockup:terminal-plugin#paste]]. **Built 2026-12-05** (step 14, part 3, by `shell-engineer`; `shell/src/terminal/clipboard.ts`, `clipboardControl.ts`, `TerminalPasteDialog.tsx`; tests `shell/test/terminalClipboard.test.ts`):
  - Ctrl Shift V is **kept from the program** (`isPasteKey`, not prevented) and the browser's paste event that follows is caught on the widget's box before xterm sees it, so every paste (Ctrl Shift V, Cmd V, the browser's Edit menu) follows the same rules. Plain Ctrl C and Ctrl V go to the program.
  - **Every paste is cleaned the same way** (`pasteText`): CR LF and CR become LF, then every escape sequence, every lone ESC, every control character except tab and newline, DEL and every C1 control (U+009B, a CSI on its own, included) is removed, in one pass that leaves no ESC. Pasted bytes can then never form the bracketed-paste end marker (`ESC [ 2 0 1 ~`), whatever pieces they are made of, and the text a program gets is the text the question showed. Newlines then go out as CR.
  - **The question:** title "Paste N lines?" ("Paste 1 line?" by the locale's plural rules), body "This program did not ask for bracketed paste, so each line may run as a command.", then the first 5 lines of the cleaned text, each cut at 160 characters with an ellipsis, then "and N more" (the lines shown are the lines sent). Buttons Cancel and Paste; nothing is focused on Paste, so Enter does not send it; Escape cancels.
  - **Over 1 MiB** (counted in UTF-8 bytes): nothing is sent; a red line under the screen for 8 seconds reads "Not pasted: the text is over 1 MiB.", the polite region announces it, and the widget emits `error` with code `too-large`.
  - **Seen on screen:** only that Ctrl Shift V is kept from the program. The dialog, the refusal line and a copy were **not** seen: a headless browser makes no real paste event nor a drag selection.
- A **viewer** swallows no keys and shows a note on the first typed key.

## Events
Sent only for names in the node's events list. None carries output or typed text.

| Event | Payload | When |
|---|---|---|
| `ready` | `{ stream, holder, cols, rows, seq }` | Attached, after the replay |
| `state` | `{ phase, message? }` | The phase changed (above) |
| `title` | `{ title }` | The program set a title (OSC 0 or 2), at most 256 characters, control characters dropped, throttled 250 ms. It is untrusted text: a view shows it as text and never as a link |
| `bell` | `{}` | BEL, at most one a second; the widget also flashes |
| `exit` | `{ code }` | The session ended |
| `resize` | `{ cols, rows }` | The holder's size changed |
| `holder` | `{ holding }` | This widget gained or lost the hold |
| `focus` | `{ on }` | The terminal gained or lost focus |
| `link` | `{ kind: "url", href, at }` or `{ kind: "path", path, resolved?, line?, col?, at }` | A link was activated (below); URLs are opened by the shell as well. `at` is the buffer row where the link starts, counted from 1. **Built 2026-12-05** |
| `selection` | `{ chars }` | Selection changed; throttled 100 ms; the count only |
| `find` | `{ query, options, open, count? }` | The find bar changed; throttled 250 ms |
| `options` | `{ fontSize }` | The person zoomed |
| `error` | `{ code, message }` | `bad-args`, `refused`, `too-large` (a paste) |

## Commands
Sent by `view.command`; one sent before the widget is drawn waits (32 per node). Any other name is `bad-command`; every command above runs now (`find.*` since 2026-12-05).

| Command | Args | Effect |
|---|---|---|
| `focus` | | Focuses the terminal, only under the focus rule of [[Remote rendering#Menus, keys and focus]]; otherwise ignored |
| `clear` | | Clears the widget's scrollback and screen. The core's ring and the session are untouched; the program is not told |
| `scroll` | `{ to: "top" \| "bottom" }` | Scrolls the buffer |
| `find.open` / `find.close` / `find.next` / `find.prev` | `{ query?, options? }` | The find bar ([Find](#find)). **Built 2026-12-05.** A `query` that is not a string is `bad-args`. `options` takes `caseSensitive` and `wholeWord`; a view's `regexp` is ignored and its query is literal (`viewMatchOptionsOf` in `shell/src/log/args.ts`, shared with the log). `find.next` and `find.prev` on a closed bar open it with the last query |
| `select.all`, `select.clear` | | Selection |
| `zoom` | `{ delta }` or `{ reset: true }` | Font size |
| `refit` | | Measures the box again (a view that resized a pane by hand) |

**There is deliberately no `paste`, `send`, `write` or `copy` command.** A programmatic write into a shell would let any view type as the person, and a programmatic clipboard write needs a user gesture and the `clipboard.write` host capability ([[Screenshot plugin]]). Programs and agents write through the backend and the core's rules; the person copies with a gesture.

## Find
Ctrl Shift F or `find.open` opens a bar over the screen. It searches the widget's scrollback with xterm.js's search add-on (`@xterm/addon-search` 0.16.0, `shell/src/terminal/findAddon.ts`): case, whole word, regular expression and "Invalid regular expression", the options of the log's find ([[Log widget#Find and filter]]). Only the person turns regular expressions on, in the bar: a view's `regexp` is ignored and a query it sends with `find.open` is literal (`viewMatchOptionsOf`). Enter and Shift Enter step only from the query field (on a button of the bar, Enter presses that button); Esc closes and returns focus to the terminal. Matches are marked on the scroll bar. Find searches what the widget holds, not the core's ring.

**Built 2026-12-05** (step 14, part 1; checked on screen in the harness). The state, the count text, the throttled `find` event and the paced announcements are in `shell/src/terminal/find.ts`; the bar is `TerminalFindBar.tsx` (`role="search"`). **Departures from the design above:**
1. **The count stops at 1,000** ("1,000+ found"), where the log stops at 10,000: the add-on decorates each counted match.
2. **The bar floats over the top right of the screen**, so the program is not resized.
3. **The count is said by the widget's polite region only after the person's own action.** A count that changes with output, and a step sent by a view, are not read out.
4. **No toolbar button**: the widget has no toolbar. Ctrl Shift F (Ctrl or Cmd; `isFindKey` in `input.ts`, plain Ctrl F goes to the program) and `find.open` open it. No F3.
5. **The current match stays selected after the bar closes.**
6. **The dark `--term-find` is `#675636`**, the log's semi-transparent highlight blended onto the dark ground, because the add-on only takes `#RRGGBB` ([Look](#look)).
7. **An invalid regular expression is caught before the add-on sees it** (it would throw).
8. **`find.next` and `find.prev` on a closed bar open it** with the last query.

Two layout faults found on screen are **fixed** (checked on screen 2026-12-05): the find bar is one row, and the overview ruler no longer draws a white line at each terminal's right edge (the token `--term-ruler-border`, [Look](#look)). Tests: `shell/test/terminalFind.test.ts`.

## Selection and copy
- **Copy:** Ctrl Shift C, the right-click menu, or `copyOnSelect`. The text has no ANSI escapes, trailing spaces cut per line, and wrapped lines joined as one (xterm marks a wrapped row). The copy is drawn in [[mockup:terminal-plugin#paste]].
- **Built 2026-12-05** (step 14, part 3; `clipboard.ts`, `clipboardControl.ts`, `input.ts` `isCopyKey`): Ctrl Shift C writes with `navigator.clipboard.writeText` and announces "Copied" ("Could not copy: the clipboard refused it." when it refuses). The text is read **from the buffer**, not from xterm's `getSelection()`, which trims each row before joining wrapped rows and so loses a space at the wrap; lines are joined with `
` on every platform. **Column-selection mode is not handled.** `copyOnSelect` copies when the mouse is released after a selection begun in the terminal; a view's `select.all` is not copied. The browser's own copy event is caught too and gives the same text.
- A selection stays while output arrives, unless the output scrolls it out of the buffer.
- **Right-click menu** ([[UI component guidelines]]): Copy, Paste, Select all, Clear, Find, and over a link Open link and Copy link. Right-click does not paste. With mouse reporting on, Shift right-click opens the menu. Drawn in [[mockup:terminal-plugin#screen-menu]].
- **Built 2026-12-05** (step 14, part 4, which ends step 14; `shell/src/terminal/terminalMenu.ts`, hooks in `TerminalWidget.tsx`, a `hovered` callback on `LinkRoute` in `linkProvider.ts`, `openMenuFor` in `ui/lib/contextMenuListener.ts`, `data-menu-owns-fields` in `ui/lib/menuResolve.ts`, `term.menu.*` in `strings.ts`, the harness's `mouse on|off` in `fakeWire.ts`; tests `shell/test/terminalMenu.test.ts`). It is the shell's own menu, declared on the terminal's host.
  - **Items:** over a link, Open link and Copy link, a separator; then Copy (Ctrl Shift C) and Paste (Ctrl Shift V); a separator; Select all and Find (Ctrl Shift F); a separator; Clear. Elsewhere the same without the first group. A Mac shows ⌘ ⇧. Copy is greyed with no selection; Paste is greyed where a paste cannot reach the program (a viewer, a session not live). Stable `data-menu-item` ids: `term.copy`, `term.paste`, `term.selectAll`, `term.find`, `term.clear`, `term.link.open`, `term.link.copy`.
  - **What the items call:** Copy and Paste are part 3's `clip.copy()` and `clip.pasteFromClipboard()`; Open link follows Ctrl click's rules (`activateLink`); Copy link copies the link as written (the address, or `path:line:col`).
  - **Right-click never pastes.** With mouse reporting on, a plain right-click goes to the program and opens no menu; Shift right-click opens it.
  - **Departures from the design above:** (1) the link items come **first**, not last; (2) the link is the one xterm last hovered, which covers OSC 8 links too; (3) Shift right-click opens the shell's menu even in dev builds, where it used to reach the WebView's own menu (Inspect); (4) the Menu key and Shift F10 open it at the terminal cursor's cell, with no link items.
  - **A bug found on screen, fixed:** the shell's text-field menu (Undo, Redo, Cut…) opened instead of the terminal's on Shift F10 and on a right-click landing on xterm's helper textarea, because the menu resolver met the textarea before the terminal host. A host with `data-menu-owns-fields` now keeps its text fields from getting the field menu ([[UI component guidelines#Which menu wins]]).
  - **Seen on screen** in the widget harness (2026-12-05): right-click on the screen and Shift F10 open the terminal's menu; Copy is greyed with nothing selected; Select all selects; Find from the menu opens the find bar with the focus in its field. **Not seen:** the link items (they need a real mouse hover), a right-click with mouse reporting on, and Paste from the menu (the headless clipboard).

## Links
The widget never builds HTML from output. Detection runs on the rows xterm draws, on lines up to 4,000 characters, at most 20 links a line, with the rules of the log ([[Log widget#Links]]):

| Kind | Matches | Activation |
|---|---|---|
| URL | `https://…`; `http://` only for `localhost`, `127.0.0.1` and `[::1]`; OSC 8 follows the same rule | **Ctrl or Cmd click** opens it outside Papote. A plain click selects, because programs use the mouse. Other schemes are not links |
| Path | `path`, `path:line`, `path:line:col`, `path(line,col)`, relative or absolute | Ctrl or Cmd click sends a `link` event; the view decides what to open (the plugin opens the file in Files). `resolved` is the path against `cwd`, absent for an absolute path or one that climbs above the root |

A hovered link is underlined and its target is the node's tooltip. The links are the shell's own provider, not xterm's web-links add-on, so the two rules cannot disagree.

**Built 2026-12-05** (step 14, part 2; test `shell/test/terminalLinks.test.ts`, 22 tests). `shell/src/terminal/links.ts` reuses the log widget's `detectLinks`, `logUrlOf`, `isAbsolutePath` and `resolveLogPath` from `shell/src/log/links.ts`; it joins a wrapped line before detecting and maps the text back to cells, a wide character taking two. `linkProvider.ts` is the shell's own xterm link provider and the OSC 8 handler, under one rule. A URL opens with the log's `openLogUrl`, and a failed open is said in the polite region. The hooks are in `TerminalWidget.tsx`; `RemoteTerminal.tsx` takes the new props `links` and `cwd`; the texts are in `strings.ts`. **Departures:**
1. **The pointer stays an arrow on a link**, since a plain click selects.
2. **The tooltip is the frame's `title`** and ends "· Ctrl click opens it" (Cmd on a Mac).
3. **A program's OSC 8 link the rule rejects** is still underlined by xterm on hover, but it gets no tooltip and never opens.
4. **Trailing blank padding does not count** toward the 4,000 characters.
5. **`at`** is the buffer row where the link starts, from 1.
6. **A bare file name needs a line number** to be a link.

**Not verified:** link clicks while a program has mouse reporting on. **Not seen on screen:** the browser tools here cannot hover or Ctrl click; the text was seen printing. Hover, tooltip and Ctrl click are **to try with a real mouse**.

## Look
Colours are tokens **only in `base.css`** (`shell/src/styles/base.css`; `theme.css` holds none), with class lists in `shell/src/terminal/look.ts` (built): `--term-bg`, `--term-fg`, `--term-cursor`, `--term-selection`, the sixteen `--term-ansi-0` to `--term-ansi-15`, and, built 2026-12-05, the two find tokens `--term-find` (the other matches) and `--term-find-cur` (the current one), and `--term-ruler-border`, which points to `--log-line` and gives xterm's overview ruler its border (`overviewRulerBorder` in `theme.ts`; it fixed the white line at the terminal's right edge). In `base.css` they point to `--log-hit` and `--log-hit-cur`; the dark theme sets `--term-find: #675636` and `--term-find-cur: #f2c46d` in `theme.css`, since the search add-on only takes `#RRGGBB` and `findColours` in `theme.ts` reads them as such. **Each points to a `--log-*` token** (`--term-bg` to `--log-ground`, `--term-fg` to `--log-text`, `--term-ansi-N` to `--log-ansi-N`, the cursor to `--accent`, the selection to `--accent-line`), so the two widgets share one palette per theme, and a theme that changes the log's palette changes the terminal's ([[Log widget#Look]]). The widget asks xterm for a minimum contrast of 4.5:1 for text (the log's rule), reads the tokens again when the theme switches, and never hard-codes a colour.

**Theme switch (fixed 2026-12-05).** The widget was always one switch behind. The cause: `setThemeChoice` in `shell/src/state/theme.ts` sets the theme signal **before** `<html data-theme>`, and Solid runs effects within the write, so the widget re-read the old palette. `onThemeSwitch` (`shell/src/terminal/theme.ts`, used by `TerminalWidget.tsx`) now waits one microtask before re-reading, and several switches in one task read once. Test: `shell/test/terminalThemeSwitch.test.ts`. Checked on screen 2026-12-05: light to dark to light, in a holder and a viewer. Swapping the order in `state/theme.ts` itself was handed to `shell-engineer` (now `ts-engineer`) on 2026-12-05; the widget's wait stays correct either way. The font is the shell's code font, ligatures off. The selection and the focus ring use the accent. A viewer is drawn with the muted ground and a thin top bar saying so. See [[Design principles]] and [[UI component guidelines]].

**Renderer.** xterm.js's WebGL renderer where the browser gives a context, the DOM renderer where it does not or loses it (built, [Built](#built)); the choice is the widget's, never a prop. The accessibility tree of xterm is off by default because it costs time on every row; the plugin's `screenReader` setting turns it on (*proposed*).

## Very long output
**Measured 2026-12-04**, end to end through the real core and the widget's wire, PowerShell on Windows 11 23H2, driven by a probe plugin with no browser:

| What | Result |
|---|---|
| Echo of a typed key | about 45 ms |
| A flood of 21.2 MB | about 1.6 MB/s, with the wire reader 3% busy: the limit is upstream of the shell |
| The Windows console alone | about **1.9 MB/s** on this machine; Windows Terminal's own host reaches 2.6 MB/s. The inbox `conhost` writes one line at a time: a 20 MB `type` came in 207,000 reads of 96 bytes (conhost 10.0.22621, `crates/papote-terminal/src/session/gather.rs`) |
| Messages for 22 MB, before gathering | 260,000 `pty.data`, a ninth of a flood's time spent on them; output is now gathered into chunks of up to 64 KiB (1 ms burst gap, 4 ms gather: [[Terminal plugin#Built: sessions]]) |
| Reconnect after a dropped socket | live again in about 0.3 s, with no double paint (`from` resume) |

**The ceiling is accepted for now** (decided 2026-12-04, [[Terminal plugin#Decisions]], 14): the 1.6 MB/s the widget saw is close to what the inbox ConPTY gives (1.9 MB/s), so the flood speed is upstream of Papote's own code. Shipping `OpenConsole.exe` and `conpty.dll` beside Papote, which would reach about Windows Terminal's 2.6 MB/s, is set aside.

**Fixed in the last round:** Ctrl C did not interrupt programs, though the `0x03` byte reached the server; the cause was an inherited "ignore Ctrl C" console state, now cleared before each spawn, and on Unix the terminal's signals are reset to their default ([[Terminal plugin#Built: the PTY]]). The echo of a typed key (about 45 ms) was measured before gathering; it has **not** been measured again, and output that is not streaming is handed over at once.

**Not yet measured:** the page's responsiveness during a flood, xterm's memory, the snapshot's paint time, and the 100 MiB target below.

Targets, to be measured and recorded here as the log's 200,000-line test is; they are not claims until then:
- A flood of 100 MiB (`yes | head`) keeps the page responsive, a keystroke is echoed within 100 ms during the flood, and Ctrl C reaches the program within 200 ms, thanks to the ack window.
- Output is written to xterm in batches once per animation frame, never per message. A hidden node writes nothing: it is detached.
- Memory of one widget stays under what 10,000 lines of 120 columns cost in xterm; with the 5 s dispose rule, at most the sessions on screen hold a buffer.
- A snapshot of a full screen with its history is painted in under a second (*unverified*).
- See [[Frontend performance principles]].

## Accessibility
- The node is one focus stop, `role` and name from `label`; xterm's textarea receives the keys. F6 leaves it.
- The widget's polite region says the person's own actions ("Copied", find counts, "Held elsewhere") paced like the log's (300 characters, one per 500 ms). It never reads the program's output unless the plugin's screen-reader switch is on.
- Bells are visual by default; `sound` is opt-in. Motion and the cursor blink respect `prefers-reduced-motion`.
- Contrast 4.5:1 in both themes, tested the way `shell/test/logTokens.test.ts` tests the log's palette.

## What a plugin writes
The Terminal tab's view places one node for the session shown, with the events it needs:
```
<ui-terminal session="t_7" label="Terminal: dev server" events="title exit link state" />
```
(The notation is the one [[Log widget]] uses for `<ui-log>`; the exact way a view writes it is [[Plugin SDK]]'s.) Opening, renaming and closing a session are the plugin backend's calls ([[Terminal plugin#Sessions and tabs]]); the node only draws. A Dashboard panel places the same node with `readOnly: true` until the person asks to type ([[Terminal plugin#The Dashboard panels]]).

## Built
**Built 2026-12-04** (step 12 of [[Terminal plugin#Build order]]): the node, first over a fake wire. **Step 13 built 2026-12-04:** the real wire. `shell/src/terminal/fakeWire.ts` remains a scripted local echo for the harness and the tests, and `unavailableWire` refuses when there is no connection.

**The wire reader** (`shell/src/api/ptyWire.ts`, `shell/src/terminal/serverWire.ts`, `wire.ts`, `writeQueue.ts`, `session.ts`; mounted by `RemoteTerminal.tsx` and `TerminalWidget.tsx`):

- **One router per connection** (`createPtyRouter`) sends every `pty.*` notification to the stream's sink by its `stream` id; `ptyWire.ts` types the methods and notifications from the generated `bindings/Pty*.ts`, and holds the base64 helpers.
- **Data held while an attach is pending.** A stream's `pty.data` can arrive before the attach answer is read; the router keeps it, up to **16 MiB** of base64 text for all such streams, and a stream that floods past that is marked cut, since its notes (`pty.replayed` among them) were dropped and it could never go live. When its attach answer comes, that stream is detached and the attach is made again, up to **2 times**, then refused with the reason "The terminal sent more than could be kept before its attach was answered." (`CUT_RETRIES` in `serverWire.ts`).
- **Input is sent one request at a time, in the order typed, and coalesced.** What is typed while one is in flight goes out next, joined up to 64 KiB. This began as a workaround for the server running each `pty.input` in a task of its own; the server now orders them in the stream's lane ([Attaching](#attaching), "Order of requests"), so the order no longer depends on the widget, and the one-at-a-time sending is kept as it is.
- **Attaches wait for `plugin.viewOpened`.** The gateway refuses an attach from a connection with no open view of the plugin ([Attaching](#attaching), rule 4), so the router waits until the server has answered the view's last `viewOpened` (and a reconnect tells it again before streams attach again). The server also orders `pty.attach` after `plugin.viewOpened` on the connection; the wait stays, since the attach must follow the open's **answer**, not only its send.
- **`from` is everything received.** A resume sends the offset of all bytes the queue has taken in, not only those xterm parsed, so nothing is painted twice. A snapshot cut by a drop is asked again whole.
- **Detach 5 s after the node is hidden**, after the one-second out-of-sight check ([Attaching](#attaching)).
- **Viewer bar and size:** the texts and **Hold here** (`pty.hold`) are in [Attaching](#attaching); a viewer draws the holder's size and gets scroll bars when its box is smaller.

| Part | Where | State |
|---|---|---|
| The contract | `packages/plugin/src/terminal.ts` (props, events, commands, ranges) and the `ui-terminal` row of `COMPONENTS` | built; the `scrollback` range follows the 50,000 maximum once changed |
| The node | `shell/src/terminal/RemoteTerminal.tsx`, `TerminalWidget.tsx` | built |
| One stream | `session.ts` over `wire.ts` (attach, phases, snapshot held off screen, writes once a frame, acks after xterm parsed, input, the holder's resize), testable with no DOM | built, on the fake wire and (step 13) the real one |
| Size | `fit.ts`: whole cells from the box, settled before a resize is sent | built |
| Input | `input.ts`: keys out as bytes, pieces of at most 64 KiB, zoom keys, **F6 and Shift F6 leave the terminal** (built early, from step 15) | built |
| Colours | `theme.ts` reads the `--term-*` tokens of `base.css` ([Look](#look)) again when the theme switches | built |
| Renderer | WebGL, falling back to xterm's DOM renderer when no context is given or the context is lost (`onContextLoss` of the add-on, *verified* in `TerminalWidget.tsx`) | built |
| Widths | Unicode 11 ([Size](#size)) | built |
| Find | `find.ts` (state, count, events, announcements), `findAddon.ts`, `TerminalFindBar.tsx`, hooks in `TerminalWidget.tsx`; `isFindKey` in `input.ts`, `findColours` in `theme.ts`. **Built 2026-12-05** (step 14, part 1; the two layout faults are fixed) | built |
| Links | `links.ts`, `linkProvider.ts`, hooks in `TerminalWidget.tsx`, props `links` and `cwd` in `RemoteTerminal.tsx` ([Links](#links)). **Built 2026-12-05** (step 14, part 2; not seen on screen with a mouse) | built |
| Copy and paste | `clipboard.ts` (the selection's text, the paste plan), `clipboardControl.ts` (keys, events, `copyOnSelect`, the refusal line), `TerminalPasteDialog.tsx`; `isCopyKey` and `isPasteKey` in `input.ts` ([Input](#input), [Selection and copy](#selection-and-copy)). **Built 2026-12-05** (step 14, part 3; the dialog and a copy not seen on screen) | built |
| Right-click menu | `terminalMenu.ts`, hooks in `TerminalWidget.tsx`, `hovered` on `LinkRoute` in `linkProvider.ts`, `openMenuFor` in `contextMenuListener.ts`, `data-menu-owns-fields` in `menuResolve.ts`, `term.menu.*` in `strings.ts` ([Selection and copy](#selection-and-copy)). **Built 2026-12-05** (step 14, part 4; seen on screen in the harness, except the link items, a right-click with mouse reporting on and Paste) | built |
| Commands | `focus`, `clear`, `scroll`, `select.all`, `select.clear`, `zoom`, `refit`; `find.*` run since 2026-12-05 ([Find](#find)) | built |

**Not built:** step 14 is done; left is step 15: bell and title events, the reserved keys, accessibility. The server side of the wire, including the **"snapshot complete" signal** `pty.replayed` (step 9) and the input half (step 10), is built.

## Tests (planned)
- Contract: `packages/plugin` types and the `COMPONENTS` row, and that no command writes to a session.
- The wire reader, with no DOM (as `ScreencastReader`): replay, `from`, ack pacing, a dropped socket, a gap past the ring.
- The widget over a fake wire: size to cells, input bytes, reserved keys, bracketed and multi-line paste, link rules, title and bell throttling, the hidden dispose and re-attach.
- The theme: tokens read again on a switch; contrast of the palette in both themes.
- An end-to-end run through the real core with a `cat` and a `yes` flood: done in part (step 13, [Very long output](#very-long-output)).
