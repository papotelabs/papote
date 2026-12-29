# Command palette and shortcuts

The palette is one box, opened with Ctrl+K (Cmd+K on a Mac) or the search icon in the top bar, that finds and runs commands of Papote and of the workspace's plugins, and opens workspaces and conversations by name. Shortcuts are the keys those commands run on, which the person can change. Part of [[Features]].

## What the person can do

- The top bar's **Search or run a command** button opens the palette; its tooltip names the key. Type, pick a result, and Papote runs the command or goes to the result.
- A plugin's command names its plugin after its title ("· Git"), and typing the plugin's name finds its commands; Papote's own commands carry no owner, and the word "Papote" finds none of them ([commandMatch.ts](file:shell/src/keys/commandMatch.ts)).
- A typed query also lists the **Workspaces** and **Conversations** whose name holds every word of it, at most 6 of each, on Home as in a workspace; a conversation row names its workspace, and picking a row goes where the workspace switcher's or the Agents button's row would ([paletteNames.ts](file:shell/src/state/paletteNames.ts)).
- Plugins can add results of their own to a search, shown by provider. Typing is matched without regard to accents or case. A slow plugin shows nothing rather than holding up the list, and each gives at most 8 results.
- The highlighted row stays on its item while the list updates under it (results come in, a conversation's activity reorders it), until the query changes; Enter runs that row. "Nothing matches" waits while plugins answer or the conversations' and workspaces' lists load: the footer says "Searching…" meanwhile ([Palette.tsx](file:shell/src/ui/keys/Palette.tsx)).
- **Settings › Papote › Keyboard shortcuts** lists every command with its keys, grouped by owner, searchable by command or keys. The person rebinds by pressing the key cell, sees conflicts, can **Replace** the other command's key, and **Reset** one command, one owner's, or all.

## What to expect

- Shortcuts belong to the person: kept on this computer, the same in every workspace, never in a workspace's files, and only what differs from the defaults is kept.
- A few core keys are reserved and shown locked. An override for a command that is gone (its plugin removed) is kept and shown dimmed.
- A plugin command marked global can have a system-wide key in the desktop app.
