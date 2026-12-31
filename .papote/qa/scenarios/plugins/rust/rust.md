---
name: Rust
script: worktree-preview
tags: [plugin, rust]
proposedBy: agent
---
## Goal
Check what the Rust plugin shows without a tab of its own: its settings, the Rust diagnostics Dashboard panel, the four Rust agents, and rust-analyzer's help in the Files editor.
## Steps
1. Start worktree-preview and open its URL; open a workspace that has a Cargo.toml (the repository itself) and its Settings > Plugins > Rust page.
2. Check the settings show 'Run this project's build scripts and proc macros' (off by default), 'Run cargo check on save', 'Use a separate target folder', and under advanced 'Longest wait for rust-analyzer' (15 seconds) and 'Stop rust-analyzer after' (10 minutes); change nothing.
3. Open Settings > Agents (or the agent picker of a new conversation); check rust.writer, rust.reviewer, rust.tester and rust.debugger are listed with no problem shown.
4. Open the Dashboard tab; add a panel from the chooser: 'Rust diagnostics'. Check it shows a state (Running, Busy, Not running, Not installed or Did not start) and never a blank panel.
5. If the panel says 'rust-analyzer is not running', check the text 'It starts when an agent or the Files editor needs it…' and press 'Start rust-analyzer'; check 'Starting rust-analyzer…' then a state. If it says 'rust-analyzer is not installed', check 'Open the plugin's settings' is offered and stop here for this step.
6. When running, check the counts read like '0 errors', '2 warnings', 'in N files' and, with problems, a list 'Problems, errors first' whose row shows path:line; click a row and check Files opens that file at the line.
7. Open a .rs file in the Files tab; hover a function name and check a hover card shows or nothing breaks; press F12 on a symbol and check it goes to the definition (or says nothing found); Shift+F12 lists references.
8. Remove the 'Rust diagnostics' panel from the dashboard.
9. Read the browser logs for errors; stop the Runner run.
## Expected
The settings, agents and Rust diagnostics panel show with real states and counts, rows open Files at their line, editor navigation works or fails gracefully, and no error is logged. The panel is removed at the end.
