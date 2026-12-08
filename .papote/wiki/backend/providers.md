# Providers

Anthropic, **Claude Code** on the person's subscription, and a demo that only echoes. Most specific choice wins: **conversation › agent › workspace › default**; each conversation shows its model on a chip. An outside tool such as Claude Code is a provider of a different kind ([[Agent protocol]]).

- **Outside a workspace** (a conversation started from Home) the workspace step is skipped; the per-turn cap uses the defaults ([[App shell and workspace]]).
- An agent can call another on a different provider.
- A plugin's agent has no provider setting; its model is the agent file's `model`. Per-workspace default: Settings › Agents; per conversation: the header chip ([[Agent protocol]]).
- Keys live in the secret store ([[Secrets]]). **Open point:** the Anthropic provider does not read it today: the server takes `ANTHROPIC_API_KEY` from its environment (`provider_factory.rs`), see [[Claude Code provider#Selection and visibility]].

Mockup: [papote/generic#providers](../../../.papote/design/papote/generic/providers.html).

## The providers
Anthropic runs on Papote's own loop. Its reading of the API is bounded: a server-sent event still pending past **4 MiB** with no end fails the request (`papote-provider-anthropic/src/sse.rs`, `MAX_EVENT`), and an error response's body is read to **64 KiB** at most; a longer one is dropped and the request fails on its status alone, saying so (`network.rs`, `MAX_ERROR_BODY`). The event decoder accepts any line ending the SSE format allows, `\r\n`, `\n` or `\r`, in any mix (a proxy may rewrite them): two line ends in a row end an event. **Retries** (with a backoff): a response with status 500, 502, 503, 504 or 529; and a request that failed before it reached the API, which is a connection failure (a connect timeout included). A request that **timed out waiting for the answer is not sent again**: the API may be answering it, and a second request would be billed too. **A stream that fails midway still reports its usage:** the parser gives the usage it had read when the stream ends in an error, once, before the error (`Parser::salvage`, [[Backend design#Agent run]]), so the turn's caps and budget count it. **Claude Code** is the `claude` command run once per segment of a turn, on the person's Claude subscription and with no key of Papote's. The **demo** echoes and calls no model; the shell announces it (a strip above the composer, "Demo" beside the chip's dot).

**The order** is: `PAPOTE_PROVIDER` (`anthropic`, `claude-code` or `demo`) › the API key › **`claude` usable** (found, recent enough, signed in) › the demo. Every usable provider is offered in the chip, whichever is the default. How the choice is made, the models, the cost shown as an estimate, the subscription limit and the plan usage: [[Claude Code provider]].

**Claude Code and the budget.** Its cost is an **estimate at list price** (the plan covers the turn): the per-turn cap works on it ([[Providers#Per-turn cap]]); the estimate counts toward a monthly dollar budget like any cost, flagged "estimate". Its **subscription limit** is a `rate-limit` failure whose card counts down to the reset ([[Providers#When the provider asks to wait]]). **Compaction** is Claude Code's own ([[Providers#Context full]]).

## Settings › Providers & models: the provider list and Detect
A Settings page lists every LLM provider Papote can use, with a **Detect** button that looks for them (the `claude` command, API keys in the environment). The **Tiers** card sits under the list ([[Providers#Tiers]]).

### Place
| | |
|---|---|
| Category id, label | `providers`, **Providers & models** |
| URL | `/settings/providers[?ws=<ws>]` ([[URL format]]); `?ws` only picks the frame, as for `/settings/general` |
| Scope | **This computer**, for every workspace: the environment, the installed commands and the default are the person's, not a workspace's. Workspace-level choices stay on **Agents** and the chip |
| Icon | `brain` (Lucide, in `shell/src/ui/lib/Icon.tsx`) |
| Group, order | Papote group, between **This workspace** and **Agents** (`shell/src/state/settingsCategories.ts`, `shell/src/ui/settings/categories.ts`) |

### What the list shows
One row per provider, the default first, then the others in this order: Anthropic, Claude Code, then the detected-but-unsupported ones, the demo last.

```salt
{+
  Providers & models                       [ Detect ]
  "Last detected 14:02 · from the environment Papote started with"
  --
  (X) Claude Code  <b>default</b>          [available]
      claude 2.1.319 at C:\Users\…\claude.exe, signed in (claude.ai)
      Default, Opus, Sonnet, Haiku
  ( ) Anthropic API                        [not configured]
      ANTHROPIC_API_KEY is not set
  ( ) OpenAI                               [detected, not supported yet]
      OPENAI_API_KEY is set
  ( ) Ollama                               [detected, not supported yet]
      127.0.0.1:11434 answered · llama3.3:70b, qwen3-coder:30b
}
```

Make default and Automatic are buttons, not the radio buttons of the sketch; the rows carry the provider's dot, no logo.

Each row holds:
- **Name and kind** (API, outside agent, demo), the provider's dot ([[Claude Code provider]] for the dots).
- **A status**, one of three (a row that is not available also carries its `problem`, under Methods): **available** (Papote can run a turn on it now), **not configured** (Papote runs it but something is missing: no key, `claude` not found, not signed in, older than 2.1.319), **detected, not supported yet** (found, but Papote has no adapter for it: never selectable).
- **How it was found**, one line (`claude 2.1.319 at C:\…\claude.exe, signed in (claude.ai)`, `ANTHROPIC_API_KEY is set (not checked)`, `codex at <path> (not run)`). **A key is never shown, not even its last characters**: the page says only *set* or *not set*, and a blank value counts as not set. A key that is set is **not checked with the provider** (no request, no cost); a bad key still fails a turn with the `authentication` card.
- **Its models**: for an available provider, the chip's `ModelOption`s (`id`, `label`, `takesEffort`). For an unsupported one that has a list (Ollama), the names it reported, as plain text.
- **A "Default" mark** and a **Make default** button on an available row.

**Unsupported providers are listed only when detected**; a line under the list says "Not supported yet: any OpenAI-compatible URL, Ollama, Codex. They appear here when Detect finds them." The **demo** is listed (available) only when the sidecar offers it: when it is the default or in a debug build.

### What Detect checks
Run by the sidecar, one check per row, **in parallel**, each with its own timeout; none sends a request to the Internet and none runs a program except `claude`.

| Check | How | Result |
|---|---|---|
| **Claude Code** | `detect::detect`: `locate` (`PAPOTE_CLAUDE_PATH`, `claude.exe` on `PATH`, `~/.local/bin`; on Windows an npm `claude.cmd` is refused), then `claude --version` (at least 2.1.319), then `claude auth status` (JSON `loggedIn`), 5 s each, with the allowlisted environment (`crates/papote-provider-claude-code/src/detect.rs`) | path, version, signed-in method, or the reason (`not found`, `not signed in`, `older than 2.1.319`), also given as a typed `problem` (`ClaudeProblem`: `check-failed` when `--version` or `auth status` fails, times out or prints no version; `not-signed-in` when `auth status` answers but not signed in, a non-JSON answer included); available or not configured |
| **Anthropic** | `ANTHROPIC_API_KEY` set and not blank | set / not set; available or not configured |
| **OpenAI** | `OPENAI_API_KEY` set and not blank | detected, not supported yet (only when set) |
| **Ollama** | `GET http://127.0.0.1:11434/api/tags`, 1.5 s timeout, loopback only, body capped at 1 MiB, only the model names read | the names; detected, not supported yet (only when it answers) |
| **Codex** | `codex` located the way `claude` is, **not run** | the path; detected, not supported yet (only when found) |

Detect never writes anything outside the sidecar's memory and the saved default, never reads Claude Code's login (only `auth status`'s JSON), and never puts a key in a log line, an argument or a result.

### Which environment Detect reads
The sidecar's, which is the environment the **app was launched with** (the sidecar inherits it; `crates/papote-app/src/options.rs`). A key exported in a terminal after Papote started is not seen, and the page says so under the list: "Detect reads the environment Papote started with. If you set a key or install a command after that, start Papote again from the place where it is set." Two exceptions: `claude` installed in `~/.local/bin` is found at once (that folder is checked on every run), and signing in with `claude auth login` is seen at once (`auth status` runs each time). A changed `PATH`, a new variable and a new `PAPOTE_*` setting need a restart. The system's current environment (the Windows registry, a login shell) is not read: it would show a value the sidecar's own children would not have.

"The app was launched with" is true only for the local sidecar. With a remote server ([[Deployment]]) it is the environment **the server process was started with**, on the server's machine; a key set on the person's own computer changes nothing, and the restart is the server's. See [[Providers#No AI provider found dialog]] for how the dialog words this.

### What changes live
No restart of the sidecar, none of the app.

| After | Changes at once | Does not change |
|---|---|---|
| **Detect** | the provider set the engine offers (a provider found is added, one that is gone is dropped); the chip's options in conversations, Home and the New-conversation form; the demo strip; the page's list | a turn already running (it keeps the provider it started on); a conversation's own provider choice (a conversation on a provider that is gone fails its next turn with the usual `turn-failed` card) |
| **Make default** | the default of **new** conversations and of Home | existing conversations (they keep theirs) |

The shell reloads `conversation.choices` (`loadChoices()` in `shell/src/state/choices.ts`) after each method, so every chip is current; nothing is pushed. The engine's provider set is a replaceable handle (`ProviderSet`, an `RwLock` over an `Arc<Providers>`, replaced whole by Detect and `providers.setDefault`); a turn takes its provider once when it starts (`engine/drive.rs`).

**Who decides.** The sidecar owns detection and the choice. The app passes `--provider` only when `PAPOTE_PROVIDER` names a provider (the force), and refuses a bad `PAPOTE_PROVIDER` before anything starts. The server keeps `--provider`, `--provider-reason` and `--claude-path` for tests and dev. The default is chosen at the sidecar's start (boot step "the providers") and after each Detect:

1. `--provider` or `PAPOTE_PROVIDER` (a force, with no availability check);
2. **the person's saved default**, if that provider is available now;
3. `ANTHROPIC_API_KEY`, then a usable `claude`, then the demo.

A saved default that is no longer available is not erased: the list says "Your default, Anthropic, is not available now; Claude Code is used" and it applies again when the provider returns. **A default is made before it is saved:** `providers.setDefault` builds the providers for the new choice first and writes the saved default only once that worked, so a default that cannot be made is neither saved nor applied (`-32603`). The same goes at the start: a saved default that cannot be made does not stop the server; the automatic choice stands in, the failure is logged, and the saved default is kept. **A force wins over the page**: with `PAPOTE_PROVIDER` set the **Make default** buttons are disabled with "Set by PAPOTE_PROVIDER; unset it and start Papote again to choose here". **Automatic** clears the saved default. The saved default is the person's own, **per computer, in SQLite** (table `provider_default`, one row; `crates/papote-store-sqlite/src/provider_default.rs`), never in a workspace file ([[Providers#Per-turn cap]] gives the reason).

### Methods (`crates/papote-server/src/provider_methods.rs`, ts-rs types in `bindings/`)
| Method | Params | Result | Errors |
|---|---|---|---|
| `providers.list` | none | `ProvidersView`: the last detection's rows, made at the sidecar's start or by the last Detect. Runs nothing | none |
| `providers.detect` | none | `ProvidersView`, after the checks and the replacement of the engine's set. A Detect already running is joined, not started twice. Bounded by the slowest check (10 s with two 5 s `claude` runs) | `-32603` when a provider cannot be made; a check that fails is a row, not an error |
| `providers.setDefault` | `{ provider: string \| null }` (`null`: automatic) | `ProvidersView` | `-32602`: an id that is unknown or not `available`, or a force by `PAPOTE_PROVIDER` or `--provider` is in effect (the message says which); `-32603` when the providers for that default cannot be made (nothing is saved) or the saved default cannot be read or written |

```text
ProvidersView   { providers: ProviderStatus[], detectedAt: Timestamp | null, forcedBy: ForcedBy | null, savedDefault: string | null }
ForcedBy        "PAPOTE_PROVIDER" | "--provider"
ProvidersSetDefaultParams { provider: string | null }
ProviderStatus  { id, label, kind: ProviderKind, state: ProviderState, detail: string,
                  models: ModelOption[], detectedModels: string[],
                  isDefault: boolean, defaultReason: string | null, problem: ProviderProblem | null }
ProviderState   "available" | "not-configured" | "not-supported-yet"
ProviderProblem "not-found" | "too-old" | "not-signed-in" | "check-failed" | "no-key"
```
`ProviderKind` and `ModelOption` are in `bindings/ProviderKind.ts` and `ModelOption.ts`. `detectedAt` is null until the first detection ends. `detail` is the one line, never a key. `defaultReason` is `ProviderOption.reason` (why it is the default). **`problem`** (built 2026-12-04) says why a row is not usable, so the shell does not parse `detail`; it is null when the row is available and on the demo and not-supported-yet rows:

| `problem` | When |
|---|---|
| `not-found` | `claude` was not located |
| `too-old` | `claude --version` is older than 2.1.319 |
| `not-signed-in` | `claude auth status` answered but not signed in, including an answer that is not JSON |
| `check-failed` | `claude --version` failed, timed out or printed no version, or `auth status` could not run |
| `no-key` | `ANTHROPIC_API_KEY` is not set or blank; also on a row forced by `PAPOTE_PROVIDER` or `--provider` but unusable |

### No AI provider found dialog
A modal dialog that tells a person who has set nothing up that Papote is running the demo, and how to change that. **Approved 2026-12-04; built in the shell (`shell/src/ui/…`) at the same time as this page, so check the code before relying on a detail.** Mockups: [no-provider](../../../.papote/design/papote/generic/no-provider.html) (first shown), [no-provider-detecting](../../../.papote/design/papote/generic/no-provider-detecting.html), [no-provider-again](../../../.papote/design/papote/generic/no-provider-again.html) (still nothing), [no-provider-ready](../../../.papote/design/papote/generic/no-provider-ready.html) (a provider found).

**When.** After the boot, on **every boot** where no usable provider is detected, read from `providers.list`: the default is the demo, it is **not forced** (`forcedBy` is null, so never with `PAPOTE_PROVIDER=demo` or `--provider demo`), and neither Anthropic nor Claude Code is `available`. It is not remembered between boots: there is no "don't show again".

**Content.**

| Part | Text and source |
|---|---|
| Title | "No AI provider found" |
| Lead | Papote needs a provider to run its agents; until one is set up it runs the **demo**, which calls no model and only echoes |
| One row per provider | **Claude Code** (marked "easiest", "on your Claude subscription") and **Anthropic API** ("pay as you go, with an API key"): the provider's dot, the state badge, the `detail` line from `providers.list`, a how-to line that follows the row's `problem` (below) and **Setup guide ↗** |
| How-to line | By `problem`: `not-found`, install `claude` (no key needed on the subscription); `too-old`, "Update it with `claude update`"; `not-signed-in`, sign in with `claude auth login`; `check-failed`, check that `claude --version` works; `no-key` (Anthropic API), create a key in the Claude Console and set `ANTHROPIC_API_KEY`, then start Papote again. Each has a remote wording, below |
| Setup guides | Claude Code: `https://docs.claude.com/en/docs/claude-code/setup`; Anthropic API: `https://docs.claude.com/en/api/getting-started`. Both open in the system browser |
| Status line | "Checked at <time>, when Papote started." (`detectedAt`) |
| Environment note | Which changes need a restart, as in [[Providers#Which environment Detect reads]]: a key or a changed `PATH` only after Papote is started again from where they are set; `claude` in `~/.local/bin` and `claude auth login` are seen by Detect again at once |

**Actions.**

| Action | Does |
|---|---|
| **Detect again** (primary) | `providers.detect`, then `loadChoices()` ([[Providers#What changes live]]). While it runs the button reads "Detecting…" and keeps the focus, the rows keep the last result dimmed, and the status line says it is looking. Still nothing found: the rows show the new result and the status line gives the time of the check ("Checked again at 14:07: still no provider Papote can use."). A provider found: the title becomes "<Provider> is ready", the dialog says new conversations start on it, and it waits for **Start**. **It never closes on its own** |
| **Start** (only when ready) | Closes the dialog; Home already shows the new provider on its chip and the demo strip is gone |
| **Continue with the demo**, or Escape | Closes it for this session; the demo strip stays ([[Providers#Code]]). It comes back on the next boot if nothing is found |
| **Settings › Providers & models** (link) | Goes to `/settings/providers` ([[Providers#Place]]) |

**Accessibility.** `role="dialog"` with `aria-modal="true"`, titled and described by the title and lead; the rest of the window is inert while it is open. Focus starts on **Detect again** (on **Start** once a provider is ready, and back on **Detect again** after a check that found nothing). The status line is `role="status"` with `aria-live="polite"`, and the dialog is `aria-busy` while Detect runs. The **Setup guide** links say they open in the browser.

**When the server runs on another machine.** Detection is the server's: `providers.list` and `providers.detect` run in the server, with its environment and its `PATH`, and a remote backend ([[Deployment]]) is a machine the shell never assumes to be its own. So the dialog's state is always the server's, never the computer the person is sitting at. Its wording changes when the shell counts the server as remote, which it does unless the server is the Tauri sidecar or a loopback address; the text then names the server's host: hello's `host` ([[Backend design]]), with the connection address as the fallback when it is null. The how-to lines keep the `problem` they follow, reworded: install `claude` and sign in **on the server's machine**, to set `ANTHROPIC_API_KEY` **in the server's environment** and restart **the server** (not the app), and the status line reads "Checked at …, when the server started". The **Setup guide** links still open in the browser on the person's side. The exact strings are the `np.*` entries in `shell/src/state/providerStrings.ts`; check them there.

### Code
- **Core, pure** (`crates/papote-core/src/provider_list/`): `Detection` (with `ClaudeCheck`: path, version, sign-in method and `problem: Option<ClaudeProblem>` apart, and its one `line()`), `problem.rs` (`ProviderProblem`, the wire enum, and `ClaudeProblem`, the typed reason whose `Display` keeps the old words, so `detail` is unchanged), `decide` (force › saved default if available › `ANTHROPIC_API_KEY` › usable `claude` › demo), `view` (the rows and their order), the wire types, and the trait `ProviderDefaultStore`. `provider_pick.rs` holds `Picked` (the three runnable ids) and `PAPOTE_PROVIDER`'s parsing, shared by the app and the server. `providers.rs` holds `ProviderSet`.
- **Server** (`crates/papote-server/src/`): `provider_admin.rs` (`ProviderAdmin`: the first detection, `list`, `detect`, `set_default`; the `Detector` and `ProviderFactory` traits), `provider_detect.rs` (`EnvDetector`: the five checks in parallel; Ollama through `reqwest` with no proxy), `provider_factory.rs` (`RealFactory`: reuses the Anthropic client and the Claude Code provider, so its tool endpoint and slots survive a Detect that finds the same `claude`), `provider_methods.rs`.
- **Claude Code's check** (`crates/papote-provider-claude-code/src/detect.rs`) sets `ClaudeCheck.problem`; the core maps it to `ProviderStatus.problem`.
- **Claude Code's own words**: a turn on a `claude` not found says "…then press Detect in Settings › Providers & models" (`papote-provider-claude-code/src/segment.rs`); the demo strip says the same.
- **Shell state** (`shell/src/state/providers.ts`): `createProvidersPage(deps)` holds the page's store (`status`, `error`, `view`, `busy` = Detect or a change of default, `actionError`) and its three calls; one action at a time, and a late answer never overwrites a newer one (a ticket per call). After Detect or `providers.setDefault` it calls `loadChoices()`. The readings: `stateLabel`, `kindLabel`, `modelNames`/`modelsText`, `reasonLine` (left out when it only repeats `detail`), `offersMakeDefault`, `offersAutomatic`, `choiceLine`, `forcedLine`, `unavailableDefaultLine`, `detectedLine`. The methods are typed in `shell/src/api/rpc.ts`.
- **Shell page** (`shell/src/ui/settings/Providers.tsx`, a row in `ProviderRow.tsx`, looks `PV_*` in `ui/settings/look.ts`): head with a **this computer** badge; the **Providers** card with **Detect** (busy: "Detecting…" and a spinner in the status line) and "Last detected <time> · from the environment Papote started with" (`role="status"`; `<time>` is the clock for today, the weekday and clock within the last six days, else the date, with the year when it is not this one: `formatPast` in `shell/src/state/outside.ts`); the default for new conversations in a box, with **Automatic** while a default is saved; under it the force line and the unavailable-default line; then one `<li>` per provider (dot, name, kind, a state badge, **Default** and "your choice", `detail`, Models, the reason) with **Make default** (accessible name "Make default: <provider>"), disabled while forced or while an action runs; then the environment note and the "Not supported yet" line. Loading, the list's error with **Try again**, an empty list and a failed action (in place, the list kept) each have their line. The list is asked again on each reconnection; a reload keeps the list shown (and **Detect** usable), and a reload that fails keeps it too, so only the first list shows "Loading" or its error. A list answer that is older than the action's view that came after it is dropped, and an action that fails drops nothing. Words in `shell/src/state/providerStrings.ts`.
- **Demo strip** (`ui/dock/ProviderNotes.tsx`): "…or set `ANTHROPIC_API_KEY`, then press [Detect in Settings › Providers & models]", linking to `/settings/providers`. It looks only at whether the demo is the default, so it still gives the install advice when the person chose the demo with Claude Code available. When nothing is usable at the boot, the strip stays after **Continue with the demo** closes the dialog ([[Providers#No AI provider found dialog]]).
- **Dev**: `shell/scripts/papote-dev.mjs --provider auto` passes no `--provider`, so the dev server detects and chooses as the app does and Make default can be tried (the default `demo` is a force).
- **Tests**: `shell/test/providers.test.ts`; the ignored `provider_detect::tests::what_detect_finds_here` runs the checks on the local computer.

## Tiers
An agent file names a **tier** (`fast`, `balanced`, `best`) or an exact `provider/model` ([[Agent protocol]]). **Settings › Providers & models** maps tiers to models per provider (`shell/src/ui/settings/Tiers.tsx`, `shell/src/state/tiers.ts`); an unmapped tier is flagged there.

**An unmapped tier** uses the **nearest mapped one**, the one above tried before the one below:

| Asked | Tries, in order |
|---|---|
| `fast` | `balanced`, `best` |
| `best` | `balanced`, `fast` |
| `balanced` | `best`, `fast` |

A **notice line in the conversation** names the model that ran: a status-less `notification` card titled `<agent> ran on <model>`. A `turn-failed` card (reason `no-tier-mapped`) appears **only when no tier is mapped at all** on that provider ([[Core tools and cards]]).

Logic in `crates/papote-core/src/tiers.rs`. **Only the person's choices are stored** (SQLite table `tier_models`); Papote's defaults are computed each time from the provider's model list: per tier, the newest model whose id contains `haiku` (fast), `sonnet` (balanced) or `opus` (best) as a word, newest by the version numbers in the id, an 8-digit date breaking ties. A saved model no longer offered falls back to the default but stays saved.

| Provider | fast | balanced | best |
|---|---|---|---|
| Claude Code | haiku | sonnet | opus |
| Anthropic API | unmapped (no Haiku in its list) | `claude-sonnet-5-5` | `claude-opus-5-5` |
| Ollama, OpenAI-compatible, demo | unmapped | unmapped | unmapped |

The defaults follow each provider's list.

- **Methods:** `providers.tiers` → `TiersView`; `providers.setTier { provider, tier, model | null }` (`null` = back to the default; a tier cannot be made unmapped where a default exists). No topic.
- **Resolution:** the agent file's tier is applied after the Settings default, on the provider the other steps leave, and never overrides a model the Settings default names. A new conversation naming another provider but no model gets that provider's mapped tier ([[Agent protocol]]).
- `settings.agents` rows carry `tier: { asked, provider, used }`.

Order: header chip › Settings › Agents default ([papote/generic#settings-agents](../../../.papote/design/papote/generic/settings-agents.html)) › agent file `model`.

## When the budget is reached
The running call or tool finishes, then the turn pauses (⏸). A card offers: raise the budget, continue once, switch model.

## Per-turn cap
Besides the monthly budget, two settings per workspace bound one turn, so a runaway loop stops early ([[Threat model]]):

| Setting | Counts | Default |
|---|---|---|
| **Max steps per turn** | one step = one model call | 100 |
| **Max cost per turn** | the turn's cost, nested `call_agent` runs included ([[Agent protocol]]) | $5 |

**Stored in SQLite:** the person's own, on this machine, never in workspace files in git, so a cloned repository cannot raise its own cap ([[Threat model]]). They live in the workspace record in SQLite and change through `settings.set` (`maxStepsPerTurn` at least 1, `maxCostPerTurn` above 0; [[Backend design]]).

Both are editable in **Settings › This workspace** ([papote/generic#settings-workspace](../../../.papote/design/papote/generic/settings-workspace.html)). When either is reached, the running call or tool finishes and the turn pauses (⏸) on the `budget-paused` card with `scope: "turn"` and `cap: "steps"` or `"cost"`. **Continue once** allows another round of the same size; **Stop** ends the turn, card `expired` ([[Core tools and cards]]).

### Settings › This workspace
Route `/settings` or `/settings/this-workspace` ([[URL format]]). It edits **max steps per turn** and **max cost per turn** through `settings.set`, with a **Save** button and validation: steps a whole number ≥ 1, cost above 0.
- **Activity** card (`shell/src/ui/settings/ActivityRetention.tsx`, id `activity-retention`, which the Activity pane links to), between the cap and the Folder card, with **Keep Activity for (days)** and **Most Activity entries** and its own **Save**, checked in the form (whole numbers in the server's ranges, an error under the field) and sending one `settings.set` with what changed. `WorkspaceSettings.activityKeepDays` (default 30, a whole number 1 to 3650) and `activityMaxEntries` (default 10,000, a whole number 1000 to 1,000,000), changed with `settings.set` (`settings.activityKeepDays`, `settings.activityMaxEntries`; out of range `-32602`, nothing saved); a change prunes the workspace's log at once.
- The status bar's turn-cap item links to the page, and the top-bar gear is shown pressed.
- **Folder** card (`shell/src/ui/settings/WorkspaceFolder.tsx`): the workspace's optional absolute folder, which `${workspace}` resolves to, with **Save** and **Clear** sending one `settings.set` (`settings.folder`; the server refuses a path that is not absolute or not an existing folder with `-32602`). Plugin warnings link to it as `#workspace-folder` ([[Plugin sandbox]]).
- **Commands** card (`shell/src/ui/settings/CoreGrant.tsx`, id `core-grant`): the core's own grant (the command tool's programs and hosts), each removable, with a field to add each ([[Core tools and cards]]).
- The collapsed **Advanced** section is a component that renders nothing when empty.
- **Avatar**: the workspace's own face, a tangram figure in a colouring, a figure of the person's own (`kind: "custom"`, seven pieces at multiples of 45° in the 13×13 frame) or an image the shell downscales to 256×256, sent as `settings.set` (`settings.avatar`, `null` back to the face derived from the slug) and read from `Workspace.avatar` in the snapshot.

## When the provider asks to wait
Applied after a `rate-limit` failure ([[Core tools and cards]]): the card counts down to the reset and **Retry** is enabled at zero.

## Context full
The card offers **Compact and retry** or **Switch model**. Compaction is automatic near the limit: [[Agent protocol]]. **On Claude Code** Papote does not compact (the outside agent compacts its own context), so **Compact and retry** is not offered there ([[Claude Code provider]]).
