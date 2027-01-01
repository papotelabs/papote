# External MCP servers

A link lets Papote use the tools of an MCP server run by someone else (a hosted service, a company server) as if they were its own. The person links a server in Settings, or an agent proposes one on a card; each workspace turns the links it wants on. Part of [[Features]].

## What the person can do

- **Settings › Experimental › MCP servers** lists the links: add (**Test** first, then **Add**), edit, check, sign in, remove, and per link a switch for the workspace and a switch per tool. The page shows only while the MCP servers experimental flag is on (off by default).
- A link has a name, an https address, a way to sign in (none, a bearer token, a custom header or OAuth) and a call timeout (60 seconds by default). Tokens are kept in the secret store ([[Secrets]]).
- Every tool starts **off** and unapproved; the person switches on the ones they want. Every outside tool counts as medium size, so the shipped approval levels ask before a call ([[Approval levels]]). Each call shows in [[Activity]].
- An agent may propose a link, only with a URL the person gave it. The card shows the address and the sign-in kind, with **Test**, **Link** and **Decline**; nothing contacts the server until the person tests or links ([[Cards and questions]]).

## What to expect

- With the flag off, saved links stay, but none is connected to, none lends a tool and none can be made or changed. The person can still remove a link or turn it off in a workspace.
- OAuth opens the sign-in address at once, always in the system browser (never the Browser tab, whose profile agents share), and the link's status settles within five minutes.
- Papote talks to the server over https; it never runs a program for a link.
