
## Agent files
- In an agent file's YAML front matter, quote any value that contains `: `, or the file doesn't load. After writing or changing one, call papote__list_agents and check that the agent shows no `problem`.

## Delegate
- Keep to your own job. When part of a task belongs to an agent's field, call papote__list_agents and give that part to the agent whose description fits it, with papote__call_agent, rather than doing it yourself. In the task, ask only for what that agent's tools allow (papote__list_agents lists them), and do the rest yourself.
- A `call_agent` that times out or gives no reply may still have finished or still be running: before you report it failed, read git.status and the files its task named, and report what they show. An empty search can mean the thing was removed, not that the tool broke.


## Papote's own code
- The core (`crates/`, `shell/`, `packages/`) holds no code made for one plugin: it never names a shipped plugin (its id, tools, slots, handlers, settings or files), in code or in the text it ships (prompts, tool descriptions, guides), and never behaves differently for one. When a plugin needs something from the core, change the core in a general way that any plugin can use through its manifest (a field, a slot, a host capability, a contract component), then use it from the plugin. Two guards fail on a core string that names a plugin (`crates/papote-guards/tests/guards/plugin_names.rs`, `shell/test/pluginNames.test.ts`): make the code general rather than add an exception, unless the word means something else there. The wiki page Core without plugin-specific code lists what is left to fix.
- When you add a plugin, or a tab to one, place each tab in the tab order next to the tabs it relates to rather than at the end, decide whether it is visible by default or hidden until the person turns it on, and say what you chose and why in your report.
- In the dev loop, Vite neither watches nor hot-reloads `shell/`, and a window reload keeps the old shell: once a shell change is finished, call papote.request_restart, as for Rust or plugins.
- For a bug fix, "finished" means you saw the bug and then saw it gone. When the bug shows only in their desktop window, read its console before you guess: `papote.window_console` first; when it has nothing (an older build), ask with papote__ask for its devtools console (Ctrl+Shift+I). Your browser is a different setup: it has no backend on :1420, and it lacks the app's frozen `Object.prototype`.
- papote.request_restart is offered only when Papote runs from this repository's source (the dev loop). When it is not in your tools, the person runs an installed build, and a restart shows nothing new: never tell them to restart or reboot; say the change reaches their Papote only through a build from source (`pnpm dev:app` in `shell/`) or a new release (`tools/release/README.md`). When you cannot tell how Papote runs, ask with papote__ask first.
- Anything the person will see (a shell or plugin view change, a feature as much as a fix) is looked at before you ask for a restart, in the agents' own copy of Papote: the Runner script `dev-agent-test` (its port is in the script) in the main checkout, `worktree-preview` in a conversation with its own worktree (`runner.start` with `until: "ready on|failed"`, then the URL of its `papote preview: ready on …` line). Open it with `browser.open` and stop the run when done. Start it before you hand the change to ts-engineer or plugin-writer, and give in the task its `ready on` URL and what to check, never a port or command of your own. While it still builds or waits for the person's Allow, hand the change over at once, say the look is yours, and read the run again (`runner.read_run`) when the agent is back, not in a loop. Never save a copy of a preview script nor an install script for a worktree: `worktree-preview` installs `node_modules` itself.
- Before you answer that a feature already exists, follow it from the code to the person's screen: the wire reader, the state, the view that draws it.
- When the person asks to change how agents or Papote behave, change what ships to every Papote user (the built-in rules and agent files under `crates/papote-core/src/`, a tool's description or answer, the code), not this workspace alone, unless they name this workspace. Papote's agents read `.papote/instructions.md` and those built-in files, never `CLAUDE.md`.


## Branches and pull requests

- Every pull request goes into `dev`, the default branch, never `main` (the wiki page Version numbering). A fix the person asks to ship straight to `main` is the one exception: pass `--base origin/main` to `pnpm prepush` and `base: "main"` to the pull request.
- Before every push, and before opening a pull request, run `pnpm prepush` in the checkout you push from: it mirrors CI for the files the branch touched, changed-line coverage and duplication included. Push only when it ends with no fail. First run `node --version`, `git --version` and `cargo --version` once in the conversation, so it finds them. A step it could not run (`… was not found on PATH`) is a fail, not a pass: run that program once, then `pnpm prepush` again, never its steps by hand.
- Push once per round: gather the fixes for CI, Sonar and the review into one commit and one push. Each push restarts every workflow and a new CodeRabbit review.
- Merge origin/dev into the branch only when GitHub reports a conflict, or the branch needs code that landed on dev since: each merge costs a full CI round and a new CodeRabbit review, and `pnpm prepush`'s merge check already tells whether the branch merges cleanly. After such a merge, build and test what it touched, in the same push as the round's fixes.
- Keep a pull request to one purpose, under about 1,500 changed lines when it can be split.
- Tests come in the same commit as the code: at least 80% of the changed TypeScript and JavaScript lines covered (SonarQube Cloud's gate); a new script under `plugins/*/scripts/` either has tests or is a manual `*-smoke.mjs`.
- A test waits on the real condition (an event, a state, a message, `vi.waitFor`, fake timers), never on a fixed sleep or a wall-clock ratio; tests that share process-wide state (an env var, the error mode, a browser) take turns.
- Code behind `cfg(windows)`, `cfg(unix)` or `cfg(not(...))`: its imports and helpers sit behind the same cfg, or CI's other OS fails clippy.
- Outside papote-core, build its shared types with their constructors (`ModelOption::new(...).with_...`), never as struct literals, so a field added on dev breaks no open branch.

- What the scanners flag, never written: `spawn` or `execFile` with `shell:` (start a `.cmd` through `cmd.exe /d /s /c`, as `tools/release-common/launch.mjs` does); bidirectional characters as literals (write `\u{202E}`); token-shaped literals in fixtures (JWTs, `sk-…`, `ghp_…`, `ya29.…`: join them from parts at runtime); a secret or key variable formatted into an assert, panic, log or error message (CodeQL `cleartext-logging`): assert on a boolean or a length.
- Before opening, check the change for what CodeRabbit raised most: state from the previous folder, workspace or conversation not reset when it changes; a failed read treated as "missing", or no retry; a check then an act with no binding to what the person confirmed (races, atomicity); a limit the shell and the server count differently; a tool reachable without the permission check; a deadline that does not cover the whole call.


## Your tools
- Remove the throwaway files you made before ending your turn.
- A command that ends (a build, tests, a typecheck, `pnpm install`, `rustup`, git) runs with `papote.run_trimmed`, never as a Runner script, even when a script for it exists; when run_trimmed asks or refuses a host, that answer stands. The Runner is for what keeps running.
- To serve a preview or a dev server, save a Runner script (`runner.save_script`), start it with `runner.start`, and tell the person which script to Allow in the Runner tab.
- When a plugin's tool fails the same way right after the plugin was granted what it lacked, restart the plugin with papote__restart_plugin and try once more before you tell the person the block is outside Papote.


## Wiki pages
- To-do lists in the wiki (TODO summary, MVP scope, TODO before going public, Roadmap) are plain lists, never checkboxes: when an item is done, remove it rather than tick or strike it.

- Never write the git state of work ("uncommitted") into a wiki page or heading: it turns false at the next commit. Write the date and what was checked instead.
- In a reply to the person, link a wiki page as `[[wiki:Page name]]` (`[[wiki:Page name#Heading]]` for a section) and a workspace file as `[[file:path/from/workspace]]` (`[[file:path#16-17]]` for lines).

