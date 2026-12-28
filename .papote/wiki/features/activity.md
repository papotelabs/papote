# Activity

Activity is the record of what a workspace's plugins reached through the sandbox, or tried to and were refused. It lets the person see what a plugin does with the network, programs, secrets and files, and why something did not work. Part of [[Features]].

## What the person sees

- The **Activity pane** is on the right toolbar of a workspace, in place of the conversations. It lists entries newest first, live, with a **plugin** filter (every plugin added to the workspace, and any the log names) and an **outcome** filter; **Load older** pages back through the stored log, and choosing a filter loads its first older page at once, so a count reads "12+" while older matches are not loaded. A program run is one row: its start is folded into its end ([activity.ts](file:shell/src/state/activity.ts) `mergeRuns`). A refused or failed row shows its whole reason on a line of its own; a program's arguments are never shown. A row's time has seconds. A row's right-click menu copies its target or reason and sets the filters.
- An entry has a number, a time, the plugin, what it used (network, sockets, programs, secrets, proxy, files, and also a grant the person changed, a call to an MCP link's tool, tags a plugin set, a confirmation, a notice or an automation), a target, an outcome and bytes where they apply. Opening many files is folded together so reading a tree does not flood the log.
- **Outcomes:** allowed; refused (not granted: in an agent's tool call this raises a "permission refused" card, outside one a notice, see [[Plugin grants#An item missing at run time]]); failed (granted but could not be done); revoked (a grant taken back).
- A plugin's store page shows its **Usage** over 24 hours, 7 days or all that is kept: counts and bytes for network, proxy, programs, secrets and files, with refusals and failures.

## What to expect

- **Retention** (Settings › Workspace › Limits, Activity retention): days an entry is kept (1 to 3650, 30 by default) and most entries kept per workspace (1,000 to 1,000,000, 10,000 by default); the oldest go first.
- A plugin cannot write or hide its own entries.
