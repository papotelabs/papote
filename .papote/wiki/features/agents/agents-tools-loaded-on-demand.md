# Agents › Tools loaded on demand

An agent offered many tools need not receive every definition at the start of each request: the ones it rarely uses can be named only, and loaded by the model when it needs one. This page is for whoever writes an agent file or a plugin's manifest, and for a developer of a provider. Part of [[Agents]].

## Rules

- **It moves only where a definition is read.** What an agent is offered, may call and how each call is judged do not change ([upfront.rs](file:crates/papote-core/src/agent_file/upfront.rs)). A deferred tool counts as offered for the conditions of the instructions ([[Agents › Instructions#The setup]]).
- **An agent file's `upfrontTools`** lists the tools sent upfront, written as `tools` is (dotted names, globs, Claude Code names mapped). Every other tool it is offered is deferred, unless its plugin marks it.
- **No `upfrontTools`, no deferral.** A file without the key, or with it empty (`upfrontTools:` alone), has every tool upfront. `upfrontTools: []` defers all but the tools plugins mark. A value that is not a list of names (a number, a map) is a problem on the field `upfrontTools`, and the file does not load.
- **An override replaces the list**, as it does `tools`: an override of the Assistant without `upfrontTools` has every tool upfront.
- **A plugin marks its essential tools** with `"upfront": true` in its manifest's `tools` map (`"read": { "upfront": true }`), read beside the size; a value other than a boolean refuses the manifest ([manifest_permissions.rs](file:crates/papote-core/src/plugin/manifest_permissions.rs)). A marked tool is upfront for every agent, with a list or without. An MCP link's tools are never marked.
- **The engine marks, the provider decides.** `marked_upfront` ([tool_list.rs](file:crates/papote-core/src/engine/tool_list.rs)) sets `ToolSpec::deferred` on the step's list, the one the step and the check for changed tools both read. Only the Claude Code provider defers; every other provider sends every tool upfront ([provider.rs](file:crates/papote-core/src/provider.rs)).

## On Claude Code

- **A session's first segment** lists its upfront tools first, then the deferred ones with `"_meta": {"anthropic/alwaysLoad": false}` in `tools/list`, then the always-deferred stand-in `papote__more_tools` ([mcp_list.rs](file:crates/papote-provider-claude-code/src/mcp_list.rs)). When something is deferred, the system prompt ends with one sentence telling the model to load deferred tools with ToolSearch (`select:<name>,<name>`) before it says a tool is missing.
- **A resumed session keeps its start.** It keeps upfront exactly the tools its first segment sent upfront, in their order, however they are marked now, and defers every other, a tool added since included ([kept.rs](file:crates/papote-provider-claude-code/src/kept.rs)). A session file written before tools could be deferred from the start lists every first tool, so they all stay upfront.
- A compaction, another agent or an unusable session file starts the session over: the engine's marks apply again.

## What ships

| Who | Upfront |
|---|---|
| The Assistant ([assistant.md](file:crates/papote-core/src/agents/assistant.md)) | Twelve core tools (`papote.`): `ask`, `find_place`, `list_agents`, `call_agent`, `list_conversations`, `request_tool`, `search_plugins`, `propose_plugin`, `request_permission`, `guide`, `run_trimmed`, `read_output` |
| Files ([plugin.json](file:plugins/files/plugin.json)) | `read`, `search`, `edit`, `write` |
| Git ([plugin.json](file:plugins/git/plugin.json)) | `status`, `diff` |
| Browser ([plugin.json](file:plugins/browser/plugin.json)) | `open` |

Papote's other agents have no `upfrontTools`, so every tool is upfront for them. The agent writer is told to give the key to an agent offered many tools ([agent-writer.md](file:crates/papote-core/src/agents/agent-writer.md)).

**Built 2027-01-01.**
