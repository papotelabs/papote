# Privacy

Papote runs on your computer. It has no account, no server of its own that your work is sent to, and no telemetry. This page says what leaves your computer, to whom, and where Papote keeps what stays.

It describes the code in this repository. If you build a different version, or install a plugin from somewhere else, check that one.

## What goes to a model provider

A conversation is sent to the provider you chose for it. Five providers are built today.

| Provider | What happens | Sent to |
|---|---|---|
| **Anthropic API** | Papote calls the API itself, with the key in the `ANTHROPIC_API_KEY` environment variable. | `https://api.anthropic.com` |
| **Claude Code** | Papote runs the `claude` command on your computer, on your Claude subscription. Papote holds no key for it and never reads its login. `claude` then talks to Anthropic by its own means. | Whatever `claude` contacts |
| **OpenAI** | Papote calls the API itself, with the key in the `OPENAI_API_KEY` environment variable, else the OpenAI plugin's API key in Papote's secret store. | `https://api.openai.com` |
| **Mistral** | Papote calls the API itself, with the key in the `MISTRAL_API_KEY` environment variable, else the Mistral plugin's API key in Papote's secret store. | `https://api.mistral.ai` |
| **Mammouth** | Papote calls the API itself, with the key in the `MAMMOUTH_API_KEY` environment variable, else the Mammouth plugin's API key in Papote's secret store. Mammouth passes the conversation on to the vendor of the model you chose (Anthropic, OpenAI, Mistral, Google and others). | `https://api.mammouth.ai`, then that vendor |
| **Demo** | Echoes what you type and calls no model. Nothing is sent. | Nowhere |

For the real providers, a turn sends what the model needs to answer:

- the conversation so far, including your messages and the agent's earlier replies;
- the agent's instructions (its agent file and `.papote/instructions.md`, when the workspace has them) and the definitions of the tools it may call;
- the results of the tools it called. These can hold file contents, command output and page text from your workspace, and anything else a tool returned.

A model can therefore see any file or output an agent reads during a turn. Approval levels decide which tool calls ask you first.

