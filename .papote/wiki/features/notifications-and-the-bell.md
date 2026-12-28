# Notifications and the bell

Something the person should hear about raises one notification: an agent's notice, a turn that needs them, a turn that finished and waits for them, a plugin's notice, or a plugin that was updated automatically. The **bell** keeps them; Papote can also show a toast, play a sound or raise a desktop notice. Next to it, the **Agents** button shows which conversations wait on the person or are working now. Part of [[Features]].

## What the person sees

- The bell lists entries, newest first, each with a read state. An entry that needed the person is marked settled once its card is answered, declined or expired. The same bell shows in every window and after a restart.
- Five kinds: a notice from an agent, needs you, turn finished, a notice from a plugin, and plugin updated. An agent's notice can carry a button that opens a page or runs a plugin command only when pressed.
- An entry's title and its body are on separate lines. A turn finished quotes the first plain sentence of the answer's prose, passing over code, tables, JSON and lone ids, and has no body when the answer has no prose ([bell_sentence.rs](file:crates/papote-core/src/engine/bell_sentence.rs)).
- The chips **All**, **Unread** and **Needs you** each count what they list within the workspace picked in the workspace chip, with "+" while older entries are not loaded ([bellRows.ts](file:shell/src/state/bellRows.ts)). **Needs you** lists only entries whose card still waits, read or not.
- A plugin refused outside an agent's tool call raises a notice titled in plain words with the plugin's name ("Git could not connect to https://a.org"), whose body says what it is not allowed to do in this workspace and how to grant it: **Grant again** or **Unblock** on the plugin's page (Settings › Plugins › <plugin>, What it may touch), or **Always allow** on the card an agent's tool call raises ([refused_notice.rs](file:crates/papote-core/src/plugin/refused_notice.rs)). It goes to the bell and Activity only: no toast, no sound, no desktop notification (`quietNotice` in [notificationRules.ts](file:shell/src/state/notificationRules.ts); a program not found or a locked secret store still reacts). Its entry has **Open <plugin> settings** beside **See Activity**, and no Investigate. An item the manifest marks `optional` raises no notice at all ([[Plugin grants#An item missing at run time]]).
- Times read "now", "33 min. ago" under a day, then the time under the day's heading.
- Settings › Papote › Notifications has **Do not disturb** (for an hour, until a time or tomorrow), for each kind whether to show a toast, play which sound and raise a desktop notice, the sounds' volume, a mode per workspace, and Advanced. Desktop notices ask for the system's permission when the person presses to turn them on, never on load.

## What to expect

- Agents use notifications only for a result the person waits on, never progress, at most 5 a minute.
- The newest 500 entries within 30 days are kept.
- The sound, toast and desktop choices belong to this computer and are shared by its windows.

## The Agents button

A robot button in the top bar, just before the bell ([AgentsMenu.tsx](file:shell/src/ui/frame/AgentsMenu.tsx)). It is not a notification: it shows the conversations' live states, the ones the conversation list shows.

- **Badge:** one dot, no number (the bell and the pane bar hold the counts): red while a conversation needs the person, else the working dot while one works; none when there is neither. Its accessible name is "Active conversations", or "Active conversations: 2 need you and 1 working" ([agentsStrings.ts](file:shell/src/state/agentsStrings.ts)).
- **Popover:** titled **Active conversations**, with two groups, **Needs you** (waiting on the person's answer or card) and **Working** (their turn runs), each newest first by creation time, so rows do not move while a turn runs. A row shows the conversation's title, a long one wrapped to three lines; a working one that waits for a free process place ([[Conversations]]) stays in **Working** with a still "◌" mark and "Waiting for a place" under its title ([AgentsList.tsx](file:shell/src/ui/frame/AgentsList.tsx), built 2026-12-28); pressing it opens the conversation and closes the popover. With none in either group it says "Nothing running, nothing waiting on you".
- **Scope:** a toggle between **This workspace** (the default) and **All workspaces**, where each row also names its workspace ("Outside any workspace" for Home's). The choice is kept on this computer in `localStorage` under `papote.agents.scope`. Outside a workspace (Home, Settings) every workspace shows, with no toggle.
- **Keys:** ↓ ↑ move among the rows, around the ends, Home and End reach the first and last, Enter opens a row. Escape or a press outside closes the popover and gives focus back to the robot. Opening the bell closes it, and opening it closes the bell.
- **Data:** the shell reads the headers that the `workspace/<slug>` topic (this workspace) or the `conversations` topic (all) already hold ([agentsMenu.ts](file:shell/src/state/agentsMenu.ts)); there is no server call of its own.

**Built 2026-12-21**, checked against the shell's code that day.
