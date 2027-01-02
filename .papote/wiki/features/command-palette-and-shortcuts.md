# Command palette and shortcuts

The palette is the header search, one box opened with Ctrl+K (Cmd+K on a Mac) or the top bar's search field ("Search or run a command" and the key, centred from regular width; a search icon under it), that finds and runs commands of Papote and of the workspace's plugins, and opens workspaces, conversations, plugins' results and Settings pages. Shortcuts are the keys those commands run on, which the person can change. Part of [[Features]].

## Kinds and keys

- A row of chips under the field: **All**, **Commands**, **Workspaces**, **Conversations**, one per `shell.search` provider of the workspace (Files, Wiki, Mockups, Dashboard…), **Settings** ([searchHits.ts](file:shell/src/keys/searchHits.ts)). Each says how many it found, `3…` while it is still searched, and is dimmed with no count when it found nothing or could not search; narrowed to a kind, All shows no count ([kindResults.ts](file:shell/src/keys/kindResults.ts), [PaletteKinds.tsx](file:shell/src/ui/keys/PaletteKinds.tsx)).
- ↑↓ choose (wrapping), Enter runs, **Tab** and **Shift+Tab** narrow to the next and previous kind (All comes before the first), **Backspace** in an empty field goes back to All, Esc closes. The kind narrowed to shows as a token in the field. A result's own `shortcut` runs it from anywhere in the list ([Palette.tsx](file:shell/src/ui/keys/Palette.tsx)).
- Typing is matched without regard to accents or case. A plugin's command names its plugin after its title ("· Git"), and typing the plugin's name finds its commands; Papote's own carry no owner ([commandMatch.ts](file:shell/src/keys/commandMatch.ts)). A Settings page that a command found alongside opens is left out of All.

## The list

- **Empty field:** **Recent**, the last 5 things opened from the search, with **Clear**, then the first 4 commands. Recent is kept per workspace on this computer (local storage), at most 12 entries, newest first; an entry whose conversation, workspace, command or plugin is gone is dropped, and a conversation moved since opens in the workspace it is in now ([searchRecent.ts](file:shell/src/state/searchRecent.ts)).
- **Typed, All:** **Best match**, the 3 rows across kinds whose title matches best (the whole title, its start, a word's start, inside it), never by the scores plugins give ([searchRank.ts](file:shell/src/keys/searchRank.ts)); then up to 3 rows of each kind with **Show all N ›**, which narrows to it ([searchLayout.ts](file:shell/src/keys/searchLayout.ts)).
- **Narrowed:** all the kind's rows; Conversations splits them into **In the title** and **In the messages**, a provider's rows keep its own groups. When fewer are listed than match: "Showing the first N of M. Type more to narrow the list."
- **Look further**, when nothing matched: the providers' secondary rows (Files' search in all files) and "Ask in a new conversation", which opens a new conversation holding the text as an unsent draft. Enter runs the first way to look further by default, never Ask; to ask, choose its row with the arrows or the pointer ([paletteRun.ts](file:shell/src/state/paletteRun.ts)).
- **Conversations** are found by title in every workspace (those this window holds), and, in the open workspace, by title and message text through `conversation.search` ([[Backend › Transport#conversation.search]]); a message match shows "In a message: “…”" with the words marked. A row names its workspace when it is another one, else who it is with ([paletteNameHits.ts](file:shell/src/state/paletteNameHits.ts)).
- Plugins and `conversation.search` are asked 120 ms after typing pauses: 8 rows each in All, 50 for the one kind narrowed to; Tab back to All asks nothing again ([paletteSearch.ts](file:shell/src/keys/paletteSearch.ts), [paletteSources.ts](file:shell/src/state/paletteSources.ts)).

## What it says

| State | What the person sees |
|---|---|
| Still searching | The chip's `…`, "Still searching Files…" with a spinner, "Searching…" in the footer |
| No answer in 1.5 s | "Files did not answer in time, so its results are missing." and **Retry**, an option after the rows that the arrows reach, never chosen by default; an answer that comes later is still shown. A failure says "could not search" |
| Nothing found | "Nothing matches “…”." and "Searched Commands, … in <workspace>."; narrowed, "Nothing in <kind> matches “…”." |
| Not connected | Papote's own commands, workspaces, the conversation titles this window holds and Settings are searched; messages and plugins come back with the connection, which asks again |
| No workspace open | "Conversations are searched by title. Open a workspace to search their messages and its plugins too." |

The footer counts the results, naming the kinds that are missing ("12 results, without Files"). A Conversations count shown as "252+" is a lower bound: the search of short words stopped at its reading limit ([PaletteNotes.tsx](file:shell/src/ui/keys/PaletteNotes.tsx), [paletteStrings.ts](file:shell/src/state/paletteStrings.ts)).

## Rows keep their place

A new text keeps the list on screen until every kind asked has answered, or 500 ms (`SETTLE_MS`); the empty field's list is never kept under a text, and until the list settles each answer rebuilds it, so a plugin's exact match can still enter Best match. From the settle (the time, Enter, an arrow, the pointer choosing a row), rows stay where they are while the results hold them, and the chosen row stays chosen. Late rows go to the end of the list; those of a section above others under a heading of their own, "Conversations, continued". Enter while results settle settles the list at once and runs the row the person saw selected, chosen or by default; if the new list does not hold that row, nothing runs. Once plugin code ran in the window, a row runs only on the person's own press ([trustedPress.ts](file:shell/src/ui/lib/trustedPress.ts)). Opening another workspace starts the search again in All ([palette.ts](file:shell/src/state/palette.ts)).

## Shortcuts

- **Settings › Papote › Keyboard shortcuts** lists every command with its keys, grouped by owner, searchable by command or keys. The person rebinds by pressing the key cell, sees conflicts, can **Replace** the other command's key, and **Reset** one command, one owner's, or all.
- Shortcuts belong to the person: kept on this computer, the same in every workspace, never in a workspace's files, and only what differs from the defaults is kept.
- A few core keys are reserved and shown locked. An override for a command that is gone (its plugin removed) is kept and shown dimmed.
- A plugin command marked global can have a system-wide key in the desktop app.

## Keys and focus

A plugin's `shell.command` with `keys` and a `scope` runs while the focus is in an element of that scope; a view marks one with the `scope` prop (the Git Review's pane and tab use `git.review`). These rules let a single-key command (`v`, `j`, `/`) work without stealing typing:

- **Typing never runs a single key.** In a text field, a select or editable text, only keys with Mod, Ctrl or Alt run a command. Read-only text is not typing for a character key: a single key still runs while the person selects text in a read-only editor or diff, but the arrows, Enter and Delete stay the text's. A diff being resolved counts as typing whatever the key ([typing.ts](file:shell/src/keys/typing.ts)).
- **Focus on nothing.** When a view redraws the element the person had focused, the focus falls to the page. A character key then goes to the scope the person last focused or pressed in, while an element of it is still drawn and seen on the same tab, else to the scope of the main tab's view. Other keys (Delete, Enter, F2, the arrows) never fall back, nor do the `editor`, `list` and `palette` scopes ([lastScope.ts](file:shell/src/keys/lastScope.ts)).
- **A command may move the focus.** For one second after the person's key ran a plugin's command, that plugin's views in the tab and its panes may move the focus (the Review's `/` pressed in the tab focuses the pane's filter), unless the person moved to a text field since. Otherwise a view moves the focus only from inside itself, from nothing, or within a second of the person's key or click in it ([focusGate.ts](file:shell/src/ui/lib/focusGate.ts)).
