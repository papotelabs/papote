---
name: TypeScript
script: worktree-preview
tags: [plugin, typescript]
proposedBy: agent
---
## Goal
Check what the TypeScript plugin shows without a tab of its own: its settings, the TypeScript diagnostics Dashboard panel, its four agents and editor navigation in .ts files.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Settings > Plugins > TypeScript page.
2. Check the settings show 'Use the project's own TypeScript' (off by default) and under advanced 'tsserver's memory limit' (3072 MB), 'Stop the server after' (10 minutes) and 'Longest wait for the server' (15 seconds); change nothing.
3. Open Settings > Agents (or the agent picker); check typescript.writer, typescript.reviewer, typescript.tester and typescript.debugger are listed with no problem.
4. Open the Dashboard tab; add the 'TypeScript diagnostics' panel; check it shows a state (Running, Busy, Not running, Not installed, Did not start).
5. If 'typescript-language-server is not running', check the text 'It starts when an agent or the Files editor needs it…' and press 'Start typescript-language-server'; check 'Starting …' then a state. If 'not installed', check 'Open the plugin's settings' is offered.
6. When running, check the counts ('N errors', 'N warnings', 'in N files') and, with problems, 'Problems, errors first' rows as path:line; click one and check Files opens that file at the line.
7. Open a .ts file in Files; hover an identifier and check a hover card; press F12 on an imported symbol and check it jumps to the definition; Shift+F12 lists references.
8. Remove the 'TypeScript diagnostics' panel.
9. Read the browser logs for errors; stop the Runner run.
## Expected
Settings, agents and the diagnostics panel show real states and counts, rows open Files at their line, editor navigation works or fails gracefully, no error is logged, and the panel is removed at the end.
