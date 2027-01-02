# Notifications and the bell

Something the person should hear about raises one notification: an agent's notice, a turn that needs them, a turn that finished and waits for them, a plugin's notice, or a plugin that was updated automatically. The **bell** keeps them; Papote can also show a toast, play a sound or raise a system notification, and with a remote Papote alert a phone or browser that has Papote closed. Next to it, the **Agents** button shows which conversations wait on the person or are working now. Part of [[Features]].

## What the person sees

- The bell lists entries, newest first, each with a read state. An entry that needed the person is marked settled once its card is answered, declined or expired. The same bell shows in every window and after a restart.
- Five kinds: a notice from an agent, needs you, turn finished, a notice from a plugin, and plugin updated. An agent's notice can carry a button that opens a page or runs a plugin command only when pressed.
- An entry's title and its body are on separate lines. A turn finished quotes the first plain sentence of the answer's prose, passing over code, tables, JSON and lone ids, and has no body when the answer has no prose ([bell_sentence.rs](file:crates/papote-core/src/engine/bell_sentence.rs)).
- The chips **All**, **Unread** and **Needs you** each count what they list within the workspace picked in the workspace chip, with "+" while older entries are not loaded ([bellRows.ts](file:shell/src/state/bellRows.ts)). **Needs you** lists only entries whose card still waits, read or not.
- A plugin refused outside an agent's tool call raises a notice titled in plain words with the plugin's name ("Git could not connect to https://a.org"), whose body says what it is not allowed to do in this workspace and how to grant it: **Grant again** or **Unblock** on the plugin's page (Settings › Plugins › <plugin>, What it may touch), or **Always allow** on the card an agent's tool call raises ([refused_notice.rs](file:crates/papote-core/src/plugin/refused_notice.rs)). It goes to the bell and Activity only: no toast, no sound, no desktop notification (`quietNotice` in [notificationRules.ts](file:shell/src/state/notificationRules.ts); a program not found or a locked secret store still reacts). Its entry has **Open <plugin> settings** beside **See Activity**, and no Investigate. An item the manifest marks `optional` raises no notice at all ([[Plugin grants#An item missing at run time]]).
- Times read "now", "33 min. ago" under a day, then the time under the day's heading.
- Settings › Papote › Notifications has **Do not disturb** (for an hour, until a time or tomorrow), for each kind whether to show a toast, play which sound and raise a system notification (the column **System**, called Desktop before 2026-12-28), the sounds' volume, a mode per workspace, and Advanced, whose **Toast position** picks the window's corner the toasts appear in: top left, top right, bottom left (the default) or bottom right, always at the bottom, full width, on a phone ([NotificationAdvanced.tsx](file:shell/src/ui/settings/NotificationAdvanced.tsx), where they stand: [[UX guidelines › Interaction#Notifications]]). System notifications ask for the system's permission when the person presses to turn them on, never on load. In a browser tab the permission line says they show only while Papote stays open in that browser ([NotificationKinds.tsx](file:shell/src/ui/settings/NotificationKinds.tsx)).

## Removing entries

An entry leaves the bell for good, read or not: the server deletes it, so it is gone from every window and after a restart, its toast, system notification and pushed notification too ([notifications.ts](file:shell/src/state/notifications.ts), `notifications.dismiss` in [[Backend › Topics and notifications#The bell]]).

- **Opening an entry** (pressing its row in the bell, its toast, its system or pushed notification) opens its conversation or place and removes it. A pushed notification clicked while the page still connects removes it once connected.
- **A conversation on screen** (open, with Papote in front for a moment), whatever route opened it (the bell, the conversation list, a link, a toast, a notification, Papote coming in front again): every entry about it leaves the bell, read or not, `needs-you` ones and the folded earlier ones included, and those the bell has not loaded yet too. A new entry about it while it is on screen is removed as it comes. Open behind another program, nothing is removed.
- **The x** on each entry, folded earlier ones included ([BellEntry.tsx](file:shell/src/ui/frame/BellEntry.tsx)), removes that one entry without opening anything; the dropdown stays open and the focus moves to a neighbouring entry's x. Its tooltip is "Remove", its accessible name "Remove from notifications: <title>". The right-click menu has **Remove** too, after **Mark read**.
- **Delete all**, at the left of the dropdown's foot and in the head's right-click menu after **Mark all read** ([Bell.tsx](file:shell/src/ui/frame/Bell.tsx)), removes every entry the workspace picker shows, read or not, those the bell has not loaded yet too: all of them, one workspace's, or those outside any workspace. The chips (All, Unread, Needs you) do not narrow it, as with Mark all read ([bellScope.ts](file:shell/src/state/bellScope.ts)); its tooltip names what it clears. It asks no confirmation, and is disabled when nothing is left to clear or while one is on its way. It clears through the newest entry the bell had when pressed, so an entry that arrives after the press stays. A deleted needs-you entry does not answer its card: the card still waits in its conversation.
- The entry goes at once; if the server refuses, it comes back with an error line ([bell.ts](file:shell/src/state/bell.ts)). A list page or a `notification` that was on its way does not bring a removed entry back ([bellGone.ts](file:shell/src/state/bellGone.ts)).
- **Mark read** stays, in the right-click menu: it keeps the entry and drops its unread dot.

**Built 2026-12-30**, checked against the code that day. Before, opening an entry or its conversation marked it read.

## What to expect

- Agents use notifications only for a result the person waits on, never progress, at most 5 a minute.
- The newest 500 entries within 30 days are kept.
- The sound, toast and system choices belong to this computer and are shared by its windows.

## Notifications on this device

A part of Settings › Notifications, shown only in a browser tab of a remote Papote ([NotificationDevice.tsx](file:shell/src/ui/settings/NotificationDevice.tsx), [push.ts](file:shell/src/state/push.ts)): it turns on Web Push, so this phone or computer is alerted while Papote is closed or the screen locked. The desktop app and a local Papote do not show it. It replaces the permission line of the kinds above, which would say the same twice. How the server sends is in [[Backend › Topics and notifications#Web Push]] and [[Remote backend#Web Push]].

- **What is pushed:** the kinds whose **System** switch is on, under the same rules as a system notification: the workspace's mode, Do not disturb (Needs you included) and its nightly hours in this browser's time zone; a notice that a plugin was refused something outside any tool call is never pushed (a missing program or a locked store still is). **Show the text** (Advanced) off sends no title or text at all, only "Dev: a conversation needs you". A change of the settings is sent to the server 0.8 s after the last one, from one window only.
- **Buttons:** **Turn on for this device** asks the browser's permission from that press only, never on load; then **Send a test** (its outcome in words: sent, no longer valid, refused, push service unreachable, or too soon) and **Turn off for this device**. A line under them says the text is encrypted for this device alone.
- **No double alert:** with push on here, the page shows no system notification of its own; the push shows it, and while Papote is in front on this device the server holds the push back, so only the page's toast shows. An entry read or removed elsewhere closes its pushed notification here.
- **A click** on a pushed notification focuses an open Papote window and opens the entry as the bell does (its conversation or place, removed from the bell, its toast gone), or opens a window at that place; only a place on Papote's own origin opens. A test's click opens Settings › Notifications.
- **Sign out** drops this browser's subscription; the server removes the subscriptions of that session too, and Sign out everywhere all of them. A session that expires keeps them.

| State | What the part says ([notificationStrings.ts](file:shell/src/state/notificationStrings.ts), [pushSupport.ts](file:shell/src/state/pushSupport.ts)) |
|---|---|
| iPhone or iPad not opened from the Home Screen | Add Papote to the Home Screen first (Share, Add to Home Screen) and open it from its icon; it needs iOS 16.4 or later |
| iOS older than 16.4 | It cannot receive web notifications: update iOS, then add Papote to the Home Screen |
| Permission blocked | Notifications are blocked for this site: allow them in the browser's site settings, or on a phone in its Settings › Notifications |
| Permission prompt closed without an answer | Papote was not allowed to notify: press Turn on again and choose Allow |
| Page not on HTTPS | Open Papote at its `https://` address |
| Browser without service workers or push | Use a recent Chrome, Edge, Firefox or Safari |
| Push service unknown | This browser's push service (its host named) is not one Papote sends to |
| Server's origin not HTTPS, secret store locked or unusable, subscriptions unreadable | Says which, and what to fix on the server |

**Built 2026-12-28.** Verified that day by the unit and integration tests, with a local fake push service, and by looking at the part on a loopback remote server at 390×844 and 1280×800 in headless Edge, where the permission is refused, so no real subscription was made. Delivery to a real Android phone or iPhone is not verified.

## The Agents button

A robot button in the top bar, just before the bell ([AgentsMenu.tsx](file:shell/src/ui/frame/AgentsMenu.tsx)). It is not a notification: it shows the conversations' live states, the ones the conversation list shows.

- **Badge:** one dot, no number (the bell and the pane bar hold the counts): red while a conversation needs the person, else the working dot while one works; none when there is neither. Its accessible name is "Active conversations", or "Active conversations: 2 need you and 1 working" ([agentsStrings.ts](file:shell/src/state/agentsStrings.ts)).
- **Popover:** titled **Active conversations**, with two groups, **Needs you** (waiting on the person's answer or card) and **Working** (their turn runs), each newest first by creation time, so rows do not move while a turn runs. A row shows the conversation's title, a long one wrapped to three lines; a working one that waits for a free process place ([[Conversations]]) stays in **Working** with a still "◌" mark and "Waiting for a place" under its title ([AgentsList.tsx](file:shell/src/ui/frame/AgentsList.tsx), built 2026-12-28); pressing it opens the conversation and closes the popover. With none in either group it says "Nothing running, nothing waiting on you".
- **Scope:** a toggle between **This workspace** (the default) and **All workspaces**, where each row also names its workspace ("Outside any workspace" for Home's). The choice is kept on this computer in `localStorage` under `papote.agents.scope`. Outside a workspace (Home, Settings) every workspace shows, with no toggle.
- **Keys:** ↓ ↑ move among the rows, around the ends, Home and End reach the first and last, Enter opens a row. Escape or a press outside closes the popover and gives focus back to the robot. Opening the bell closes it, and opening it closes the bell.
- **Data:** the shell reads the headers that the `workspace/<slug>` topic (this workspace) or the `conversations` topic (all) already hold ([agentsMenu.ts](file:shell/src/state/agentsMenu.ts)); there is no server call of its own.

**Built 2026-12-21**, checked against the shell's code that day.
