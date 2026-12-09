# Papote

The Rust crates are in `crates/` (server, core, Tauri app), the SolidJS shell in `shell/`; the design lives in `.papote/wiki/` and `.papote/design/`. What each slice holds and what is built of it is under `## Build order` in `.papote/wiki/project/mvp-scope.md`: read that section for "what's left on slice N" rather than searching the repository.

## Code

- Rust work goes to `rust-engineer`, the SolidJS shell and packages to `ts-engineer`, plugins under `plugins/` (manifest, component, views, cards, agents) to `plugin-writer`. These are Papote agents, in `.papote/agents/`.
- The wiki under `.papote/wiki/` is the specification; the agents read it before writing.
- A small change (a few lines, styling, one file, a known fix) goes to its agent with `model: "claude-sonnet-5-5"` in `call_agent`; keep Opus for features, bugs not yet understood and reviews.
- Before starting an Opus `call_agent`, read the 5-hour window: `curl -s localhost:8080/system/llm`, `subscription.windows`, `five_hour` `usedPercent` (`resetsAt` in seconds). An Opus feature burns about 7% of it in eight minutes, and a call cut off at 100% leaves half-written, untested files. From 80%, run only the Sonnet calls and tell the person when the window resets instead of starting the Opus one.
- Calls that do not need each other's results run at once, in the same message (up to four), not one after another: the mockup and wiki updates alongside the build, not after it.
- One `call_agent` task holds one feature, or a fix list of a few items. A task that bundles several (five Slice 2 features, a whole plugin, every review item of an area) runs its agent past 300k tokens of context, and each of its 200 to 350 tool calls rereads all of it: $10 to $20 a call. Split it by feature: at once when the parts touch different files, one after another when they share them. A build-order stage or step (log widget L2, Git G1 step 2) is a bundle when it lists several features: split it the same way.
- A change to any `package.json` (a new plugin or package, a dependency added or removed) runs `pnpm install` at the root and includes `pnpm-lock.yaml` in the same change: the Runner's build installs with `--frozen-lockfile`, so a stale lockfile stops Papote from booting. If the install is refused (network, the trust policy), do not move on: end your report with "Papote will not boot until `pnpm install` runs at the root", and why it failed.
- Stop only processes you started, by the PID you got when starting them or by the port they listen on (e.g. Vite's 1420), with `taskkill /PID <pid> /T /F`. Never by name or command-line match (`node`, `dev.mjs`, `Get-Process node | Stop-Process`, `taskkill /IM node.exe`): the running `papote-app` and its dev scripts are Node processes too, and killing them ends every conversation.

## Visual changes

- A change to the app that departs from the wiki or the mockups updates them in the same task, by `papote-wiki-writer` and `mockups.designer`: do not ask whether to; the answer is always yes.
- A new look described in words (a logo, an icon, a loader, an animation) is drawn by `mockups.designer` first, at the sizes it will be shown, and built only once the person has approved it: a look is judged by seeing it, and one built straight into the logo, icon and loader gets rolled back whole.
- When the person says a visual fix did not work, find where what they see comes from (the built app, the taskbar, the Tauri window) before changing the drawing again. The taskbar icon is what `crates/papote-app/src/window_icon.rs` loads from the built exe, so checking the icon files proves nothing.
- To see the app yourself (a colour the person asks about, a check after a build), `localhost:1420` is no use while `papote-app` runs: it stays on "Starting the server…". Start your own copy, `PAPOTE_VITE_PORT=1430 node shell/scripts/papote-dev.mjs` in the background, `open` `http://127.0.0.1:1430/w/dev/<tab>`, then stop it by its PID.

## Conversations

- An agent you start with `call_agent` shares your conversation, so its `close_conversation` closes yours. Start every `call_agent` task with: "You are running as another agent's subagent: do not call close_conversation." When a conversation was closed and you did not close it, a called agent did: say so, rather than promise not to close it yourself.
- A reply that leaves decisions to the person (a spec's open questions, the options for a failing scan) asks them with the question tool in that turn, up to four at a time, rather than listing them in prose for the person to ask about. A turn that answers the person's question is the exception: answer it, and ask in the next turn.

## Wiki

- Wiki pages (`.papote/wiki/`, indexed by `.papote/wiki.json`) are written by `papote-wiki-writer`, with the wiki tools.

## Mockups

`check` validates the markup only; it does not catch layout bugs (overlapping rows, a see-through dropdown). Before reporting a visual change as done, look at the page in the `browser` plugin. Pages are fragments that the Mockups tab assembles, so the browser cannot open them directly:

1. Concatenate `<!doctype html><html><head><meta charset="utf-8"><style>html,body{height:100%;margin:0}`, the mockup's `styles.css`, `</style></head><body>`, the page's `.html` and `</body></html>` into a file in a temp folder. Without that first rule a page whose `.app` fills the viewport screenshots blank. Remove `hidden` from the element you need to see open, and only that one: unhiding all of them brings up a page-wide scrim.
2. Serve that folder with a few lines of Node (`http.createServer` + `fs.readFile`); Python is not installed here. Give Node the Windows path (`cygpath -m /tmp/x`): it reads Git Bash's `/tmp` as `C:\tmp`.
3. `open` it with the `browser` tools at the width in question, `screenshot` it, then stop the server by its PID.

Clicks that switch the page's state do not work in that copy: ask the person to try those in the Mockups tab.
