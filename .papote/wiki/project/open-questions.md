# Open questions

Questions nobody has settled yet. Work already planned is on the [[Roadmap]]; the first release is in [[MVP scope]]. When a question is settled, write the answer into the page it concerns and remove it here.

## Agents and tools

- **Refused permissions.** Should a turn wait after a `permission-refused` card, and may the person edit a `call_agent` that is under review? ([[Core tools and cards]])
- **Nested runs.** **Switch model** on a `turn-failed` card inside a nested `call_agent` run changes the conversation's model, not the run's. Should it? ([[Core tools and cards]])
- **Showing a secret.** No method gives the shell the value for **Show** and **Copy** on a `show_secret` card. Should there be one, and how is the outcome recorded? ([[Core tools and cards]], [[Secrets]])
- **Command tool filters.** The core picks an `rtk` filter from a fixed table, so `cargo build` or `pnpm install` show raw. Extend the table, or ask `rtk` to choose? ([[Token savings]])
- **Command tool gate.** `ask-large` asks only for shells and interpreters. Should `docker`, `ssh` and `sudo` ask too? ([[Core tools and cards]])
- **Command tool network.** A refused host on a port other than 80 and 443 is recorded as `https://host:port`, which is a guess for plain HTTP. ([[Core tools and cards]])
- **Settings card.** Always allow on a card changes the core's grant with no live update, so Settings › This workspace must be reloaded. Add a topic? ([[Core tools and cards]])
- **Plugin notes.** How large can the plugin notes in the agent's instructions grow with many plugins? ([[Agent protocol]])
- **Agent–user interaction.** Most of it is still a proposal. ([[Agent–user interaction]])

## Commands, menus and slots

- **Handler submenus.** Sub-items stay on `plugin.call`, so they cannot answer a route. Should they go through the core too, and should `plugin.call` stop accepting command, menu and search handlers? ([[Core slot handlers]])
- **Last path of a tab.** Should a route to a tab's root reopen the last file? ([[URL format]])
- **Same tab id.** Two plugins lending one tab id: the second is dropped without a message. Should the person be told? ([[Plugin runtime]])
- **`when`.** The core passes it through and never evaluates it. ([[Plugin runtime]])
- **Backend WebSocket.** Which operations beyond `set` and `append`? ([[Backend design]])
- **Dashboard.** Should `slot.list` tell a slot's owner about every plugin the core knows, or only those that lend to its slots? ([[Dashboard plugin]])

## Plugins, sandbox and secrets

- **Program missing.** What shape does the `program-missing` result take inside the component? ([[Plugin sandbox]])
- **Limits.** What does a call that waits on the host do, and how many are queued? ([[Plugin sandbox]])
- **Allow once for a file.** A dynamic grant takes effect when the plugin next starts. Should **Allow once** also restart the plugin, or not be offered for files? ([[Core tools and cards]])
- **Plugin services.** Naming them, and showing `keepAlive` to the person. ([[Plugin runtime]])
- **Grant records.** Should a grant record the backend kind explicitly (`none`, `wasm` with its hash, `native`) rather than `wasm` with no hash for a plugin added without a backend? ([[Plugin sandbox]])
- **Where plugins are listed.** The per-workspace list lives in SQLite today; the spec's `installed.json` field is not built. Which holds? ([[Plugin runtime]])
- **Refused manifest.** An agent's proposal of a plugin whose manifest is refused answers `unknown plugin`. Should it say why? ([[Core tools and cards]])
- **Marketplace.** Should its category, source and sort be in the address? Should its pages read every workspace instead of one? ([[URL format]], [[Updates and distribution]])
- **Secrets.** A per-workspace override, rotation, OAuth refresh, deletion on workspace removal, exports and snapshots, customisation secrets, and the `secret:` syntax. ([[Secrets]])
- **Plugin SDK.** The `dist` layout and the versioning of `api`; a generated `Manifest` type. ([[Plugin SDK]])
- **Plugin manifest.** General plugin-to-plugin calls beyond the slot owner's `slot.call`; the `http://host` grant meaning port 80. ([[Plugin manifest]])
- **Customisations.** How a customisation links to the conversation that changed it, how they depend on each other, and what happens when a plugin they read is updated or removed. ([[Customisation]])

## Conversations and Home

- **Provider before the first message.** The shell does not know the default provider and model before a conversation exists, so the chip reads "Assistant · default model". ([[App shell and workspace]])
- **Moving a conversation.** Should the person move one between two workspaces, and should the Assistant offer a move? ([[Conversations and agents]])
- **Images.** Should **Send** block when the provider chosen mid-draft cannot read images? Should the new-conversation form and Home's prompt take images? ([[Conversations and agents]], [[Screenshot plugin]])
- **Files plugin.** The approval screen for `sensitive` settings from a cloned repository; where the personal keymap is stored; how Files tells the person of a command's write when no conversation is known. ([[Files plugin]], [[Code editor widget]])

## To verify

- External links on the plugin store page, checked by unit tests only, not in the running desktop app. ([[Updates and distribution]])
- Paste in the Tauri WebView2: the shell calls `navigator.clipboard.readText`, which may need a Tauri clipboard command. ([[UI component guidelines]])
- The `rtk` layout of a real NSIS install, reasoned about and not checked. ([[Token savings]])

## After the MVP

**Deployment** ([[Deployment]])

- Who creates, routes and stops the remote boxes, and what is in them.
- Can the desktop app switch between local and remote backends, or move a workspace?
- Who operates the host, and who backs it up?
- A phone app: native or a wrapped web app, push, and addresses for panels.

**Updates and distribution** ([[Updates and distribution]])

- Version schemes of Papote and of its data.
- The artifact server's operator, publishers, review, privacy and paid or private plugins.
- The version scope of a plugin: instance, workspace or pinned.
- How a client and a server of different API versions behave, how downgrades and offline use work, and how a running server announces maintenance.
- Should clients learn of a server release the operator has not deployed? Are auto-updaters such as Watchtower supported or discouraged?
- Where the release repository is hosted, and its domain.
- Should the update toast exist, and should **Later** persist per version?
- Installing from a folder or a zip: where the id and version come from, how a plugin that is also in a local folder source behaves, and which checks run.
- Should a local folder be watched for changes?
- Which core parts update with Papote, and should the backbone update by itself?
- Should the snapshots kept before a migration also be bounded by size or age? ([[Threat model]])

**Agents and plugins**

- Core tools after the MVP ([[Agent protocol]]).
- Whether Claude Code's contract generalises to other outside agents ([[Claude Code provider]]).

**UI** ([[UI component guidelines]], [[Frontend performance principles]])

- Shared breakpoints for `compact`, `regular` and `wide`, and who measures a view's slot.
- Budget numbers for first paint, long tasks and bundle size.
- Whether the component library becomes part of the plugin contract, which needs versioning.
