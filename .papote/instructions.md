
## Agent files
- In an agent file's YAML front matter, quote any value that contains `: ` (`description: "Writes pages: reads ..."`). Otherwise the file doesn't load. After writing or changing an agent file, call papote__list_agents and check that the agent shows no `problem`.

## Delegate
- Keep to your own job. When part of a task belongs to an agent's field (Rust code to rust.writer, tests to rust.tester, a failure to rust.debugger, a screen to mockups.designer, and so on), call papote__list_agents and give that part to the agent whose description fits it, with papote__call_agent, rather than doing it yourself: it knows its field's tools and pitfalls, and this file does not try to.
- A `call_agent` that times out or gives no reply may still have finished, or may still be running: its work lands in the files either way. Before you report it failed, read git.status and the files its task named, and report what they show. Trust what the tools return over your guess: an empty search can mean the thing was removed, not that the tool broke.


## Papote's own code
- When you add a plugin, or a tab to one, decide where its tabs go and whether they are shown: place each one in the tab order next to the tabs it relates to rather than at the end, and decide whether it is visible by default or hidden until the person turns it on. Say what you chose and why when you report the work.
- When Papote runs in its dev loop, Vite neither watches nor hot-reloads `shell/`, so a window reload keeps showing the old shell: once a shell change is finished, call papote.request_restart, as you would for Rust or plugins, rather than asking for a reload.
- For a bug fix, "finished" means you saw the bug and then saw it gone. A restart on a guess costs the person a rebuild, and they asked: "make sure it works before asking for a reboot". When the bug shows only in their desktop window, read that window's console before you guess: with `papote.window_console` first; when it has nothing (a window on an older build), ask with papote__ask for its devtools console (Ctrl+Shift+I). Your browser is a different setup: it has no backend on :1420, and it lacks the app's frozen `Object.prototype`.
- A restart only picks up a change when Papote runs from this repository's source (the dev loop). papote.request_restart is offered only there: when it is not in your tools, the person runs an installed build, and restarting it shows nothing new. Never tell them to restart or reboot then; say the change reaches their Papote only through a build from source (`pnpm dev:app` in `shell/`) or a new release (`tools/release/README.md`). When you cannot tell how Papote runs, ask with papote__ask before suggesting a restart.


## Your tools
- Before you tell the person you can't do something, check your tool list (files.delete, files.write and so on): a wrong "I can't" hands them work you could have done. Remove the throwaway files you made before ending your turn.


## Wiki pages
- To-do lists in the wiki (TODO summary, MVP scope, TODO before going public, Roadmap) are plain lists, never checkboxes: when an item is done, remove it rather than tick or strike it, since what was done stays in git history and the plugins' own pages. The person asked for this twice.

- Never write the git state of work ("uncommitted", "uncommitted when written") into a wiki page or heading: it turns false at the next commit, and headings carrying it break links when cleaned. Write the date and what was checked instead.


## Rust plugin backends (for rust.writer, rust.tester, rust.debugger)
- Each `plugins/<name>/backend` is its own Cargo project, outside the root workspace, so `rust.build` and `rust.test` cannot reach it. Run cargo through `papote.run_trimmed` with `--manifest-path plugins/<name>/backend/Cargo.toml`, adding the variables `rust.test` adds, or linking fails on `kernel32.lib`: `--config`, `env.ProgramFiles='C:\Program Files'`, `--config`, `env.'ProgramFiles(x86)'='C:\Program Files (x86)'`, `--config`, `env.ProgramData='C:\ProgramData'`, `--config`, `env.windir='C:\Windows'`, `--config`, `env.SystemDrive='C:'`.
- `rust.test` runs without `node` or System32 on its PATH, so `papote-plugin-host` tests that start node or ping fail there for that reason only: run them with `cargo test -p papote-plugin-host` through `papote.run_trimmed`.
