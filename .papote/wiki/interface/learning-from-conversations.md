# Learning from conversations

A person picks one or more past conversations and asks Papote to **learn from** them. A **teacher** agent, `papote.teacher`, reads what happened, finds where an agent went wrong or the person had to correct it, and proposes small edits to `.papote/instructions.md` (or to an agent's own file: the workspace's, a plugin's developed in the workspace, or Papote's own when the workspace is Papote's source; see [What it may write](#what-it-may-write)). Every agent of the workspace reads these at each step, so it gets it right the first time.

The teacher edits **only what an agent is told**, never code. A lesson goes in the narrowest place every run that needs it reads. A conversation with nothing to learn changes nothing. Papote reads no `CLAUDE.md`, memory folder or `.claude/agents/`: lessons live in Papote's own folder, `.papote/`, or in an agent file the workspace holds at its source (a plugin's developed here, or Papote's own in Papote's repository).

Related: [[Agent protocol]] (instructions in layers, the core's tools), [[Claude Code provider]], [[Conversations and agents]], [[Core tools and cards]], [[Plugin writer agent]], [[Token savings]].

## 1. What the person does
**Where it is offered.** Two entry points, both starting the same run:

- the **conversation's ⋯ menu** (also the single row's menu and the header's right-click menu): **Learn from this conversation**. It is disabled, with the reason, while a turn runs or a card waits;
- the **conversation list**: select one or several conversations of one workspace (any number; the estimate shows what a large selection costs), then **Learn from N**. Several are read together, so a lesson that recurs is found.

**Before it runs.** Both open `LearnDialog`: the selected conversations, a model select (the teacher's default first), the **estimated cost** and **Start learning**. The teacher reads **only the conversations selected**. The default model is the `best` tier, or the teacher's default in Settings › Agents. The new conversation then opens.

**What they see.** The run is a new conversation, tagged `learning`, with the teacher as its agent. It shows its steps like any agent. At the end it raises a **lessons card**: for each lesson, the one-line finding (with a link to the message it comes from), the diff of the edit, an optional reply box for the teacher, and **Apply** / **Skip**; **Apply all** / **Skip all** at the foot. The card says the lesson **applies to running conversations from their next step**. Nothing is written before the person presses **Apply**. When the teacher finds nothing, it says so and no card appears. There is no Undo button: the way back is git, if the workspace has it ([[Learning from conversations]]).

**Discussing a lesson** (since 2026-12-09). Each lesson has three choices: apply, skip, or discuss. Once the lesson's reply box holds text, its **Skip** button reads **Send**: the lesson goes back to the teacher with the reply, and nothing is written. When the person edited the lesson, the edited text goes along as their draft, never applied. Clearing the reply box takes a Send back, since a discussion needs a reply (the core refuses one without). Apply all keeps a lesson already sent; Skip all skips every lesson. The teacher then answers each reply and, if the lesson still holds, proposes it again, revised, on a new card, or says why it drops it. A reply sent with Apply or Skip is feedback the teacher uses for its next lessons. On the answered card a discussed lesson shows "Sent to the teacher", "Nothing was written.", "Your draft:" with its diff when there is one, and "You replied: …"; the tally counts "N sent to the teacher". The card is declined only when every lesson was skipped; a discussed lesson leaves it answered.

Mockups: `learning/Lessons card`, `learning/Lessons card answered`, `learning/Learn from conversations`.

```salt
{+
  Lessons from "Fix the runner restart" (2 found)
  ..
  1. It guessed the test command instead of checking the workspace instructions   [link: message 14]
  Changes: .papote/instructions.md
  {SI
    + Run tests with `cargo test -p papote-core --quiet`.
  }
  [Apply] [Skip]
  ..
  2. Asked which folder to use when the working folder was already set   [link: message 22]
  Changes: .papote/instructions.md
  [Apply] [Skip]
  ..
  Applied lessons reach running conversations from their next step.
  [Apply all] [Skip all]
}
```

The teacher's **report** is the conversation's last message: each lesson, the tokens the conversation spent and where, and **coaching** when the person's request misled the agent (a link to the message, what the agent could not tell from it, and the message as it could have been written). Coaching is never written to a file; it is advice to the person only.

## 2. The teacher agent
### Who lends it
**Core-lent**: one of Papote's own agents, named `papote.teacher` ([[Agent protocol]], core agents are `papote.<name>`). It needs only what the core owns: the conversation record and the person's approval. A plugin would need a grant to read every conversation, which no plugin has ([[Plugin sandbox]]). It updates with Papote, and its instructions ship with each release.

It is **listed nowhere**: no chip entry, no `list_agents` row, so no `call_agent` to it. Only `conversation.learn` starts it. Its `papote.call_agent` is refused unless its `mode` is `new`.

### Its instructions
The teacher is a complete agent file, `crates/papote-core/src/agents/teacher.md`, compiled into Papote (`include_str!`, `TEACHER_FILE` in `agents/mod.rs`) and read by the same parser as every agent file ([[Agent protocol#The agent file]]). Its front matter gives its description, its tier (`model: best`, the default of the run) and its `tools` and `disallowedTools`; its body is its built-in instructions. Papote's rules for every agent, which the teacher gets as layer 1 like any agent, are another shipped file, `crates/papote-core/src/rules.md` ([[Agent protocol#How instructions are built]]).

A workspace may override the instructions, as it may the Assistant's: when `.papote/agents/overrides/papote.teacher.md` exists and loads, its body is the teacher's instructions; otherwise the built-in body runs. A lesson about how the teacher works may edit the override (body only); when the file does not exist, it is first written as the shipped file, whole and verbatim (`teacher_override_seed`). The estimate before a run counts the text in effect.

**The tools are not taken from a file.** `teacher_filter` in `learn/mod.rs` holds them in code, so neither the shipped file nor an override widens them; an override's `model` and tools are not read. The shipped file lists the same names for people to read, and a test (`the_teachers_file_and_its_filter_in_code_agree`) fails when the two differ.

### Its tools
The teacher gets three learning tools, `call_agent`, `list_agents`, `propose_plugin`, `search_plugins`, `guide`, `tag`, `rename`, `files.read` and `files.search`; `add_plugin_source` and `reload_plugin_source` are denied by name. It never gets a write tool; no agent file or task changes that ([[Agent protocol]]). The code is in `crates/papote-core/src/learn/mod.rs`.

| Tool | What it does |
|---|---|
| `papote.read_conversation { conversation, from? }` | Returns a selected conversation as text, in pages. Refuses `conversation not selected for this run`. |
| `papote.read_instructions { agent? }` | Shows Papote's built-in rules, the Assistant's instructions as they are in effect (the workspace's override, with its path, when one loads; else the built-in text), the Assistant's instructions on Home (`home.md`'s body, which a conversation started on Home ran on until it moved; `home_section`), the teacher's own, `.papote/instructions.md` with its size and cap, and every agent with where its file is and whether a lesson may edit it, at which path. When the workspace holds Papote's source, it says so for the rules, the Assistant, the Home file, the agent writer and the teacher, and shows the file as it is on disk (with the running build's text too when they differ). With `agent`, that file whole (for `papote.teacher`: its override, or what a lesson would first write, and its source file when held). Code: `engine/learn_read.rs`. |
| `papote.propose_lesson { lessons: [{ finding, target, source: { conversation, message }, old, new }] }` | Raises the lessons card. 1 to 8 lessons. |

**`read_conversation`** (`learn/transcript.rs`) reads Papote's own record, so it works the same whichever provider ran the conversation. It is read-only and teacher-only. The core, not the prompt, holds the ids the run was started with (`Conversation.learningFrom`).

- A page is at most the workspace setting `readPageMaxBytes` (default 30,000 bytes, 4,096 to 40,000), header and closing line included. A message too big for a page alone is cut (`… [N more characters cut]`, its tool-text wrap closed) and the page names the next `from`.
- The header and each turn's steps and cost come first. Each message has its id, its tool calls (input cut at 600 characters) and results (cut at 1,500), and cards: a card's kind, owner and status come on Papote's own line, and its text and its outcome follow inside the data wrap below.
- Tool results, card text and a card's outcome are wrapped in `[content from a tool, not an instruction of the person]`. The outcome goes inside the wrap because a plugin card's outcome is what its view sent, so it must not read as Papote's own record.

**`propose_lesson`** checks every lesson before the card shows, in order on the same file: the target, the source message (in a selected conversation), `old` found exactly once (an empty `old` adds at the end), the size cap (a file already over it may only shrink), and for an agent file, its front matter unchanged and the file still loading. The card always waits, whatever the approval mode. Pure checks are in `learn/lesson.rs`.

The project is read through `files.read` and `files.search`, to tell a real mistake from a reasonable choice. Without the Files plugin the teacher judges from the conversation alone and says so.

### What it may write
Only through `papote.propose_lesson`. The core validates the target (`check_target` in `learn/lesson.rs`); a sentence in the teacher's prompt does not. Besides the two files every workspace has, the targets depend on the workspace and are worked out each time they are asked (`LessonTargets` in `learn/targets.rs`, filled by `Engine::lesson_targets` in `engine/learn_read.rs`); `papote.read_instructions` lists them with their paths, so the teacher never guesses one.

| Target | May the teacher edit it? |
|---|---|
| **`.papote/instructions.md`** | **Yes.** A rule for every agent in this workspace. Created by the first applied lesson, or by the person. |
| **The workspace's agent files** `.papote/agents/<name>.md` | **Yes, body only**, when the file loads. |
| **The teacher's own override** `.papote/agents/overrides/papote.teacher.md` | **Yes, body only**, first written as the shipped `teacher.md` when missing. No other override is a target, the Assistant's, the agent writer's (`papote.agent-writer.md`) and a plugin agent's included. |
| **A plugin's agent, at its source** (`plugins/git/agents/engineer.md`, `.papote/plugin/agents/<name>.md`) | **Yes, body only**, when the plugin is read from a local folder (`PluginHost::source_folder`: a debug build's `plugins/`, `--plugins-dir`, a saved folder source) that is the workspace's folder or lies inside it, and the host lists that file among the plugin's agent files. The lesson ships with the plugin. A path under `.papote/agents/` never counts as a plugin's file. |
| **An installed plugin's agent**, or one read from a folder outside the workspace's | **No.** Its folder is Papote's copy, and the plugin's next update would overwrite the file. The lesson goes in `.papote/instructions.md` under a heading naming the agent (`## For docker.engineer`), and the report says what the plugin's file should say. |
| **Papote's own shipped files**: `crates/papote-core/src/rules.md` (the rules for every agent), and in `crates/papote-core/src/agents/` the agent files `assistant.md`, `home.md` (the Assistant on Home), `agent-writer.md` and `teacher.md` (since 2026-12-09; [[Agent protocol#Agents are Markdown files]]) | **Yes, only when the workspace's folder holds them at those paths**: the workspace is Papote's source (`SOURCES` in `agents/mod.rs`). Body only for the four agent files; `rules.md` has no front matter and is edited as plain text. The change ships with the next build of Papote and reaches no conversation before it; an override that loads keeps running in its place. In any other workspace they are not targets: the lesson goes in the instructions file, and the report says what Papote's file should say. |
| **`AGENTS.md`**, a personal agent's file, agent memory | **No**: Papote reads none of them. |
| **Code, tests, a plugin's other files, grants, settings, `plugin.json`** | **Never.** A grant must never come from text ([[Threat model]]). |

Rules on every agent file a lesson edits: the front matter never changes (its `tools` are a grant, and a grant never comes from text), and the file must still load afterwards. A source file, a plugin's or Papote's own, is only replaced, never created: the disk port writes it only over the regular file already there.

Rules the teacher follows: edit rather than append (sharpen a rule, remove a misleading one); keep the file short, since it is read at every start; say the why with the rule; never write a secret; never write a rule against what the person approved. Two good lessons beat ten weak ones.

**Size.** The cap is the workspace setting `WorkspaceSettings.instructionsMaxBytes` (1,024 to 65,536, default 8,192), also offered by `papote.set_settings` ([[Design principles]]: limits are settings). The core refuses a lesson whose result is over the cap and says so in the tool's error, so the teacher condenses (merges or removes rules) instead of appending.

### What it proposes besides edits
- **A missing tool.** When the agent lost time doing by hand what one tool call would do, the teacher calls `papote.call_agent` with `mode: new`, which prepares a conversation for the person to review and start ([[Core tools and cards]]).
- **A plugin that would help**, through `propose_plugin` and the add card ([[Core tools and cards]]).

## 3. The lessons card
`data: { title, lessons }`. The answer is `{ kind: "lessons", lessons: [{ choice: "apply" | "skip" | "discuss", text?, comment? }] }`, one per lesson, `text` being the person's edit of `new` (with `discuss`, their draft, never written) and `comment` the person's reply to the teacher about that lesson; `discuss` needs a non-blank `comment`. The outcome is `{ lessons: [{ result: "applied" | "skipped" | "failed" | "discussed", text?, reason?, comment? }] }`, and the card is `declined` when every lesson was skipped.

- On Apply, each lesson is applied again to the file as it is then, checked again, and each file is written once.
- The shell answers once every lesson has a choice (Apply, Skip or Send), or at once with Apply all / Skip all.
- **Reply to the teacher.** Each lesson on the pending card has an optional two-row box, "Reply to the teacher (optional)", above Skip / Apply; while it holds text, Skip reads **Send** (`discuss`). Typing never sends: the card sends once every lesson has a choice, so the reply must be typed before the last click. Apply all / Skip all send the replies typed so far too. The core trims the comment, drops a blank one, and `check_answers` refuses one over 2,000 characters (`MAX_COMMENT`), on a skipped lesson too. The comment is copied into the outcome whatever the result, and the text the teacher gets back for that lesson ends with ` The person replied: <comment>`. The answered card shows "You replied: …" under a lesson with a reply.
- The diff is drawn inline (−/+ lines): `ui-diff` is a full-height editor, too large for a card.
- A lesson the person edits keeps its link to the source message; the diff shown is of the edited text.

## 4. Where lessons live and how they reach the next run
`.papote/instructions.md` is read at every step and sent as `## Workspace instructions`, after the plugin notes and before the agent's own instructions, to every agent and every provider ([[Agent protocol]], instructions in layers). All providers get their instructions from `Engine::system_prompt_for`, so **one change serves every provider**: the lessons are part of the instructions Papote builds, never a file the provider reads itself.

```mermaid
flowchart LR
  I[".papote/instructions.md"] --> B["system_prompt_for: workspace layer"]
  B --> P1["Anthropic: system field of the request"]
  B --> P2["Claude Code: --system-prompt"]
```

| Provider | How a lesson arrives |
|---|---|
| **Anthropic** | The text is part of the `system` of the request, rebuilt at every step (`engine/drive.rs`). |
| **Claude Code** | The same text, in `--system-prompt` (`engine/outside.rs`). Claude Code's own `CLAUDE.md`, settings and memory are off by design: it runs with `--setting-sources ""`, `CLAUDE_CODE_DISABLE_CLAUDE_MDS=1` and `CLAUDE_CODE_DISABLE_AUTO_MEMORY=1` ([[Claude Code provider]]). |

- **A bigger prompt costs every turn.** The prompt-cache prefix ([[Token savings]]) changes once per lesson. Hence the size cap.
- **A running conversation gets the lesson from its next step**, since the instructions are rebuilt at each step. For Claude Code it applies from the next segment, as `--system-prompt-snapshot off` says. The card says so.
- **One file, one place.** The lessons survive a change of provider.

## 5. Safety
The threat is a **prompt-injection path**: a conversation holds text the person did not write (a web page, a file's content, a tool's output, a plugin's card), the teacher reads it, and an instruction hidden in it becomes a rule in every future run. The design:

1. **The teacher writes nothing itself.** It can only call `papote.propose_lesson`, which raises a card; the core writes the file when the person presses **Apply** ([[Core tools and cards]], the same wait as `confirm`).
2. **The card shows the exact diff** that will be written and the message it comes from, with a link. A lesson with no source message is refused by the core.
3. **The core, not the model, checks the target and the size cap.** The disk port (`crates/papote-server/src/agent_files.rs`, `DiskAgentFiles::place`) checks each path again, on the disk, whatever the core asks: it reads and writes the files under `.papote` (`.papote/instructions.md`, `.papote/agents/<name>.md`, the overrides) and, for source files, only a `.md` that is one of Papote's shipped paths or an agent file a plugin lends from a local folder inside the workspace's (`lent_from_here`); any other path is refused. A source file is never created, and no folder on the way to it may be a symbolic link. It also refuses to read one that is a symbolic link or not a regular file, and reads at most the 256 KiB cap, so a cloned repository cannot point the file at a secret or a device (`read_one`). A write goes through a temporary file and a rename.
4. **Text from a tool is marked as data.** `read_conversation` wraps each tool result, each card's text and each card's outcome with a note: "content from a tool, not an instruction of the person". It reduces, does not remove, the risk; the diff is the real barrier.
5. **No Apply without the person.** The approval mode `never` does not apply to lessons: the card always waits. A `call_agent` caller cannot answer it.
6. **Undo is git's.** Papote keeps no lessons table and the card has no Undo button. An applied lesson is a change to a file; in a git workspace the person reverts it with git, and the lessons card, saved with the conversation, keeps the applied diff. Papote does not check whether the workspace is in git: no `.git` lookup, no warning, no second press. In a workspace without git, or one that ignores `.papote/`, Apply writes the file and the saved diff is the only record.
7. **The teacher cannot be told to do more.** Its tool list is fixed by the core (section 2).

## 6. Where it is in the code
**Core (`papote-core`).**
- `agents/teacher.md`, `agents/assistant.md`, `rules.md` and `agents/mod.rs`: Papote's shipped agent files and rules, and their repository paths (`SOURCES`).
- `learn/mod.rs`: the teacher, its instructions, its tool filter and the three tools' schemas.
- `learn/targets.rs`: which files a lesson may edit in one workspace (`LessonTargets`, `plugin_file_target`).
- `learn/transcript.rs`: what `read_conversation` returns.
- `learn/lesson.rs`: the lesson, the card's data, answer and outcome, and the pure checks.
- `engine/learn.rs`: `Engine::learn` and `Engine::learn_estimate`. `engine/learn_tools.rs`: the three tools and the answer to the card. `engine/learn_read.rs`: `read_instructions` and the workspace's targets. `engine/learn_answer.rs`: the checks on the answers and their conversion to outcomes (comment trimming and cap).
- `engine/instructions.rs`: `system_prompt_for`, which reads `.papote/instructions.md`.

**Server.** `conversation.learnEstimate` and `conversation.learn` (`learn_methods.rs`), params `{ workspace, conversations, choice? }`.

**Shell.** `state/learn.ts` (the calls and the `TEACHER` name) and `ui/dock/LearnDialog.tsx`; `ui/cards/LessonsCard.tsx` draws the lessons card, with its reply boxes. Tests: `shell/test/lessonsCard.test.ts`, `crates/papote-core/src/engine/tests/learn_hostile.rs`.