Secrets are kept out of prompts by design: agents hold references, not values (see [Secrets](#secrets) below). This only holds for secrets that were set through Papote's store.

Claude Code is Anthropic's program, not Papote's. Papote starts it with the settings sources and Claude's own built-in tools turned off, and from a restricted environment (an allowlist of variables, without `ANTHROPIC_API_KEY`). What `claude` itself reports or stores is governed by Anthropic's terms for it, not by this page.

**Detect** (at start, when you press it in Settings › Providers & models, and when the Claude plugin asks for a fresh status) sends no conversation. It does send one request to a provider: when it finds an OpenAI, Mistral or Mammouth key, it sends that key to that provider's own API, and to no one else, to list the models it offers (`GET https://api.openai.com/v1/models`, `GET https://api.mistral.ai/v1/models`, `GET https://api.mammouth.ai/v1/models`). The request carries the key and nothing about you or your work. Without a key, nothing is sent to them.

A plugin whose id is a provider's can also have Papote check **that provider alone** again: the OpenAI, Mistral or Mammouth plugin when it asks for a fresh status, and any plugin you granted **provider.detect** (for instance after it downloaded or deleted a model). That check is the same as Detect's for that one provider: no other provider is checked and no other key is sent, it runs at most once every 10 seconds per provider, and the plugin is told only whether it ran, never a key or what was found.

Providers that Papote detects but does not support yet (Ollama, Codex) receive nothing: **Detect** only looks for them. The Ollama check is a request to `127.0.0.1:11434` on your own computer.

## Telemetry and analytics

None. A search of `crates/`, `shell/src/` and `plugins/` finds no analytics library, no crash reporter, no usage counter and no code that reports what you do to anyone. The network requests Papote makes are the ones listed on this page.

What Papote does keep about your use stays on your computer: a log, an Activity record of what plugins and agents did, and usage and cost figures for the budget. See [Where things are kept](#where-things-are-kept).

## Other network requests

Papote makes a request that is not to a provider only in these cases:

| What | When | To |
|---|---|---|
| **Update check** for Papote itself | On by default. Off if you turn **Updates** off in Settings › Experimental. The first check is 20 seconds after start, then daily. | `https://papotelabs.github.io/releases` (GitHub Pages). It fetches `updater/<channel>/latest.json`, then downloads an installer that is signed with Papote's update key from `https://github.com/papotelabs/papote/releases/download/`, which GitHub answers by sending the download on to `release-assets.githubusercontent.com` or `objects.githubusercontent.com`; Papote follows no other redirect. |
| **Plugin catalogue** | Off by default (Settings › Experimental › `remoteMarketplace`). | The Papote catalogue at `https://papotelabs.github.io/releases` (GitHub Pages), and any plugin source you add. |
| **Plugin update check** | On with **Updates** (on by default), whatever `remoteMarketplace` says: each enabled plugin source is checked at start and daily, as its settings in Settings › Marketplace › Advanced say. Off if you turn **Updates** off. | The same sources: the Papote catalogue and any plugin source you add. |
| **Outside MCP servers** | Only if you add a link to one. | The address you gave. Calls to it carry the arguments the agent passes. |
| **A plugin's own network grant** | Only for a plugin you added, and only to the hosts you granted it. | See below. |

The update check is a plain `GET` of a static file. Papote adds no identifier to it. As with any HTTPS request, the server sees your IP address. Papote does not run a service that logs these requests; GitHub hosts them, so it sees them and [GitHub's privacy statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement) applies to them.

### Plugins that reach the network

A plugin reaches only the hosts in its grant. The plugins in this repository ask for:

| Plugin | Host | Why |
|---|---|---|
| Claude | `status.claude.com` | Shows the service status. |
| Git | `github.com` | Pushes and fetches to GitHub remotes. |
| Monitor | `api.ipify.org` | Looks up your public IP, one request at start and then on its refresh interval. Turn it off with the setting **Show the public IP**. |
| Rust | `index.crates.io`, `static.crates.io` | The crates index and downloads. |

The other plugins in the repository declare no network grant. A program a plugin runs (such as `git`, `cargo` or `docker`) is not held to that list and can reach the network on its own.

The Browser plugin loads the pages an agent opens, which is what it is for.

## Where things are kept

Everything below is on your computer, unless you run Papote's server on another machine, in which case it is on that one.

On Windows a release build uses these folders. A development build uses a `dev` subfolder of the same ones. Other systems use the folders Tauri gives the app.

| What | Where |
|---|---|
| **Conversations, messages, cards, settings, Activity, budgets** | `papote.db` (SQLite) in the app data folder, `%APPDATA%\app.papote`. Before a database migration Papote copies it to `papote.db.before-v<N>.<time>.sqlite` beside it and keeps the last three. A conversation you delete stays in those copies until they are pruned. |
| **Secrets** | `secrets.json` in the app data folder. Values and names are encrypted with XChaCha20-Poly1305. The key is in the operating system's vault (Credential Manager on Windows), or wrapped by a master password you set. The file appears when you save the first secret. |
| **Papote's own switches** | `experimental.json`, `updates.json` and the plugin source list `plugins/sources.json`, in the app data folder. `updates.json` appears only once you change an update setting; until then the defaults apply. |
| **Plugins** | The installed plugins in `<app data>/plugins/` (with `installed.json`), their sources' state in `plugin-sources/`, packages being installed in `plugin-incoming/`, and working copies in `plugin-dev/`. |
| **Plugin data and cache** | `<app data>/plugin-data/<workspace>/<plugin id>/`, one folder per plugin per workspace. Compiled plugin code is in `<app data>/compiled/<plugin id>/`. |
| **Undo copies** | `<app data>/undo/<workspace>/<plugin id>/`: a copy of a file a plugin moved to the trash, so **Undo** works. It is removed when it expires, and the folder is cleared when Papote starts. |
| **Browser plugin** | `<app data>/browser/profile/`: the browser profile shared by your Browser tab and the agents' pages, with its cookies and sign-ins. Never your everyday browser's profile. Screenshots are in `<app data>/browser/screenshots/` and keep what the page showed. |
| **Claude Code provider** | `<app data>/claude-code/`: the folders Papote gives the `claude` program it starts (`home`, `mcp`, `tmp`). |
| **Program runs** | `<app data>/.papote-runs/`: a temporary home and temp folder for each program a plugin or Papote runs. Each is removed when its run ends; one left by a crash is removed at the next start. |
| **Window data** | `%LOCALAPPDATA%\app.papote\EBWebView`: the data of the WebView2 that draws Papote's window. |
| **Workspace files** | In the folder you chose for the workspace: `.papote/` holds the wiki, agent files, mockups and plugin settings files. These are ordinary files and go into git with your repository if you commit them. |
| **Log** | `papote.log` in `%LOCALAPPDATA%\app.papote\logs`. At 4 MiB at start it becomes `papote.old.log`, and one session writes at most 16 MiB. The token and the API key are never written to it. |

**Secrets.** A value is never written to settings, manifests, conversations, model history or logs, and the interface sees names, not values, until you press **Show**. Plugins use a secret by reference, or read it through a logged call. The Anthropic API key is the exception to the store: it comes from the `ANTHROPIC_API_KEY` environment variable, not from `secrets.json`. The OpenAI, Mistral and Mammouth keys come from their environment variable when it is set, else from the store. The OpenAI, Mistral and Mammouth plugins can read where their own provider's key was found (the variable, the store, or nowhere), never the key.

**Deleting.** Removing Papote's data folder (`%APPDATA%\app.papote`) and its local folder (`%LOCALAPPDATA%\app.papote`, with the log and the window data) removes what Papote itself stores. Files a plugin wrote inside your workspace folder are yours to delete.
