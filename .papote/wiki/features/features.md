# Features

The core features of Papote: what Papote itself does for the person, whatever plugins are added. What a plugin adds (Git, Files, Wiki and so on) belongs to that plugin. Each feature has a short page that tells the person what the feature does for them: what they can do, what they see and what to expect.

**Checked against the code on 2026-12-18.**

## In short

- **Conversations** are where everything happens: the person talks with agents, sees their state at a glance, starts prepared ones from a menu, attaches files, shrinks long ones, and can start talking before a workspace exists.
- **Agents** are Markdown files the person can read and change; they hand tasks to each other, ask the person on cards, run on a schedule, and improve from lessons the teacher proposes from past conversations.
- **Safety** is built in: each act of an agent is allowed, asked or denied by an approval level, each plugin reaches only what it was granted, secret values never reach an agent, and safe mode recovers from a broken plugin.
- **Workspaces** gather the plugins a person added, each conversation can work in its own folder, plugins come from a marketplace, and outside MCP servers can be linked.
- **Providers and cost:** the person picks provider, model and effort per conversation and sees what each turn costs, with caps that pause a turn before it runs away.
- **The interface** keeps the person informed (bell, the Agents button, toasts, Activity, the background tray), lets an agent point at any place on screen, and offers a command palette, shortcuts and searchable settings.

## Conversations

| Feature | What it does |
|---|---|
| [[Conversations]] | The panel and full list; five states; queued messages, stop, rename, tags, delete with undo |
| [[Prepared conversations]] | A new conversation started from a menu, a wand or the New menu with a preset setup and a message rendered from a template, unsent or sent from a Start dialog |
| [[Learning from conversations]] | A teacher agent reads past conversations and proposes lessons that edit what agents are told |
| [[Compaction]] | The person shrinks what the model reads of a long conversation, keeping every message visible |
| [[Attachments]] | Images and files added to a message |
| [[Export and rating]] | Export a conversation to a file for a pull request; ratings are kept by the server, with no control in the window yet |
| [[Conversations outside a workspace]] | Home: talk before a workspace exists, then move the conversation into one |

## Agents

| Feature | What it does |
|---|---|
| [[Agents]] | Agents as Markdown files: the Assistant, Papote's own, the workspace's and the plugins'; defaults and layered instructions |
| [[Agent calls]] | One agent hands a task to another: nested, handoff or new |
| [[Cards and questions]] | An agent asks the person a question or for a confirmation on a card, and a turn waits for the answer |
| [[Automations]] | A conversation run on a schedule with no person present |

## Safety

| Feature | What it does |
|---|---|
| [[Approval levels]] | Rules that allow, ask or deny each act, per workspace and per conversation |
| [[Plugin permissions]] | What each plugin may reach, and how an agent asks for more |
| [[Secrets]] | Where secret values live and who may read them |
| [[Safe mode]] | Start without any plugin's interface changes so a broken one can be fixed |

## Workspaces and plugins

| Feature | What it does |
|---|---|
| [[Workspaces and working folders]] | What a workspace holds; making, renaming, deleting it; a working folder per conversation |
| [[Marketplace and updates]] | Find, add, remove and update plugins and their sources |
| [[External MCP servers]] | Link outside MCP servers and turn them on per workspace |

## Providers and cost

| Feature | What it does |
|---|---|
| [[Providers and models]] | Provider, model and effort per conversation; Detect; tiers |
| [[Usage and caps]] | What a turn costs and the caps that pause it |

## Interface

| Feature | What it does |
|---|---|
| [[Notifications and the bell]] | Bell entries, toasts, sounds and desktop notices, and what reaches the person; the top bar's Agents button with the conversations that need the person or are working ([[Notifications and the bell#The Agents button]]) |
| [[Show links]] | An agent answers "where is it" with a link that opens the page and rings the element |
| [[Activity]] | The log of what plugins reached or were refused |
| [[Background activities]] | The status bar's tray: work Papote and plugins do that no screen shows, with its progress |
| [[Command palette and shortcuts]] | Search and run commands; the person's keyboard shortcuts |
| [[Settings]] | The settings pages, their search and the experimental flags |
