# Codex plugin

Shows the state of the OpenAI Codex CLI (`codex`) for people who chat through Papote's Codex provider. Its Codex tab has three sections: Codex CLI (found, version, from `codex --version`), Usage limits (said plainly to be unreported by the CLI) and Service status (status.openai.com). A Dashboard panel shows the same in small.

The sign-in is not read: the runner gives a plugin's program an empty home of its own, so `codex login status` would always say "Not logged in", and `~/.codex/auth.json` holds tokens the plugin never reads. The tab says so and points to Settings › Providers & models, where Papote's Codex provider checks it. Once the core lends its own check of `codex` to the plugin (as it lends `claude.status` to the Claude plugin), the views already draw `path`, `signedIn` and `signInMethod` when `cli.inspect` answers them.

Permissions: `program:codex` (optional: without it the tab and the panel say the Codex CLI is not found, and that `codex` is not among the programs granted to the plugin) and `network:https://status.openai.com`.
