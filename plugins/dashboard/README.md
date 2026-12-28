# Dashboard

A page of panels for a workspace: notes, todo lists, the workspace's conversations and small views that other plugins lend. It adds a Dashboard tab with several dashboards per workspace, each a grid of panels you add, resize, move and remove.

Everything is kept in one file of the workspace folder, `.papote/dashboard/dashboards.json`, which a team may share through git.

## Notes

A Note is Markdown shown rendered; the pencil in its head (**Edit text**) changes it. Its links open: `https:` and `http:` addresses in the system's browser, and `[[wiki:Page]]`, `[[file:path]]` and `[[conversation:<id>]]` as link chips. A note is plain text in a shared file: never put a secret in it.

## Conversation panels

Four built-in panels follow the workspace's conversations. Each title opens its conversation. They are read again when a conversation changes (Papote says so, about once a second at most) and when the tab is shown again, never on a timer; they see a conversation's title, state, tags, agent and costs, never what is said in it.

| Panel | Shows | Its setting |
|---|---|---|
| **Needs you** | The conversations waiting on you, last active first, with why: a question, an approval, a turn paused at its cap, or your turn to write | |
| **Working now** | The conversations whose turn runs, with their agent, steps and cost against the turn's allowance | |
| **Spend** | The cost today and over the last 7 days, the 5 that spent most, and the cost cap per turn. A turn counts whole on the day it started; past the 200 most recently active conversations the panel says it counts those only | Top 5 by conversation or by agent |
| **By tag** | The open conversations (not done, not ended) carrying a tag | The tag, asked for until one is set |

## Automated notes

A Note can be written by an agent instead of by hand. **Have an agent write it…**, in the panel's ⋯ menu, opens a form:

- **Title** and **Prompt**: the message each run sends the agent, up to 4,000 characters.
- **Agent**: the agent chip, as in a conversation (agent, provider, model, effort). No approval level is kept: a run is judged by the agent's default approval in the workspace, and whatever would ask the person is refused.
- **When it runs**: only when **Run now** is pressed, every few hours (1 to 168), every day at a set time (HH:MM, this computer's local time), or when Papote starts.

Each run's answer replaces the note's text. The panel shows this computer's last output under one status line, with two icon buttons in its head: **Run now**, and a pencil that opens its prompt and schedule in place of its text.

**It runs only where it was approved.** The prompt, the agent and the trigger are in the shared file, so they reach every teammate; the approval is kept by Papote on each computer. Saving the form, **Run here** or **Run now** approves what the panel shows. A note that came with the file says "Not running on this computer" and shows its prompt and agent; one changed outside Papote asks again. **Turn off on this computer**, in the panel's ⋯ menu, removes the approval and leaves the automation in the file.

**The output stays on this computer**, in `.papote/dashboard/local/`, which git ignores (the plugin writes a `.gitignore` there). Two teammates running the same automation see two answers, and a run never changes `dashboards.json`. **Make it a manual note**, in the form, writes this computer's last output into the shared file as the note's text.

| The status line says | Meaning |
|---|---|
| Not run yet, with the next run | Approved here, no run yet |
| Running since… | A run is going: **Open the run**, **Stop** |
| Updated…, Failed…: why | The last run, with **Open the last run**; a failed run keeps the note's text |
| Skipped at… | A due run was skipped because the previous one was still going |
| Not running on this computer | Not approved here: **Run here**, **Run now** |
| Changed outside Papote | Its prompt, agent or trigger changed since it was approved here |
| Cannot run | Why, with a link: the plugin lacks **Runs agents on its own**, the agent is not in the workspace, the provider is not configured |

## Settings

| Setting | Default | What it limits |
|---|---|---|
| Most dashboards in a workspace | 9 | |
| Most panels on a dashboard | 12 | |
| Largest saved setting of one panel | 16 KB | A note's text, a todo list, an automation's prompt |
| Largest output of an automated note | 32 KB | A longer answer fails the run; it is never cut |

## Permissions

| Permission | Why |
|---|---|
| `files.write:${workspace}/.papote/dashboard` | `dashboards.json`, and the automated notes' outputs in `local/` |
| `capability:automation` (**Runs agents on its own**) | Lets Papote run an automated note's agent on its trigger; without it the notes are shown and cannot run |
| `capability:conversations.read` (**Sees this workspace's conversations**) | The conversation panels' list (`conversation.list`): titles, states, tags, agents and costs, never what is said; without it they say so |

## Build and test

From this folder: `pnpm build` (the view with esbuild, the backend as a WebAssembly component), `pnpm typecheck`, `pnpm test` (vitest, then `cargo fmt --check` and `cargo test` for the backend), `pnpm lint` (clippy). The view resolves `@papote/plugin` from its `dist/`: build `packages/plugin` first.
