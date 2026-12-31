---
name: TypeScript – errors and edge cases
script: worktree-preview
tags: [plugin, typescript, unhappy]
proposedBy: agent
---
## Goal
Check the TypeScript plugin fails safely: language server missing or not started, a project with a type error, odd files, invalid settings and a reload mid-start.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Dashboard tab.
2. Add the 'TypeScript diagnostics' panel; check it shows a clear state and not a blank or endlessly spinning panel.
3. If typescript-language-server is not installed, check 'typescript-language-server is not installed' with 'Open the plugin's settings'; press it and check the plugin's settings open.
4. Press 'Start typescript-language-server' (or 'Try again') and reload the page at once; check the Dashboard returns with the panel in a coherent state.
5. With Files, create 'qa-tmp/bad.ts' holding `const n: number = "x";`, save and open it; check the error is underlined and, after the server has run, the panel counts at least '1 error' and lists 'qa-tmp/bad.ts:1' as an error; click the row and check Files opens at line 1.
6. Fix the line and save; check the error goes from the editor and, after the panel updates, from the list, or the panel shows 'No problems'.
7. Create an empty 'qa-tmp/empty.ts' and a 'qa-tmp/note.txt'; open each and press F12; check no crash.
8. In the TypeScript settings enter 100 in 'tsserver's memory limit' and 0 in 'Longest wait for the server'; check each is refused or clamped with a clear message; restore the defaults.
9. Delete 'qa-tmp' and its files; remove the panel.
10. Read the browser logs for errors; stop the Runner run.
## Expected
Every missing-server or failed-start case shows a titled state with a retry or settings link; type errors show then clear; invalid settings are refused; no blank view; nothing is left behind.
