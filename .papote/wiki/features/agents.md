# Agents

An agent is a model with Papote's tools and its own instructions, defined by a Markdown file the person can read and change. Every conversation runs one agent; the **Assistant** is the first and the default, and hands each task to the agent whose description fits. Part of [[Features]].

## What the person can do

- Papote ships its own agents: the Assistant, the **agent writer** (writes agent files), the **Settings agent** (changes settings for the person) and the **teacher** ([[Learning from conversations]]). On Home, outside any workspace, the Assistant tells the person to make a workspace first.
- A workspace adds its own agents as files in its `.papote/agents` folder, and each plugin added to it can lend agents, named after the plugin.
- The person picks the agent, provider, model and effort of a conversation from the chip in its head ([[Providers and models]]), and sets each agent's defaults for the workspace in Settings › Agents › Agent defaults. The chip's Agent list (built 2026-12-31, [AgentList.tsx](file:shell/src/ui/dock/AgentList.tsx)) has a search over label and name, then **Recently used**, the 3 agents chosen last in this workspace on this machine, shown only when the workspace offers more than 3, then every agent A to Z; with a search typed it is one A to Z list of the matches. Outside a workspace it holds the Assistant alone ([[PAME selectors redesign#Agent picker]]).
- An agent can be overridden for one workspace with a file of the same name in the workspace's overrides folder. The Assistant's override starts as a copy of the shipped file.
- Agents call each other ([[Agent calls]]).
- On a reply, the **Instructions** button lists the files that made what the agent was told ([[Conversations]]).

## What to expect

- An agent file that breaks a rule is listed with its problem and not loaded. A setting Papote does not know is kept and ignored. Files over 256 KiB are refused.
- An agent can ask for a model tier (fast, balanced or best) instead of a model name.
- What an agent is told comes in a fixed order: Papote's rules, then the workspace and its plugins, then the workspace's own instructions, and last the agent's own text. A part that does not concern the agent is left out: a rule about a tool it is not offered, a plugin none of whose tools it has ([[Agents › Instructions]]).
- An agent offered many tools can name, with `upfrontTools`, the few whose definitions are sent at the start of each request; the others are loaded when needed, on Claude Code ([[Agents › Tools loaded on demand]]).

## Which files made the instructions

**Built 2026-12-18.** Every model call records which instruction files made its system prompt, so the person and the teacher can tell what text an agent was given.

- **The record.** `PromptSources` ([prompt_sources.rs](file:crates/papote-core/src/prompt_sources.rs)) holds a `fingerprint` of the whole prompt as sent and the list of `sources`. It is saved on the assistant message the call produced (`Message.promptSources`, [message.rs](file:crates/papote-core/src/message.rs)). For an outside agent's session (Claude Code) the instructions are sent once per segment, so the record sits on the first message of each segment. Messages saved before this have none.
- **A source** has a kind (`rules`, `permissions`, `workspaceInstructions` or `agent`), an origin (Papote built-in, workspace, or plugin `<id>`), a path and a fingerprint. Paths are from the top of Papote's repository for a shipped file, from the workspace folder for a workspace file, and from the plugin's folder for a plugin's file.
- **Only files actually written into the prompt are listed**, in the order they are written: the permissions text when its section is not blank, `.papote/instructions.md` only when some of it is written for the step's setup. The parts Papote generates (the workspace, its plugins, their notes and instructions, the MCP links, the unattended block, the approval level's sentence) have no entry: the whole-prompt fingerprint is the only thing that covers them.
- **A file's fingerprint is the whole file's**, even when only some of its blocks were written, so git finds the version read; the text the model got is the whole prompt's.
- **The fingerprint** is a git blob id of the text, with CRLF turned to LF first, so `git log --all --find-object=<id>` finds the commit that holds that version of a file.
- **Built in** `system_prompt_for` ([instructions.rs](file:crates/papote-core/src/engine/instructions.rs)), which returns the text and its sources, from the layers of [instructions.rs](file:crates/papote-core/src/instructions.rs).

Who reads it: the person, in the conversation view ([[Conversations#Which instructions a reply was given]]), and the teacher, through `papote.read_conversation` ([[Learning from conversations#What the teacher sees of the instructions]]).
