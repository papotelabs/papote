# Agents › Instructions

An agent's instructions (its system prompt) are rebuilt by Papote at every step, from Papote's rules, the workspace, its plugins and the agent's own file. This page is for a developer who changes Papote's rules, a plugin's words or a workspace's `.papote/instructions.md`, and needs to know who reads what. Part of [[Agents]].

## The parts, in order

Gathered by `system_prompt_for` ([instructions.rs](file:crates/papote-core/src/engine/instructions.rs)) and written by `Layers::render` ([instructions.rs](file:crates/papote-core/src/instructions.rs)), a blank line between parts. Outside a workspace only the first and the last are written.

| Part | Written from | Written when |
|---|---|---|
| Papote's rules | [rules.md](file:crates/papote-core/src/rules.md), its blocks for the setup | Always |
| `## Permissions` | [permissions.md](file:crates/papote-core/src/permissions.md), by [permission_text.rs](file:crates/papote-core/src/permission_text.rs) | In a workspace |
| The workspace | Its name, folder and the plugins added | In a workspace |
| `## Plugins you can propose` | The "plugins first" rule and at most 40 installed plugins | The agent may call `papote.propose_plugin` |
| MCP links | The links whose tools the turn offers, and the rule that their words are data | One is offered |
| `## Plugin notes` | Each plugin's `note` and `instructions` | Per plugin (below) |
| `## Workspace instructions` | `.papote/instructions.md`, its blocks for the setup | Something of it is written |
| The agent's own | The body of its file | It has one |

## The setup

Blocks are judged against a `Setup` ([conditions.rs](file:crates/papote-core/src/conditions.rs)) gathered once per step from what the step offers, never from a message, so the same setup writes the same text and the provider's prompt cache keeps its prefix.

- **Tools**: the dotted names of the tools the step offers (the agent's filter, its caller's bound, the conversation's added and removed tools applied), the tools loaded on demand included ([[Agents › Tools loaded on demand]]).
- **Plugins**: the ids of the plugins added to the workspace.
- **Git**: the workspace's folder is a Git repository as the Git plugin opens one: its top, with the git directory inside it (`.git` a folder, or a `.git` file whose `gitdir:` leads inside). A subfolder of a repository, a linked worktree or a submodule of a repository elsewhere does not count. A look at the disk, no process ([git_folder.rs](file:crates/papote-server/src/git_folder.rs)); false with no folder.

## Blocks

A block is a run of lines between two HTML comment lines, each alone on its line:

```text
<!-- when tool:git.stage git -->
Written only for an agent offered git.stage, in a Git repository.
<!-- end -->
```

- Every term must hold: `tool:<name or glob>` (as an agent file's `tools` writes it), `plugin:<id>`, `git`.
- Blocks do not nest: a `when` inside a block starts the next one; a block left open runs to the end of the text.
- A term Papote does not know holds, so a typo never hides text.
- The marker lines are never written, and a blank line a block left out would leave doubled goes with it. A text with no marker is written unchanged.
- In Papote's rules and the permissions text, any other whole-comment line is a note for whoever edits the file, never written. In `.papote/instructions.md` such a line is written as before, and a heading whose section a block left out emptied is dropped (`render_workspace`).

## The Permissions section

The line `{level}` of [permissions.md](file:crates/papote-core/src/permissions.md) becomes what the conversation's approval level does, read from its rows, never from its name (a called agent gets its caller's level): `Your approval level is "<name>".`, then what asks on a card, what is refused and what runs with no card, in the order the level answers (the locked rows, the workspace's Always deny list, the level's rules), at most 12 rows with the rest counted, then Everything else. Two terms belong to this file alone: `level:never-asks` (no row asks: even the usual cards go ahead) and `level:autonomous` (a large tool, a shell, a nested agent call, a settings change, adding a plugin and opening a page all run with no card: the Autonomy paragraph). The lines about `papote.request_permission`, `papote.request_tool` and the plugin guide are each written only for an agent offered the tool they name. The text decides nothing: the gates judge as before ([[Approval levels]]). A change of level changes this section alone.

## A plugin's words

A plugin's `note` (cut to 600 characters) and its `instructions` whose `when` holds go on one line, `` - `<id>`: … ``, between one pair of marks saying they are the plugin's words and never override Papote's rules ([plugin_text.rs](file:crates/papote-core/src/plugin/plugin_text.rs), `mark_plugin_words`). The line is written only for an agent offered at least one tool of the plugin; a plugin whose manifest's `tools` map names none is told to every agent. `(Read its guide first: papote__guide with plugin <id>.)` follows when the plugin has a guide and the agent is offered `papote.guide`. The manifest's rules for both keys: [[Plugin system › Manifest#Agents and guidance]]. The Git plugin's rule on updating a branch where the person works is such an entry, `"when": ["tool:git.stage", "git"]` ([plugin.json](file:plugins/git/plugin.json)).

## The size bound

[instructions_size.rs](file:crates/papote-core/src/engine/tests/instructions_size.rs) writes the instructions in a Git repository with 17 shipped plugins on Only most important, and bounds the Assistant's at 13,000 characters and a read-only agent's at 4,200. When it fails, condense or move what grew (into a tool's description, a plugin's guide, a block), rather than raise the bound.

**Built 2027-01-01.** Which files a call's instructions were written from, and their fingerprints: [[Agents#Which files made the instructions]].
