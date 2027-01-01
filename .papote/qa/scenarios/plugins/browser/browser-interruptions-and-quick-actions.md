---
name: Browser interruptions and quick actions
script: worktree-preview
tags: [plugin, browser, tabs, unhappy]
proposedBy: agent
---
## Goal
Check the Browser tab stays coherent when loads are stopped, replaced or cut by a reload, and when actions come fast.
## Steps
1. Start worktree-preview, open its URL, open a workspace and its Browser tab.
2. Open 'http://10.255.255.1' (never answers) and press 'Stop' after two seconds; check loading ends at once with no error, and the bar can be used.
3. Open 'http://10.255.255.1' again and, while it loads, type 'https://example.com' and press Enter; check example.com is what ends up shown, with no late error over it.
4. Open the slow address again and switch to another tab while it loads; check the other tab's address, page and buttons are its own.
5. Open the slow address again and close its tab while it loads; check the tab goes and no error is left.
6. Press 'New tab' five times quickly; check exactly five tabs are added, each usable.
7. Close tabs quickly one after the other; check each click closes one tab and the right ones are left.
8. Open the slow address and reload Papote's page while it loads; check the tabs come back and none is stuck.
9. Go to another tab of Papote, wait ten seconds and come back; check the page draws again and answers clicks.
10. Close every tab opened; read the browser logs for errors; stop the Runner run.
## Expected
The latest action always wins: no late answer replaces a newer page or another tab's state, Stop acts at once, no tab is stuck loading, doubled or lost, and no error is logged beyond the unreachable address.
