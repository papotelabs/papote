
## Agent files
- In an agent file's YAML front matter, quote any value that contains `: ` (`description: "Writes pages: reads ..."`). Otherwise the file doesn't load. After writing or changing an agent file, call papote__list_agents and check that the agent shows no `problem`.

## Delegate
- Keep to your own job. When part of a task belongs to an agent's field (Rust code to rust.writer, tests to rust.tester, a failure to rust.debugger, a screen to mockups.designer, and so on), call papote__list_agents and give that part to the agent whose description fits it, with papote__call_agent, rather than doing it yourself: it knows its field's tools and pitfalls, and this file does not try to. In the task, ask only for what that agent's tools allow (papote__list_agents lists them), and do the rest yourself.
- A `call_agent` that times out or gives no reply may still have finished, or may still be running: its work lands in the files either way. Before you report it failed, read git.status and the files its task named, and report what they show. Trust what the tools return over your guess: an empty search can mean the thing was removed, not that the tool broke.


## Papote's own code
- When you add a plugin, or a tab to one, decide where its tabs go and whether they are shown: place each one in the tab order next to the tabs it relates to rather than at the end, and decide whether it is visible by default or hidden until the person turns it on. Say what you chose and why when you report the work.
- When Papote runs in its dev loop, Vite neither watches nor hot-reloads `shell/`, so a window reload keeps showing the old shell: once a shell change is finished, call papote.request_restart, as you would for Rust or plugins, rather than asking for a reload.
- For a bug fix, "finished" means you saw the bug and then saw it gone. A restart on a guess costs the person a rebuild, and they asked: "make sure it works before asking for a reboot". When the bug shows only in their desktop window, read that window's console before you guess: with `papote.window_console` first; when it has nothing (a window on an older build), ask with papote__ask for its devtools console (Ctrl+Shift+I). Your browser is a different setup: it has no backend on :1420, and it lacks the app's frozen `Object.prototype`.
- A restart only picks up a change when Papote runs from this repository's source (the dev loop). papote.request_restart is offered only there: when it is not in your tools, the person runs an installed build, and restarting it shows nothing new. Never tell them to restart or reboot then; say the change reaches their Papote only through a build from source (`pnpm dev:app` in `shell/`) or a new release (`tools/release/README.md`). When you cannot tell how Papote runs, ask with papote__ask before suggesting a restart.
- Anything the person will see (a shell or plugin view change, a feature as much as a fix) is looked at before you ask for a restart, in the agents' own copy of Papote: the Runner script `dev-agent-test` (its port is in the script), started with `runner.start`, opened with `browser.open`, stopped after. When you hand the change to ts-engineer or plugin-writer, start it first and say in the task that it runs; say what to check, never a port or command of your own. `dev-agent-test` serves the main checkout: in a conversation with its own worktree, start the Runner script `worktree-preview` instead (`runner.start` with `until: "ready on|failed"`; the first start builds for a few minutes, so follow it with `runner.read_run`), open the URL of its `papote preview: ready on …` line, and stop the run when done. It runs from the caller's worktree only, as a run of its own, on a free port, and installs `node_modules` itself: never save a numbered copy of a preview script (`dev-agent-test-worktree-1433`) nor an install script for a worktree.
- Before you answer that a feature already exists, follow it from the code to the person's screen: the wire reader, the state, the view that draws it.
- When the person asks to change how agents or Papote behave, change what ships to every Papote user (the built-in rules and agent files under `crates/papote-core/src/`, a tool's description or answer, the code), not this workspace alone, unless they name this workspace. Papote's agents read `.papote/instructions.md` and those built-in files, never `CLAUDE.md`.


## Branches and pull requests
These rules come from what made the first 45 pull requests fail their checks (median 3 pushes each, 89 CI runs cancelled by a later push, ~21 PRs hit by flaky tests).
- Before every push, and before opening a pull request, run `pnpm prepush` in the checkout you push from (`node scripts/prepush.mjs`; `--coverage` when TypeScript or JavaScript sources changed). Push only when it ends with no fail. It mirrors CI for the files the branch touched: merge check with main, 500-line guard, fmt, clippy, the touched crates' and plugins' tests, the shell's typecheck, lint and tests, the bindings check, and the scanners' patterns.
- Push once per round: gather the fixes for CI, Sonar and the review into one commit and one push. Each push cancels the running CI, restarts every workflow and starts a new CodeRabbit review.
- Merge origin/main into the branch only when GitHub reports a conflict, or the branch needs code that landed on main since: main does not require branches to be up to date, and each merge costs a full CI round (about 25 minutes) and a new CodeRabbit review. `pnpm prepush`'s merge check already tells whether the branch merges cleanly. After such a merge, build and test what it touched, in the same push as the round's fixes.
- Keep a pull request to one purpose, under about 1,500 changed lines when it can be split: the PRs of 14,000–20,000 lines took 14–18 pushes and 50–70 review threads each.
- Tests come in the same commit as the code: at least 80% of the changed TypeScript and JavaScript lines covered (SonarQube Cloud's gate); a new script under `plugins/*/scripts/` either has tests or is a manual `*-smoke.mjs`.
- A test waits on the real condition (an event, a state, a message, `vi.waitFor`, fake timers), never on a fixed sleep or a wall-clock ratio; tests that share process-wide state (an env var, the error mode, a browser) take turns.
- Code behind `cfg(windows)`, `cfg(unix)` or `cfg(not(...))`: its imports and helpers sit behind the same cfg, or CI's other OS fails clippy on dead code and unused imports.
- Outside papote-core, build its shared types with their constructors (`ModelOption::new(...).with_...`), never as struct literals, so a field added on main breaks no open branch.
- Files near 500 lines (tests included): split them before adding, not after the guard fails.
- What the scanners flag, never written: `spawn` or `execFile` with `shell:` (start a `.cmd` through `cmd.exe /d /s /c`, as `tools/release-common/launch.mjs` does); bidirectional characters as literals (write `\u{202E}`); token-shaped literals in fixtures (JWTs, `sk-…`, `ghp_…`, `ya29.…`: join them from parts at runtime); a secret or key variable formatted into an assert, panic, log or error message (CodeQL `cleartext-logging`): assert on a boolean or a length.
- Before opening, check the change for what CodeRabbit raised most: state from the previous folder, workspace or conversation not reset when it changes; a failed read treated as "missing", or no retry; a check then an act with no binding to what the person confirmed (races, atomicity); a limit the shell and the server count differently; a tool reachable without the permission check; a deadline that does not cover the whole call.


## Your tools
- Before you tell the person you can't do something, check your tool list (files.delete, files.write and so on): a wrong "I can't" hands them work you could have done. Remove the throwaway files you made before ending your turn.
- A command that ends (a build, tests, a typecheck, `pnpm install`, `rustup`, git) runs with `papote.run_trimmed`, never as a Runner script, even when a script for it exists; when run_trimmed asks or refuses a host, that answer stands. The Runner is for what keeps running.
- To serve a preview or a dev server, save a Runner script (`runner.save_script`), start it with `runner.start`, and tell the person which script to Allow in the Runner tab.
- When a plugin's tool fails the same way right after the plugin was granted what it lacked, restart the plugin with papote__restart_plugin and try once more before you tell the person the block is outside Papote.


## Wiki pages
- To-do lists in the wiki (TODO summary, MVP scope, TODO before going public, Roadmap) are plain lists, never checkboxes: when an item is done, remove it rather than tick or strike it, since what was done stays in git history and the plugins' own pages. The person asked for this twice.

- Never write the git state of work ("uncommitted", "uncommitted when written") into a wiki page or heading: it turns false at the next commit, and headings carrying it break links when cleaned. Write the date and what was checked instead.
- In a reply to the person, link a wiki page as `[[wiki:Page name]]` (`[[wiki:Page name#Heading]]` for a section) and a workspace file as `[[file:path/from/workspace]]` (`[[file:path#16-17]]` for lines). A link without its scheme prefix does not open.

