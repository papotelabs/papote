# Token savings

**Token savings are built into the core, not a plugin.** Papote runs its own agent loop for every provider ([[Agent protocol]], [[Backend design]]), so trimming command output, saving full output and cutting oversized results are backbone features. For people who build the loop and the core's tools, and plugin authors who want to know what happens to their results.

Command-output compaction **bundles the external `rtk` binary**, and the trimmed-run tools (`run_trimmed`, `trim_log`, `read_output`) are core tools. Conversation compaction is on [[Agent protocol]].

## Where it sits in the loop
```mermaid
flowchart LR
    subgraph Core["Core backend"]
    T[Tool result] --> C{Command result?}
    C -- yes --> F[Compact: rtk]
    C -- no --> S{Too big?}
    F --> S
    S -- yes --> X[Truncate, keep head and tail]
    S -- no --> M
    X --> M[Marked result goes to the model]
    F -. full output .-> D[(Saved by output id)]
    X -. full output .-> D
    D --> R[papote.read_output]
    end
    style Core fill:#5abe7826,stroke:#5abe78
```
It happens **after a tool returns and before the result enters the model's view**. The panel and saved history keep the full output (a card's `data` is fixed, [[Core tools and cards]]); only the model's reading is reduced.

## 1. Output compaction of commands
Command output (build, test, `git`, package manager) is mostly noise to a model. The core's loop runs it through the bundled `rtk` for **every command tool result, for every provider**. Code: `crates/papote-core/src/command/compact.rs`.

