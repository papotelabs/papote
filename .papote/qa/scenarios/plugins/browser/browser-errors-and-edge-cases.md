---
name: Browser – errors and edge cases
script: worktree-preview
tags: [plugin, browser, unhappy]
proposedBy: agent
---
## Goal
Check the Browser tab and its settings stay safe with bad addresses, unreachable hosts, refused addresses and a reload mid-load.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Browser tab.
2. Press Enter in the empty address bar of a new tab; check nothing breaks and the page stays on the new-tab page.
3. Type 'localhost:59999' (nothing listens) and press Enter; check 'This page did not load' is shown with 'Retry', no blank view and the tab can still be closed.
4. Type a long address ('https://example.com/?n=' followed by the numbers 1 to 200 joined by '-') and press Enter; check no crash and the bar stays usable.
5. Type 'file:///etc/passwd'; check it is refused with a clear message, not opened.
6. Type text with spaces ('hello world'); check it is refused as not an address, never a blank view.
7. Open 'http://10.255.255.1' (it never answers) and press 'Stop' after two seconds; check the tab ends in a safe state and 'Reload' works.
8. Reload the whole page while a page is loading; check the tabs come back and no half-state remains.
9. In a new workspace made for this test on an empty folder (never one on the real project folder: its settings are the real ones), open the Browser plugin's settings; add an invalid host in 'Other hosts agents may open' (with a scheme and a path, 'https://x.com/a'); check it is refused or cleaned with a clear message; remove any row added.
10. Close all tabs, check the strip does not leave a blank view.
11. Read the browser logs for errors; stop the Runner run.
## Expected
Every bad address gives a clear message or a safe state (Retry, refusal), never a crash or blank tab; the setting refuses invalid hosts; a reload mid-load leaves nothing half-saved.
