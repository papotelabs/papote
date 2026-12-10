# Claude Code provider

Claude Code (the `claude` command) as a Papote provider: the person chats on their **Claude subscription**, with no API key. Papote starts one `claude -p` process per segment of a turn, gives it only Papote's own tools over a loopback MCP endpoint, and turns its `stream-json` output into the same messages any provider produces. Code: the crate `crates/papote-provider-claude-code/` and the engine's `outside*` modules in `crates/papote-core`.

Written against `claude` **2.1.319** on Windows. A fact marked **unconfirmed** was not checked in a run; it is listed under [[Claude Code provider#What was checked]].

## Why it is not one more provider
Papote's `Provider` port is **one model call**: the Engine builds a request, streams the answer, runs the tool calls itself and calls again ([[Backend design]], `crates/papote-core/src/provider.rs`, `engine/drive.rs`). Claude Code runs **the whole loop**: model calls, tool calls and its own context. So it is an **outside agent** ([[Agent protocol]]), a provider that is handed a whole turn.

| Stays Papote's | Belongs to Claude Code |
|---|---|
| The history of messages, tool calls and results, saved after each one, in the same shape as for any provider | Its own copy of the history, in its session, and the context window |
| Every tool: the core's, the command tool, the plugins' | The model calls, their retries and streaming |
| Cards, grants, `permission-refused`, the confirmation gate, Activity | Compaction of its own context |
| The per-turn cap, Stop, Resume, the budget | Prompt caching |
| The instructions (the four layers) | — |

What the shell and the cards see does not change: an assistant message with text and tool-call blocks, then a tool message with the results, per step.

```mermaid
sequenceDiagram
    box rgba(100,150,240,0.15) App shell
        participant S as Shell
    end
    box rgba(90,190,120,0.15) Papote sidecar
        participant E as Engine
        participant A as Claude Code adapter
        participant M as MCP endpoint (loopback)
    end
    box rgba(150,150,150,0.15) Outside
        participant C as claude -p
    end
    S->>E: conversation.send
    E->>A: run the turn (prompt, tools, caps, session)
    A->>C: start (stdin: the prompt)
    C-->>A: stream-json: init, text deltas, tool_use
    A-->>E: normalized events
    E-->>S: append patches
    C->>M: tools/call (mcp__papote__files__read, toolUseId)
    M->>E: run it as any tool call
    E-->>M: result
    M-->>C: result text
    C-->>A: result (end of the segment)
    A-->>E: done, usage
```

## Selection and visibility
The id is `claude-code`, label "Claude Code". The sidecar chooses the default provider (`crates/papote-server/src/provider_detect.rs`, `provider_admin.rs`, `provider_factory.rs`; the pure order is `papote_core::provider_pick::pick`). The app passes `--provider` only to forward a `PAPOTE_PROVIDER` force (`crates/papote-app/src/options.rs`). `--provider-reason` and `--claude-path` are still parsed by `crates/papote-server/src/config.rs`, but only tests use them.

| # | Condition | Default provider | Logged reason |
|---|---|---|---|
| 1 | `PAPOTE_PROVIDER` is `anthropic`, `claude-code` or `demo` | that one, with no check of availability: a turn fails with a card that says why | `PAPOTE_PROVIDER=…` |
| 2 | `ANTHROPIC_API_KEY` set, not blank | `anthropic` | `ANTHROPIC_API_KEY is set` |
| 3 | Claude Code usable (below) | `claude-code` | `claude <version> at <path>, signed in (<authMethod>)` |
| 4 | none of the above | `demo` | `no ANTHROPIC_API_KEY and no usable claude (<not found \| not signed in>)` |

**Open point (where the Anthropic key lives):** the server reads the key from its own environment, `ANTHROPIC_API_KEY` (`provider_factory.rs`), once for the life of the sidecar; it does not read the secret store, though the wiki says keys live there ([[Providers]], [[Secrets]]). Which of the two is right is the person's decision.

Another value of `PAPOTE_PROVIDER` is the error `BadProvider`; the app refuses it at setup and quits. The sidecar **offers** `claude-code` whenever it finds `claude`, whichever provider is the default, as it offers Anthropic when the key is set and the demo in a debug build ([[Providers]]). **Detect** on Settings › Providers & models re-runs the detection live and replaces the engine's provider set, with no restart ([[Providers]]). A `claude` installed outside `PATH` and `~/.local/bin`, or a `PATH` changed after launch, is not seen without a restart.

**Usable** means (`detect::choose`, each command with a 5 s timeout, the allowlisted environment):
1. `claude` found: on Windows `claude.exe` on `PATH`, then `%USERPROFILE%\.local\bin\claude.exe`; elsewhere `claude` on `PATH`, then `~/.local/bin/claude` (**unconfirmed** off Windows). **On Windows only an `.exe` is accepted**: an npm `claude.cmd` shim is refused, because a batch file cannot be started safely with arbitrary arguments. `PAPOTE_CLAUDE_PATH` overrides the lookup. The rule holds for a path given by hand as well (`--claude-path`): a `given` path that is not an `.exe` is refused on Windows without being run (`check-failed`).
2. `claude --version` runs and is at least 2.1.319.
3. `claude auth status` prints JSON with `"loggedIn": true` (`{"loggedIn": true, "authMethod": "claude.ai", "subscriptionType": "max", …}`). The JSON is read, not the exit code.

The login lives in Claude Code's own store; Papote never reads it ([[Secrets]]).

### Models and effort
| Papote model id | `--model` | Note |
|---|---|---|
| `default` | none: Claude Code picks the plan's default model | the model that ran is named on a notice line (below) |
| `opus`, `sonnet`, `haiku` | the alias | latest of each; `claude` resolves it |
| any other `claude-…` id | as given | for an agent file's exact `provider/model` |

Tiers map to `haiku`, `sonnet`, `opus` ([[Providers]], [[Agent protocol]]). Each of the three models takes an effort, passed as `--effort` (`crates/papote-provider-claude-code/src/lib.rs`). Claude Code also has `xhigh`, which Papote does not offer.

### What the person sees
Shell code: `shell/src/state/outside.ts`, `state/providerStrings.ts`, `ui/dock/ProviderNotes.tsx` (`DemoStrip`, `RunLines`, `CostEstimate`, `PlanLine`), used by the chip, the agent panel, the conversation, the composer, the New-conversation form, the list, Home and the `turn-failed` card. Tests: `shell/test/outside.test.ts`.

- **The kind** comes from `ProviderOption.kind` (`api`, `outside-agent`, `demo`); `ProviderOption.reason` is the default's logged reason. Until the options load, the kind is guessed from the id, so the demo is never drawn as real. The default is the option with a `reason`, else the first.
- **The demo strip** (`[data-notice="demo"]`, `role="note"`), above the composer of a demo conversation, above Home's prompt and in the New-conversation form: "Demo provider: no model is called, it only echoes your message. Why: <reason>. To connect one, install Claude Code and run `claude auth login`, or set `ANTHROPIC_API_KEY`, then press Detect in Settings › Providers & models" (a link to `/settings/providers`). When the demo is not the default, it reads "Choose another provider in the agent chip to have a model answer." The chip writes "Demo" beside the dot (`[data-chip="demo"]`).
- **The model and notice lines** (`[data-run-lines]`), a strip under the conversation's head: "Claude Code ran claude-haiku-5-5" while `outsideSession.model` is set and the conversation still runs on that provider. The turn's `notice` (a retry, paid extra usage, a replaced session) shows beside it, in a live region.
- **"est."** (`<abbr data-cost="estimate">`, "An estimate at list price: the plan covers this provider's turns.") after the cost in the head and the list rows, when the conversation runs on an outside agent or has an `outsideSession`.
- **The plan line** (`[data-pp="plan"]`) in the chip's panel: "Plan: 5-hour window 15%, resets Thu 12:10 AM · 7-day 18%, resets Tue 05:00 PM", then "paid extra usage in use" when `usingOverage`. A `rejected` status puts "limit reached until <time>" first. A window whose reset has passed reads "5-hour window reset since the last report"; before any report, "No usage reported yet: it shows after a turn." Times go through `Intl`. Home's chip and the New-conversation form have no plan line.
- **The rate-limit countdown** (`turn-failed` `rate-limit`, every provider) reads in its two largest units (`4 hr 12 min`); a wait over an hour also names its end ("Claude Code asks to wait until 6:30 PM (4 hr 12 min)"). The `authentication` reason reads "the provider refused the key or the sign-in".
- **The dot**: `claude-code` has its own (`p-claude-code`, a darker coral than Anthropic's).
- **The next-message chip** (`NextMessage.tsx`): see `prompt_suggestion` below.

## The process
**One `claude` process per segment** (a *segment* is one run of the process: from the person's message, or from a resume, to the next end; [[Claude Code provider#Lifecycle]]). It is started through `papote-process` like every spawn: `Spec` with `env_clear`, stdin, stdout and stderr piped, the tree killed on drop. The adapter crate depends on `papote-core` and `papote-process`; `papote-server` depends on it.

**On Windows**, a spec carrying a memory limit (every `claude` segment: `Spec::memory_limit`, from `claudeMaxMemoryMb`, [[Claude Code provider#Limits (workspace settings)]]) is started through `papote-process`'s own spawn path, in a Job object with `JOB_OBJECT_LIMIT_JOB_MEMORY`, not through `process_wrap`, which keeps its Job object private so no limit can be set on it. `process_wrap` still serves spawns with no limit, since only it starts `.cmd` launchers (a batch file under a memory limit is refused).

**Who owns it is recorded** (**built 2026-12-08**): each segment's `claude` (`running.rs`) and the compaction's (`compact_run.rs`) is registered in the core's process-owners registry under its conversation, as owner `conversation` or `compaction`, and the row goes when the process is dropped or ends. The Monitor plugin reads it to name the process ([[Backend design#Crates]], [[Monitor plugin#Who owns a process]]).

```text
claude -p
  --output-format stream-json --verbose --include-partial-messages
  --setting-sources "" --strict-mcp-config --disable-slash-commands
  --mcp-config <app data>/claude-code/mcp/<run id>.json
  --tools "" --allowedTools mcp__papote
  --permission-mode dontAsk --permission-prompts none
  --system-prompt <instructions> --system-prompt-snapshot off
  --model <alias>            # omitted for "default"
  --effort <level>           # omitted when none
  --max-budget-usd <what the turn's cost allowance still has>
  --session-id <uuid>        # first segment of a conversation
  --resume <uuid>            # every later one
```

| Flag | Why |
|---|---|
| `-p`, `--output-format stream-json --verbose` | non-interactive; one JSON event per line. `--verbose` is required with `stream-json` |
| `--include-partial-messages` | token deltas, for Papote's `append` patches |
| `--setting-sources ""` | **no `settings.json`, hooks, plugins or `CLAUDE.md` of the user or of the folder.** With the default, a `.claude/settings.json` hook of a cloned repository ran in `-p` mode with no prompt; with `""` it did not |
| `--strict-mcp-config` | only Papote's MCP server, not the folder's `.mcp.json`. It stays so with MCP links: an outside server's tools are served by Papote under `mcp__papote__<link>__<tool>`, and the server is never handed to `claude` ([[External MCP servers]]) |
| `--disable-slash-commands` | meant to make a message starting `/` plain text. It does not: `claude` answers "/clear isn't available in this environment." and calls no model, so the prompt gets a newline first when it starts with `/` |
| `--tools ""` | **every built-in tool off** ([[Claude Code provider#Tools]]); `init.tools` then lists only the MCP tools |
| `--allowedTools mcp__papote` | pre-approves every tool of Papote's server; Papote's own gates decide |
| `--permission-mode dontAsk --permission-prompts none` | anything that would ask is denied, nobody answers a prompt; Papote's tools run and `permission_denials` stays empty |
| `--system-prompt` | Papote's four layers are the only instructions ([[Agent protocol]]); the engine adds a note on the `mcp__papote__` prefix after layer 4. Instructions over 24,000 characters go in `--system-prompt-file <app data>/claude-code/mcp/<run>.prompt.txt` (the flag exists though `--help` does not list it) |
| `--system-prompt-snapshot off` | by default Claude Code records the prompt once per conversation and reuses it on every resume, ignoring a changed one; Papote rebuilds its instructions each turn |
| `--model`, `--effort` | the conversation's choice |
| `--max-budget-usd` | a backstop for the cost cap, with six decimals ([[Claude Code provider#The per-turn cap]]) |
| `--session-id`, `--resume` | the conversation's session ([[Claude Code provider#Session]]) |

Not used: `--bare` (it never reads the subscription login), `--safe-mode` (it also drops the `--mcp-config` server), `--dangerously-skip-permissions`, `--no-session-persistence` (it would forbid `--resume`). A long-lived process per conversation is not used either: a process per segment keeps Stop, restart and card waits simple.

**The prompt goes on stdin** and stdin is then closed (Claude Code caps it at 10 MB; with nothing on stdin it waits 3 s and warns). Never in an argument: process lists show arguments ([[Backend design]]). The `--system-prompt` is an argument by Claude Code's design (instructions, no secret).

**Images.** `SegmentRequest.images` holds the **new** message's images only (a resumed session already holds the earlier ones). With none, the prompt is plain text. With some, `--input-format stream-json` is added and **one** user line is written (`input.rs`): text first, then each image as a base64 block (the text block is left out when the message is images alone, since the API refuses an empty one), then stdin is closed. The process still ends with the segment. Engine side: [[Conversations and agents]]. A **corrupt image** does not make the model answer "The image failed to load": the CLI emits a synthetic `API Error: an image in the conversation could not be processed and was removed` and carries on without it. Papote fails the turn on that message (`parse.rs`). Verified on the real CLI with a new and a resumed session, a 5 MiB image and Stop (`tests/live_images.rs`).

### What the prompt holds
- **A new session:** a transcript of the earlier messages (40,000 characters, newest kept; a tool call and a result one line each, lines cut at 2,000), then the text. This also covers a person who switched to Claude Code midway. The other way needs nothing: Papote's history is whole, and Claude Code's reasoning blocks are left out of the next provider's request.
- **A resumed session:** a **resume note** when the last answer asked for tools. It lists **every** call of that answer with its recorded result (`result: …` or `error: …`, cut at 20,000) or `no result`, since Papote does not record which results reached the session. Then the notes of `permission-refused` answers (they are read first and dropped only once the agent has started, so an agent start that fails or is stopped keeps them for the next try), then the person's text if the agent has not had it, else "[Papote] The turn goes on from where it stopped: continue the task."
- Messages after `synced` that other turns produced (run on another provider meanwhile) go before the prompt as a transcript.

The texts are the engine's own: `stopped by the person`, `interrupted, may have partly run` ([[Agent protocol]]), the answer of a card ([[Core tools and cards]]).

Code: `crates/papote-core/src/outside.rs` (the port), `engine/outside.rs` (the segment loop), `engine/outside_calls.rs` (calls and session), `engine/outside_prompt.rs` (resume note, transcript).

### Session
- A Papote conversation maps to **one Claude Code session**, a UUID Papote chooses (`--session-id`) and saves on the conversation header **before** the process starts, so a crash cannot lose the link. Later segments `--resume` it. `system/init.session_id` is that UUID.
- The header is `Conversation.outsideSession?: { provider, sessionId, model, synced, plan, notice }` (JSON in the row; kept when the conversation moves to another provider). `model` is the model that ran last. `synced` is the last message the session saw. `plan` is `PlanUsage { status, limitType, resetsAt, fiveHour, sevenDay, usingOverage }`, windows `{ utilization (0 to 1), resetsAt (Unix s) }`. `notice` is the turn's last notice, cleared when a segment starts.
- Claude Code writes the transcript under its own folder (`~/.claude/projects/…`, or `CLAUDE_CONFIG_DIR`): see [[Claude Code provider#What it cannot honour]].
- **A missing session** (the person purged Claude Code's data) makes `--resume` fail with `error_during_execution`. Papote (`SessionLost` before any step) drops the session and starts a new one with the transcript, once, with the notice "Claude Code no longer had this conversation; it was continued from Papote's record". A second loss fails `other`.
- A change of **model or effort** between turns is passed on the next `--resume`.
- `--resume` accepts a session whose last assistant message has a `tool_use` with no `tool_result` (after a kill, a Stop or a cap pause); with the resume note the model uses the result the note gives and does not call again.

### Working folder
`cwd` is the conversation's working folder, else the workspace's folder (the engine's `working_folder`, `crates/papote-core/src/engine/command.rs`). A conversation **outside a workspace** gets `<app data>/claude-code/home/`, never the person's home folder. With the built-in tools off the folder only names the session's project; the model touches no file through it.

### Environment
`env_clear` (on Windows it already keeps `SystemRoot`, `SystemDrive` and `windir`), then an **allowlist** copied from the sidecar's environment: `PATH`, `SystemRoot`, `windir`, `ComSpec`, `PATHEXT`, `TEMP`, `TMP`, `HOME`, `HOMEDRIVE`, `HOMEPATH`, `USERPROFILE`, `APPDATA`, `LOCALAPPDATA`, `ProgramData`, `CLAUDE_CONFIG_DIR`, the proxy and certificate variables (`HTTPS_PROXY`, `HTTP_PROXY`, `NO_PROXY`, their lower-case forms, `SSL_CERT_FILE`, `NODE_EXTRA_CA_CERTS`), `LANG`, `LC_*`. Then set:

| Variable | Value | Why |
|---|---|---|
| `PAPOTE_MCP_CREDENTIAL` | the segment's credential | the MCP config refers to it; not in an argument nor in the file |
| `CLAUDE_CODE_DISABLE_CLAUDE_MDS` | `1` | no `CLAUDE.md` memory, a second line behind `--setting-sources` |
| `CLAUDE_CODE_DISABLE_AUTO_MEMORY` | `1` | Claude Code writes no memory files |
| `CLAUDE_CODE_DISABLE_BACKGROUND_TASKS` | `1` | no background work that would keep `-p` alive after the answer |
| `CLAUDE_CODE_TMPDIR` | `<data dir>/claude-code/tmp/<conversation id>` | Claude Code's scratch files, mainly its copy of each image, live in Papote's data folder (below) |

Never passed: **`ANTHROPIC_API_KEY`** (in `-p` mode a set key replaces the subscription), `ANTHROPIC_AUTH_TOKEN`, `ANTHROPIC_BASE_URL`, the Bedrock/Vertex variables, and `CLAUDECODE` and the other `CLAUDE_CODE_*` variables of a session that started Papote (they exist when Papote is started from inside Claude Code). The provider is "Claude Code on its own login"; whoever wants API billing picks `anthropic`.

### Claude Code's temporary folder
Claude Code keeps a copy of every image it is sent. Version 2.1.319 reads `CLAUDE_CODE_TMPDIR` before falling back to `os.tmpdir()`, so Papote points it at its data folder and purges it with the conversation. `TEMP` and `TMP` are left alone, so programs Claude Code starts keep the person's temp folder. Code: `crates/papote-provider-claude-code/src/tmp.rs`, `command.rs`, `segment.rs`, `lib.rs`; `crates/papote-core/src/outside.rs`, `engine/lifecycle.rs`; `crates/papote-server/src/main.rs`.

```text
<data dir>/claude-code/
  home/                     scratch working folder
  mcp/                      per-run MCP configs (<run id>.json) and long instructions (<run id>.prompt.txt)
  tmp/<conversation id>/    CLAUDE_CODE_TMPDIR of every segment of that conversation
    claude/<hash>/<session id>/images/<n>.png   Claude Code's copy of each image
```

- **Purge:** `forget_conversation` first kills every segment of the conversation still running (`running.rs`, a registry of live segments by conversation), then removes `tmp/<conversation id>/` (after the Undo window, or at the next start). The engine's purge calls `OutsideAgent::forget_conversation` of every outside provider; `SegmentRequest.conversation` tells the segment its folder.
- **Sweep of `mcp/`:** once per provider life, before the first segment writes its files, `Shared::sweep_once` (`lib.rs`, `files.rs`) removes the `<run id>.json` and `<run id>.prompt.txt` a crash left; any other entry stays. It relies on the server's lock, which keeps one server per data folder, so no file there belongs to a running segment.
- **Sweep at start:** `sweep_claude_tmp` (`papote-server/src/main.rs`) runs after the pending deletions and before any turn. It removes every `tmp/<id>` whose conversation no longer exists (neither listed nor in the undo window). Entries not named by a conversation id are left alone. A removal that fails (a locked file) is logged and tried again at the next start.

## The port
`Provider` has `kind()` (`ProviderKind`: `api`, `outside-agent`, `demo`) and `outside()`, which returns the `OutsideAgent` of a provider that runs whole turns: `new_session_id()`, `start(SegmentRequest)` and `forget_conversation`. A `SegmentRequest` carries the model, the effort, the instructions, the prompt, `New`/`Resume` session, the folder, the tools, the images, the conversation id, the limits and the cost allowance left. The stream yields `SegmentEvent`s: `Started { session_id, model }`, `StepStarted`, `Model(ProviderEvent)`, `StepEnded`, `ToolRequest { call_id, reply }`, `ToolResult`, `Notice`, `Plan`, `Suggestion`, `SessionLost`, `BudgetReached`, `Finished`. Dropping the stream ends the segment and kills the tree. `drive` hands the turn to `drive_outside` when the conversation's provider has one.

**The loop.** Before each segment, as for any provider: `run_pending_tools` (an answered card, a cut-off call after a restart), then the cap. A segment takes the tools (`tools_for`), the session (saved on the header before the start) and the prompt, and races `start` against Stop. `StepStarted` counts a step and saves a `streaming` answer; `StepEnded` prices the step on the model that ran, saves it, and checks the cap when the step asked for tools. A `ToolRequest` runs through `run_call` (gates, grants, `permission-refused`, cards, Activity). Requests that come while a step is open wait until it is whole. A failure keeps no text of the cut-off answer and raises `turn-failed`.

## Events
The adapter reads stdout **line by line** (a line over 4 MiB, `MAX_LINE`, ends the segment with `other`), parses each as JSON and **ignores unknown types and fields**. stderr is kept (last 8 KiB) for the failure message and sent to the log (`papote-server: claude: …`) with the credential removed. It is read in pieces of at most 8 KiB, so a line with no end is cut into pieces rather than held whole (`segment.rs`, `MAX_STDERR_LINE`). A piece that ends where the credential may begin is held back until the next piece shows whether it does, so the credential cannot reach the log split across two pieces (what is still held when stderr ends is dropped). When `claude` ends with no result, the adapter waits for stderr to end, at most 500 ms (`STDERR_WAIT`), before it quotes its last lines, so the failure message holds them and a grandchild that keeps the pipe open does not hold the turn.

| Claude Code event | Papote |
|---|---|
| `system` / `init`: `session_id`, `model`, `tools`, `mcp_servers`, `cwd` | Saves the session and the model that ran. **Fails closed:** if `tools` is missing or not an array (a release that renamed it would otherwise pass unchecked), holds any name that is not `mcp__papote__*`, or `papote` is not `connected` (see also `mcp_server_errors`), the process is killed and the turn fails (`other`, naming the tool) |
| `system` / `status` (`requesting`), `system/thinking_tokens` | ignored |
| `system` / `api_retry` (`attempt`, `max_retries`, `retry_delay_ms`, `error_status`, `error`) | a notice ("Claude Code is retrying: <error>"), no card; the last `error` feeds the failure mapping |
| `stream_event` / `message_start` | **a new step**: the turn's `steps` and the conversation's `papote/step` count up, a new assistant message `streaming` |
| `stream_event` / `content_block_delta` `text_delta` | `TextDelta`, published as an `append` patch |
| `…` `thinking_delta` | `ThinkingDelta`. The thinking text is always empty (`thinking_display: "updates"`), so no reasoning text reaches Papote |
| `…` `signature_delta` | ignored: the signature belongs to `claude`'s own session, so Papote keeps none (`parse.rs`) and no `ThinkingSignature` is sent |
| `assistant`: `content[]` | each `tool_use` `{ id, name, input }` becomes a `ToolCall` block (name `mcp__papote__<wire name>` → the dotted name), deduplicated by `id`; `text` and `thinking` blocks are used only for a message that had no deltas. The `tool_use` comes before `message_stop`, then the `tools/call` |
| `stream_event` / `message_delta`: `usage`, `delta.stop_reason` | the step's `Usage`: `input_tokens`, `output_tokens`, `cache_read_input_tokens` → cache read, `cache_creation_input_tokens` → cache write |
| `stream_event` / `message_stop` | the step is whole: cost added, the cap checked |
| `user` with `tool_result` blocks | **ignored** for a call Papote answered through MCP (Papote recorded that result itself). Used as the call's result (`is_error` as given) for a `tool_use` that never reached the endpoint, e.g. Claude Code refused its input |
| `rate_limit_event`: `rate_limit_info` (`status`, `rateLimitType`, `resetsAt`, `unifiedWindows.five_hour` / `seven_day` with `utilization`, `overageStatus`, `isUsingOverage`) | the plan usage line; only `rejected` is read as a limit (`allowed_warning` is not) |
| `prompt_suggestion`: `suggestion` (asked with `--prompt-suggestions true`) | `SegmentEvent::Suggestion`; once the turn ends well it is saved as `Conversation.nextMessage`, cleared on the next send. The shell offers it as a chip above the composer (`NextMessage.tsx`): pressing it fills the box, never sends. It follows the `result`, so after a good `result` the segment waits up to 10 s (`SUGGESTION_WAIT`) or until stdout ends before `Finished` |
| `result`: `subtype`, `is_error`, `result`, `api_error_status`, `terminal_reason`, `total_cost_usd`, `usage`, `modelUsage`, `permission_denials`, `session_id` | the end of the segment: `subtype: "success"` and not `is_error` → done; else a failure (below). a non-empty `permission_denials` is logged by tool name (it should be empty). A good result whose `terminal_reason` is not one `claude` 2.1.319 lists (`TERMINAL_REASONS` in `parse.rs`) fails `other`, "Claude Code ended for a reason Papote does not know" (below) |

Papote **builds the assistant messages from the stream** and the tool messages from the MCP calls it answers, so the stored history looks as a model-API provider's would. A step's text is saved only when the step ends, and a cut-off or failed step keeps no text ([[Backend design]], [[Agent protocol]]).

### Cost and usage
- **Per step:** `Usage` × `Provider::price(<model that ran>)`, the same arithmetic as for Anthropic (`cost_micros`), so the per-turn cost cap can act **during** the turn. Prices come from Anthropic's table (`papote_provider_anthropic::prices`); an id it does not list gets its dearest.
- **It is an estimate at list price, not what the person pays.** The plan covers the turn (`modelUsage.<model>.costBasis: "list"`). The shell writes "est." next to it. The estimate counts toward the monthly budget like any cost.
- `result.total_cost_usd` is **not used**: after `--resume` it is the whole session's total, and it arrives only at the end. It is logged beside the sum.
- **A compaction** is charged its own process's usage: `result.model_usage_since_last_result`, the calls that process made (the CLI's words: "whatever a resume … does to modelUsage" is not in it), priced per model with the provider's price table as a segment's steps are (`compact.rs`, `read_output`). `total_cost_usd` and `modelUsage` are not read for it, since after `--resume` they are the whole session's. A result without that field costs 0. **Open point:** the CLI marks `model_usage_since_last_result` `@internal`; if a release drops it, a compaction is charged 0 until the adapter reads another field.

### Errors and the turn-failed card
The `turn-failed` card and its buttons are unchanged ([[Core tools and cards]]); the adapter picks the `ProviderErrorKind`:

| Claude Code | Kind | Card reason |
|---|---|---|
| `api_retry.error` `authentication_failed`, `oauth_org_not_allowed`, `account_on_hold`, `billing_error`; `result.api_error_status` 401 or 403; `claude auth status` not signed in; "Not logged in" or "/login" in a result text | `Authentication` | `authentication`, with "Claude Code is not signed in: run `claude auth login`" |
| `rate_limit`; `api_error_status` 429; a `rate_limit_event` whose `status` is `rejected` | `RateLimit`, `retry_after_seconds` = `resetsAt` − now | `rate-limit` |
| `overloaded`, `server_error`; `api_error_status` 5xx; the process exits with no `result`; no `init` within the start timeout | `Unavailable` | `provider-unavailable`, with the last 8 KiB of stderr |
| `invalid_request`, `model_not_found`, `max_output_tokens`, `cloud_credential_error`, `unknown`, any other `result` with `is_error`, a good `result` with an unknown `terminal_reason` | `Other` | `other`, with the `result` text |
| the process tree passed `claudeMaxMemoryMb`, at a 2-second reading, or the process ended without a result after its peak came within a tenth of the cap (Windows: the Job object refused an allocation) | `Other` | `other`, "Claude Code's processes used more than N MB (the workspace's claudeMaxMemoryMb limit); the turn failed" |

**The subscription limit** is the `rate-limit` row. The card counts down to `resetsAt`, which can be hours away (`rateLimitType` `five_hour` or `seven_day`), and the setting "When the provider asks to wait" applies ([[Providers]]). `isUsingOverage: true` (paid extra usage) is shown as a notice. `ContextFull` is read only from a text naming the prompt or the context window.

## Tools
**Papote's tools reach Claude Code over MCP**, and Claude Code has **none of its own**.

### The endpoint
A loopback **MCP server** owned by the adapter crate (`mcp`), not a route of the WebSocket port, which has no HTTP stack and whose credential should not gain a second kind ([[Backend design]]):
- **Streamable HTTP, JSON replies** but for a long `tools/call`, which is answered as an event stream ([Long calls](#long-calls)) (hyper, HTTP/1.1). One listener on `127.0.0.1`, a port the OS chooses, started on the first Claude Code turn. Path `/mcp/<run id>`. Methods: `initialize` (echoes the client's protocol version), `notifications/initialized` (HTTP 202), `tools/list`, `tools/call`, `ping`. Anything else, such as the `server/discover` Claude Code sends, gets JSON-RPC `-32601`. Not `POST`: 405. After a failed `accept` (out of sockets or handles, say) the accept loop pauses 100 ms, so it does not spin.
- **The config** (a file in the app data folder, deleted when the segment ends; no secret): `{"mcpServers":{"papote":{"type":"http","url":"http://127.0.0.1:<port>/mcp/<run id>","headers":{"Authorization":"Bearer ${PAPOTE_MCP_CREDENTIAL}"}}}}`. `type` is required (an entry with a `url` and no `type` is skipped); the `${…}` in `headers` is expanded from the environment.
- **A credential per segment**: 32 bytes from the OS random generator, as hex, valid only while that process runs, compared in constant time. A request with an `Origin` header or a `Host` other than `127.0.0.1:<port>` gets 403, a wrong credential 401, a run that is not live 404, a body over 4 MiB 413. Same idea as the proxy's credential per plugin start ([[Plugin sandbox]]).

### What is offered
- **The tools list is the one a model-API provider would get**: the core's tools for this conversation, the command tools in a workspace, and the plugins' tools, filtered by the agent's `tools` and `disallowedTools` ([[Agent protocol]]). It is **fixed when the segment starts**.
- **Names.** The endpoint serves the wire names (`papote__ask`, `files__read`); Claude Code shows them as `mcp__papote__<wire name>`. The adapter strips the prefix and the engine maps back to the dotted name.
- **A call is matched to the stream by `params._meta["claudecode/toolUseId"]`** (one id per parallel call), not by name and input. If the `tool_use` has not been read from stdout yet, the handler waits up to 5 s for it, then answers an error result.
- **The reply holds `content` and `isError` only.** The card (`_meta["papote/card"]`) is not sent back: the engine saves and publishes it. Results are text.
- **Each call runs through the engine's `call_tool`** (`crates/papote-core/src/engine/tools.rs`), unchanged: the confirmation gate, the program grants, `permission-refused`, the proxy, the Activity log, `_meta` with the conversation and step, and `notifications/cancelled` to the plugin on a Stop. The result goes into the same tool message `run_pending_tools` writes.
- A held call is answered only once its segment is over and its process dead, so Claude Code never records an invented result.

### Long calls
**Built 2026-12-09.** A Papote call may run for minutes or hours (a nested `papote.call_agent`, a build), and `claude` has two limits of its own on an MCP call: the whole time it may take, and the time it may stay silent, five minutes when unset ("sent no response or progress for 300s; aborting"). When `claude` gave up a call that Papote still ran, the agent got an error, and since a segment's calls are served one at a time ([[Core tools and cards]]), every later call waited behind it and timed out too. Three things keep a long call from being dropped, and its result from being lost:

- **Both limits are set to a day** on every segment: `MCP_TOOL_TIMEOUT` and `CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT` (`command.rs`, `SET`). Papote's own limits (Stop, the per-turn cap, a tool's own timeout) end a call before they do.
- **A heartbeat.** A `tools/call` still running after 30 s (`mcp_beat::BEAT`), from a client that sent `params._meta.progressToken` and accepts `text/event-stream`, is answered as an event stream: a `notifications/progress` event every 30 s, with that token, a growing `progress` and the `message` "`<tool>` is still running (`<n>` s)", then the JSON-RPC response as the last event. A call that ends within 30 s, or a client that gave no token or does not accept a stream, gets the plain JSON reply as before. Dropping the stream drops the call, as dropping the connection does.
- **A late result is handed over.** When the client closed the call's connection and Papote finishes the call afterwards, the result is kept (`mcp_late.rs`: at most 8, each cut at 20,000 characters, images left out) and put in front of the result of the next call answered in the same segment, under "[Papote] These earlier tool calls finished after your client stopped waiting for them. Do not run them again." A result that comes after the segment's last answered call is not handed over: Papote's record of the turn holds it, but the agent's session keeps the error. Carrying it into the next segment is not built.

Checked 2026-12-09 against a test client (`mcp_tests.rs`). Not checked on a real `claude`: that it sends a `progressToken` on `tools/call`, and that it counts these events toward its silence limit. The calls of a segment are still served one at a time.

### The built-in tools: all off
`--tools ""` removes every Claude Code tool, and the `init` check fails closed if a version adds one. Why: every action must pass the **same gates whichever provider runs**; a built-in `Bash` or `Edit` would bypass the program grant, the large-permission classes, the clean environment, the proxy allowlist, Files' version check and Activity.

| Claude Code's tool | Replaced by |
|---|---|
| `Bash`, `PowerShell` | `papote.run_trimmed` (+ `trim_log`, `read_output`) |
| `Read` | `files.read` |
| `Grep`, `Glob` | `files.search` |
| `Edit`, `MultiEdit`, `Write` | `files.edit`, `files.write` |
| `AskUserQuestion` | `papote.ask` |
| `Task` / `Agent` | `papote.call_agent` |
| `Skill`, `TodoWrite` | none |
| `WebFetch`, `WebSearch` | **none**: there is no core network tool, and a plugin's network goes through the allowlist |
| background tasks, Monitor, scheduling | none |

**The agent file's `tools: Read, Grep, Glob`** ([[Agent protocol]]) is read **exactly as for any provider**: the names map to `files.read` and `files.search` and decide which of **Papote's** tools the endpoint lists. A Claude Code name never turns a Claude Code tool on. A name with no Papote equivalent is ignored with a warning.

### Cards that wait for the person
`ask`, `confirm`, `propose_plugin` and the command gate's `confirmation` keep the call open and suspend the turn ([[Core tools and cards]]). With Claude Code **the process ends** while the card is open: the endpoint does not answer that call, the adapter kills the segment, the card is saved. On the answer a **new segment** starts with a resume note that carries it. So nothing depends on how long Claude Code would keep an MCP call open (its automatic backgrounding of long MCP calls loses the result). The cost is a start and a cache read per answered card. `permission-refused` raised after a call does not wait: the call ends with the engine's refusal text (as its `isError` result when the call failed, appended to its result when it succeeded) and the turn goes on. `notify` and `show_secret` answer at once.

## Lifecycle
A **segment** is one `claude` process. It ends when:

| It ends because | The process | Papote |
|---|---|---|
| `result` success | exits | turn `completed` |
| `result` error, a crash, an exit with no `result`, a bad `init`, a timeout, the memory cap | exits or is killed | `turn-failed` card ([[Claude Code provider#Errors and the turn-failed card]]); **Retry** starts a segment `--resume` with a resume note |
| a card must wait | killed by the adapter | turn `waiting`; the answer starts a segment |
| the per-turn cap is reached | killed by the adapter | `budget-paused` card; **Continue once** starts a segment |
| the person presses **■ Stop** | killed | the settled stop ([[Backend design]]) |
| Papote's backend restarts | killed with the sidecar | `turn-failed` `interrupted`; **Resume** starts a segment |
| the conversation is purged | killed by `forget_conversation` | its segment reads the end of `claude`'s output and fails; the folder is removed ([[Claude Code provider#Claude Code's temporary folder]]) |

### What the end of a segment leaves
**Built 2026-12-08.** However it ends (a normal result, a `result` error, Stop, the idle or start timeout, the memory cap, a held card), the segment ends when the engine **drops** it, and then: its process tree is dead, its route on the endpoint and its files in `mcp/` are gone, and its entry in the registry of live segments is removed (`segment_tests.rs`, one test per path). The registry holds each process weakly and kills it on drop, so it holds the segments running now and no more.

- **A bounded channel.** The events of a segment (stdout lines parsed, the endpoint's calls, the end of stdout, the memory-cap report) go through one channel of **256 items** (`segment::CHANNEL`). When the engine falls behind, reading stdout waits, and `claude` waits once its pipe fills; an MCP call waits the same way before it is queued. The memory-cap failure is **read ahead of anything queued**, so a full channel cannot hold back the kill.
- **What counts as a Papote call in flight.** A call is counted in flight (`in_flight`, which keeps `claudeIdleMinutes` from ending a process that waits on a long tool) **only while its future lives**, through a drop guard (`mcp.rs`). A connection `claude` dropped no longer keeps a hung process from being ended by the idle timeout. A call is marked **seen** only after its `tool_use` is queued, so the endpoint's request for it always follows it.

### Stop
`conversation.stop` raises the engine's stop flag; the engine races everything against it and **drops the run**, which drops the `Supervised` child: `papote-process` **kills the whole process tree** (a Job object on Windows; `Supervised::kill`, `crates/papote-process/src/child.rs`). The rest is the settled stop: partial text dropped, a tool call with no result gets `stopped by the person`, pending cards `expired`, the turn `stopped`. A tool call in flight in the endpoint is dropped like a plugin call (the plugin gets `notifications/cancelled`); a `run_trimmed` process tree dies with it. No signal is sent first. The next message `--resume`s a session that ended mid-turn; its resume note lists the calls that never got a result as `stopped by the person`.

### The per-turn cap
The cap counts what it counts for any provider ([[Providers]]): **a step is a `message_start`**, the cost is the sum of the steps' estimates, and a segment's steps and cost **add to the turn's** (a resume does not reset them).
- **Checked at the end of each step** (`message_stop`). If the step has tool calls and the cap is reached, every call of the step runs and is recorded, the **last result is held** and not returned to Claude Code, and the process is killed before it asks the model again. The turn pauses on the usual `budget-paused` card ([[Core tools and cards]]); the held results go into the resume note of the next segment. A `StepStarted` the cap does not allow pauses the turn at once.
- **`--max-budget-usd`** is the backstop: the cost allowance left is passed to Claude Code, which stops itself at that figure. It ends with `subtype: "error_max_budget_usd"`, `terminal_reason: "budget_exhausted"`, after the model call that passed it, and Papote reads that as the cost cap (`BudgetReached`). It counts **this process's** spending, not the session's, while `total_cost_usd` is the session's total. There is no `--max-turns` in 2.1.319's help, so the steps cap is Papote's alone.
- **Continue once** allows another round of the same size.

### Restarts, interruption and Resume
- The sidecar's children die with it (Job object, kill on close), so a restart **leaves no `claude` process behind**.
- On start `recover()` marks a running turn interrupted and raises `turn-failed` `interrupted` with **Resume** and **Stop** ([[Agent protocol]]). **Resume** starts a segment: `--resume <session>`, a resume note, **partial text dropped**, a cut-off call reported as "interrupted, may have partly run" and **never re-run by Papote**. A turn suspended on a card needs nothing of the process: only the card and the saved history.
- Papote's history is whole after every message and tool result, so a restart loses at most the step in flight.

### Limits (workspace settings)
The four limits are in `WorkspaceSettings` (Settings › This workspace, a **Claude Code** card under Commands), patched by `settings.set`. An out-of-range value is `Invalid` ("`claudeX` must be from a to b") and the patch is all or nothing; workspaces saved earlier load the defaults.

| Setting | Meaning | Default | Range |
|---|---|---|---|
| `claudeStartSeconds` | no `init` within this time: the segment fails `unavailable` | 60 | 5 to 600 |
| `claudeIdleMinutes` | no stdout line while no Papote call runs: the process is killed and the turn fails `unavailable` | 10 | 1 to 240 |
| `claudeMaxProcesses` | conversations running `claude` at once; the next waits. A slot belongs to a **conversation**, not a process (below) | 4 | 1 to 16 |
| `claudeMaxMemoryMb` | memory (MB, 1 MB = 1024 × 1024 bytes) the process tree of one segment (`claude` and everything it starts) may hold, read every 2 s; past it the tree is killed, even during a Papote call, and the turn fails `other`. On Windows it is the commit charge (private bytes) of the job's processes, and the Job object also refuses allocations past it. On Linux and macOS it is the resident set of the process group, with no hard limit | 4096 | 512 to 32768 |

**A slot is a conversation's** (`slots.rs`, `acquire(&conversation, max)`). A segment of a conversation that already holds a slot shares it, and the slot is freed when the last of its segments ends. This matters for a nested `call_agent` ([[Agent protocol]]): the caller's `claude` waits on the call with its slot held, so the nested segment, which runs in the caller's conversation, takes a share of that slot instead of waiting for one of its own. A call tree (`MAX_DEPTH` 3, plus the caller: up to 4 processes) holds one slot, each process under its own memory cap. A nested run **resumed after a card**, when the caller has no process any more, finds no slot held and takes one like a top-level segment. Before 2026-12-08 a nested segment at the limit (or when every slot was held by a caller) waited for its caller's slot forever; fixed, with `segment_slot_tests.rs`. Outside nested calls a conversation runs one `claude` at a time, so sharing changes nothing there.

An out-of-range `claudeMaxMemoryMb` is `Invalid` ("`claudeMaxMemoryMb` must be from 512 to 32768"); workspaces saved earlier load 4096. The settings card (**Memory per process tree**) lists it with the other three.

Code: `papote-core/src/claude_limits.rs` (ranges, defaults, `CLAUDE_MAX_MEMORY_MB_RANGE`, `default_max_memory_mb`, `SegmentLimits`, whose `max_memory` is in bytes), `engine/settings_claude.rs` (validation, `Engine::segment_limits(conv)`, which reads the conversation's workspace settings, the defaults outside a workspace). `SegmentRequest.limits` carries them. In the provider crate `memory.rs` is the memory watcher (a reading every 2 s of `papote-process`'s `MemoryMeter`, with `Spec::memory_limit` as the Job object's cap on Windows), and `slots.rs` counts the conversations holding a slot and takes the maximum at each start (a Compact takes the conversation's slot too), so a changed value applies at the next segment; a changed `claudeMaxProcesses` does not wake segments already waiting. Shell: `state/claudeSettings.ts`, `ui/settings/ClaudeSettings.tsx` (units, "a to b, default d", Reset per field, one Save sending only what changed).

**Open point (unknown `terminal_reason`):** the list is `claude` 2.1.319's. A newer `claude` that ends a good turn with a harmless new reason would fail every such turn until the reason is added to `TERMINAL_REASONS`. Whether to fail or only to log an unknown reason is the person's call.

### Compaction of the session
**Compact** runs Claude Code's own `/compact` (`compact.rs`) as a process like a segment's, with the same limits (**Built 2026-12-08**):

- It takes the **conversation's slot** (`claudeMaxProcesses`, above) before it starts.
- It runs under `claudeMaxMemoryMb`: the same 2-second watcher reads its tree and, on Windows, the Job object's hard limit refuses an allocation past the cap (`compact_run.rs`; the cap passes as `Spec::memory_limit`). The 600 s timeout is unchanged.
- **Past the cap** it is killed and fails with "Claude Code's processes used more than N MB (the workspace's claudeMaxMemoryMb limit); the compaction failed". It fails the same way when `claude` ends with **no result line** after its peak came within a tenth of the cap (`verdict` in `compact.rs`; `over_cap_ending` in `memory.rs`, which words the turn's failure too). A compaction that took too long fails `unavailable` ("Claude Code's /compact took too long").
- **The engine logs the failure and summarises with Papote's own compaction**, as for any failed native compaction (`compact_natively`, `crates/papote-core/src/engine/compact.rs`): the person sees no error, only a summary made by Papote.

## What it cannot honour
An outside agent honours this contract, not every feature ([[Agent protocol]]). With Claude Code:

| Papote does for other providers | With Claude Code |
|---|---|
| **Compaction** on Papote's loop | **Compact** runs Claude Code's own: `claude -p --resume <session>` with `/compact` on stdin, no tool and no MCP server (`compact.rs`); the `compact_boundary` line says the session shrank, else the engine falls back on Papote's own summary. Claude Code also compacts by itself. The run takes the conversation's slot and is capped like a segment ([[Claude Code provider#Compaction of the session]]) |
| **One history, owned by the core** | **Two copies.** The model sees Claude Code's session, not Papote's rebuilt view. Papote's record is whole and wins in the shell; it is what a switch of provider uses. Nothing Papote edits in its record reaches the session |
| **Nothing outside the core's database** | Claude Code **writes the session** under its own folder (`~/.claude/projects/…`, or `CLAUDE_CONFIG_DIR`). Papote does not delete it when a conversation is deleted, and the conversation appears in the person's own `claude --resume` list for that folder |
| **Token savings that rebuild the request** ([[Token savings]]) | Claude Code owns the request. `rtk` compaction of command output still applies, it is inside `papote.run_trimmed`'s result |
| **Hooks** | **Around tool calls only**, because every call passes the engine. **Not around the model call**: Papote cannot change the request. Claude Code's own hooks and settings are off |
| **Tools change between steps** (a plugin added with `propose_plugin`) | **From the next segment.** The tools list is fixed per segment |
| **Papote's own retries** (the Network layer) | Claude Code retries itself; Papote shows `api_retry` as a notice |
| **A cost in dollars that is real** | An **estimate at list price**. The per-turn cap works on it |
| **A model chosen by id on any API** | The aliases and `claude-…` ids Claude Code takes, on the plan's access |
| **Images in a message** | Taken, by one `stream-json` line ([[Claude Code provider#The process]]). Claude Code keeps its own copy of each image, in the conversation's temporary folder, purged with the conversation |
| **Any OS** | Checked on Windows only |

## What was checked
Checked on `claude` 2.1.319 (Windows 11) with short `haiku` runs; scrubbed fixtures are in `crates/papote-provider-claude-code/tests/fixtures/`. `tests/live.rs` (ignored by default: it uses the subscription) drives the engine over the real `claude`: a turn whose model calls `papote.rename` through the endpoint and the engine's gates, then a second turn that resumes the same session. `tests/live_images.rs` does the same for images.

- The `stream-json` events of the table above, and `--tools ""` leaving only MCP tools.
- `--mcp-config` with `http` servers, the `${VAR}` expansion in `headers`, `claudecode/toolUseId` in `tools/call`, parallel calls, `mcp_servers` in `init`: `[{"name":"papote","status":"connected","source":"dynamic"}]`. `user` `tool_result` blocks carry `is_error: null` on success and content as text blocks.
- `--safe-mode` drops the MCP server; `--setting-sources ""` stops a folder's hooks and `CLAUDE.md`.
- `--session-id` with `-p`, `--resume` after a kill during a tool call, the missing-session `result` (`subtype: "error_during_execution"`, `errors: ["No conversation found with session ID: <uuid>"]`, exit code 1, no `init`).
- `claude auth status` JSON and timing (0.2 s; `claude --version` 0.04 s).
- `haiku` accepts `--effort low` and `high` (whether it changes anything is not visible).

**Unconfirmed:** the signed-out `result` text and the exit code of `claude auth status` when signed out (the parser reads "Not logged in" or "/login" as `authentication`); the `rate_limit_event` statuses past `allowed` and the `result` of a limit hit; the `prompt_suggestion` field name (from `--help`, no run recorded it); the wording of the retry, overage and session-replaced notices, a `rejected` plan and the subscription-limit card (covered by unit tests only); macOS and Linux.