### Which results count as a command result
**The command tool is the core's own:** `papote.run_trimmed`, the tool Claude Code's `Bash` maps to ([[Agent protocol]]), specified on [[Core tools and cards]]. It is not a plugin's, so compaction does not depend on a plugin being added.
- A result with `_meta["papote/command"] = { "argv": [...], "exitCode": n }` is a **command result**. The core's `papote.run_trimmed` always sets it (`crates/papote-core/src/message.rs` keeps it with the message for the panel).
- A result without it is never treated as command output; the core does not guess from text. Such a tool gets only the size cap ([[Token savings#4. Other measures]]).

### The core bundles the `rtk` binary
| Point | What the core does |
|---|---|
| **A binary per OS and architecture** | The desktop release and the Docker image carry `rtk` ([[Updates and distribution]]); the core runs it from beside `papote-server`, never from `PATH`. No program-permission entry: it runs through `papote-process` directly, not as a plugin's program |
| **Output format is no contract** | One version pinned, `rtk` 1.2.0 (`RTK_VERSION` in `crates/papote-server/src/rtk.rs`, `tools/rtk/pin.json`); the server runs `rtk --version` once at start. A missing `rtk` or a wrong version is logged once and output stays raw with `[not compacted: rtk unavailable …]`. A fixed `rtk` takes effect after a server restart. An `rtk` update is a Papote update, tested against the safety rules |
| **It passes through or fails to parse, saying so only in its output** | The core detects these markers (`NOT_COMPACTED_MARKERS`, which includes `[RTK:PASSTHROUGH]`), an empty answer, and an answer with no fewer lines than the raw text, and treats the result as *not compacted* ([[Token savings#3. Safety rules]]) |
| **Filter per program** | `rtk_filter` in `compact.rs` picks `rtk pipe`'s filter from the program and its first argument; a program with none is shown not compacted |
| **Missing or crashing** | Raw output, marked `[not compacted: rtk unavailable …]`; the command's result is never lost |
| **Raw output still needed** | Saved under its output id before `rtk` runs; readable with `papote.read_output` |
| **Core cannot know what `rtk` dropped** | The core counts lines itself (full vs sent), not `rtk`'s figures |

### What a compacted result looks like
The first line of `content` is always the same shape, so compaction is told from raw output:

```text
[compacted: 212 → 18 lines, 194 left out · exit code 1 · output out_12]
FAILED tests/test_cart.py::test_total_with_discount
  assert 41.5 == 42.0
FAILED tests/test_cart.py::test_empty_cart
  ZeroDivisionError
2 failed, 59 passed in 3.1s
```

A passthrough says so instead: `[not compacted: rtk passed it through for "make" · exit code 0 · 3,040 lines · output out_13]`, then the output, cut to head and tail if over the cap.

## 2. Trimmed runs and logs
Three core tools (`crates/papote-core/src/command/input.rs`), beside the ten of [[Core tools and cards]]. **`papote.run_trimmed` is the agent's command tool**; its full spec (grant, refusal, gate, result) is on [[Core tools and cards]].

| Tool | What it does | Parameters | Errors (`isError`) |
|---|---|---|---|
| `papote.run_trimmed` | Runs a command; returns it compacted (a test runner: failures and summary line) | `argv` (required, array ≥ 1, not a shell line), `cwd`? (default: working folder), `timeoutSeconds`? (int ≥ 1, at most 86,400), `raw`? (bool, skip compaction, size cap still applies) | |
| `papote.trim_log` | A large log's **error lines with line numbers**, and how many were left out | exactly one of `output` (id) or `path`; `maxLines`? (int ≥ 1, default 100; above 1,000 it is lowered to 1,000, not refused). Lines are added while the total stays within `commandResultChars`, and a line longer than that is cut with `[… line cut]` | `unknown output`; a call that does not fit its parameters, with the prefix `invalid params:` (`invalid params: give output or path, not both`); a `path` that is a link, or whose resolved form leaves the workspace folder: `<path> is outside the working folder: a link leading out of it is not followed` (the core checks the path as written, then the server canonicalises it, `commands.rs` `read_inside`) |
| `papote.read_output` | Any saved output by id and line range: the way back to the full text | `output`, `from`, `to` (all required; 1-based, inclusive, capped after `from` by `commandReadLines`, default 400, **and** by `commandResultChars`: lines are added while the total fits, the first always, and one very long line is cut with `[… line cut]`; a cut read ends with `[N characters at most per read: continue from line K]` or the same with the line count) | `unknown output`; `range outside the output: it has <n> lines`; a call that does not fit its parameters, with the prefix `invalid params:` (`from` or `to` below 1, an unknown key) |

All schemas are `"type": "object"` with `"additionalProperties": false`.

### Rules
- **Full output is always kept** under an **output id** (`out_<n>`), in SQLite with the conversation's run data ([[Backend design]]), for every run and every compacted or truncated result. Readable with `papote.read_output` after the turn, after a conversation compaction, and from the panel. A workspace keeps saved text for `commandOutputsKeepDays` (default 30) and at most `commandOutputsMaxMib` (default 200); a removed output keeps its row ([[Core tools and cards]]).
- **A read is capped** at `commandReadLines` lines (default 400, range 20 to 5,000); a longer range returns the first lines and says where to continue.
- **`run_trimmed` always reports the real exit code** and the count of omitted lines in its first line.
- **`trim_log` numbers lines as in the full output**, so `read_output` can fetch context.
- **Permission.** `run_trimmed` starts a program, so `argv[0]` must be a **granted program**; an ungranted one ends the call and raises the `permission-refused` card, and shells and interpreters carry their large-permission class ([[Plugin sandbox]], [[Plugin runtime]]). The grant is the core's own, per workspace (owner `papote`), and a per-conversation approval mode (`ask-every`, `ask-large`, `important-only` by default, `never`) decides whether a granted program asks first; commands go through the core proxy with a per-workspace host allowlist. Details: [[Core tools and cards]].

## 3. Safety rules
`rtk` can mislead: a passthrough (`[RTK:PASSTHROUGH]`) or "program not found" reads like a clean, empty result. These are rules of the core, not advice to the agent.

1. **A compacted result says it is compacted and how many lines were dropped** (the first line above).
2. **A passthrough or failed parse is never a pass.** No filter, unreadable output or unknown program: the result says so (`[not compacted: …]`, or `isError` `program not found: <name>`) with no summary wording like "all tests passed".
3. **Passing is judged only on the real exit code**, taken from the process, never the text. Exit 0 with failure lines, or non-zero with none recognised, is shown as is: the code, the output tail, "no failures recognised" rather than "passed".
4. **The agent can always ask for raw output**: every compacted or truncated result names its output id; `read_output` returns it; `run_trimmed` takes `raw: true`.

## 4. Other measures

### In the specs
| Measure | Where |
|---|---|
| **Conversation compaction**: summary, open state, verbatim tail; automatic and by hand | [[Agent protocol]] |
| The summariser's history is already in the prompt cache by default | [[Agent protocol]] |
| **Plugin guides on demand**: a short note per plugin, full guide via `papote.guide` | [[Agent protocol]], [[Core tools and cards]] |
| **Tool allowlists**: only the listed tools (plus `ask`, `confirm`, `notify`) are sent | [[Agent protocol]] |
| **A called agent sees only its task**, keeping side jobs out of the caller's context | [[Core tools and cards]], [[Agent protocol]] |
| **Tiers**: a plugin's agent can run on a cheaper model | [[Providers]] |
| The summary says what it dropped from tool output | [[Agent protocol]] |

### Huge results truncated, with a pointer
Any command result over a size cap is cut to head and tail; the first line says how much and gives an output id for `read_output`. The caps are settings, not hard-coded values ([[Design principles]]): `commandResultLines`, `commandResultChars` and `commandHeadLines` (the head must leave room for a tail). Exempt: `papote.guide` and cards that wait for the person.

### Narrow reads and edits by replacement
The file tools belong to the Files plugin, not the core ([[Files plugin]]). The core only encourages narrow use in layer 1 of the rules.
- `files.read` takes a **line range** and can return an **outline** (symbols, headings; for a file with none, its size, line count and first and last lines); a whole-file read over the read limit (`maxReadKB`, default 256 KB) is refused with size, line count and a hint.
- `files.search` returns **paths and counts first**, matching lines on request.
- `files.edit` **replaces an exact string in an existing file** (or a line range) and answers briefly, never echoing the file; a string that matches twice changes nothing and says so. `files.write` creates a file or replaces its whole content.
- Over a file with the person's unsaved edits neither writes: the change is proposed in the editor.

### Cache usage
Usage shows cached input tokens where the provider reports them (`cache_read_tokens` in `crates/papote-core/src/provider.rs`; [[Providers]]).

## Settings
| Setting | Meaning | Range |
|---|---|---|
| `commandTimeoutSeconds` | Time limit of a command | 5 to 3,600 |
| `commandMaxOutputKib` | Output kept from one run | 64 to 65,536 |
| `commandResultLines` | Lines of a result before it is cut | 20 to 2,000 |
| `commandResultChars` | Characters of a result before it is cut; also the most one `read_output` or `trim_log` result holds | 2,000 to 200,000 |
| `commandHeadLines` | Lines kept at the head of a cut result | 1 to 1,000 |
| `commandReadLines` | Lines one `read_output` returns | 20 to 5,000 (default 400) |
| `commandTrimLines` | Lines `trim_log` returns | 10 to 1,000 |
| `commandOutputsKeepDays` | Days saved output text is kept | 1 to 3,650 (default 30) |
| `commandOutputsMaxMib` | Size of saved output text per workspace | 10 to 102,400 (default 200) |

They are workspace settings (`crates/papote-core/src/command/settings.rs`, `crates/papote-core/src/engine/settings_command.rs`). Files' own read limit (256 KB) and the editor's size limit are Files' settings ([[Files plugin]]). The compaction threshold and the model that compacts are on [[Agent protocol]].

## What the person sees
- A compacted result shows its first line ("compacted: 212 → 18 lines") and opens the full output.
