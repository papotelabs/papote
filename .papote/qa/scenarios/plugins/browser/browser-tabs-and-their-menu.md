---
name: Browser tabs and their menu
script: worktree-preview
tags: [plugin, browser, tabs]
proposedBy: agent
---
## Goal
Check the Browser tab's strip: opening, switching, duplicating and closing tabs, the tab menu, the new-tab page and its recent sites.
## Steps
1. Start worktree-preview, open its URL and open a workspace. If it has no Browser tab, add the Browser plugin from Settings › Plugins › Marketplace. Open the Browser tab. Check one tab named 'New tab' shows the new-tab page: the title 'New tab', the line that agents' pages are always open as tabs, and the focus in the address bar.
2. Type 'https://example.com' in the address bar and press Enter; check the tab takes the page's title, 'Example Domain'.
3. Press the strip's 'New tab' button; check a second tab opens, becomes the current one and lists 'example.com' under 'Recent sites'.
4. Click the 'example.com' chip; check it opens in this tab, not in a third one.
5. In this second tab, open 'https://www.iana.org', so the two tabs show different sites. Switch to the first tab and back; check the page, the address bar and the current tab always match: example.com in the first, www.iana.org in the second.
6. Open 'More actions' (or right-click a tab) and choose 'Duplicate'; check a new tab with the same address opens and becomes the current one.
7. Right-click a tab that is not the current one and choose 'Reload'; check the current tab does not change.
8. On one tab, choose 'Close your other tabs'; check only that tab is left and it is current.
9. Press 'New tab', then 'Remove example.com' beside the recent site; check it goes and does not come back after a few seconds.
10. Reload Papote's page; check the same tabs come back with their addresses.
11. Close every tab with its close button; check the window is never blank: a fresh 'New tab' takes the last one's place.
12. Read the browser logs for errors; stop the Runner run.
## Expected
Each action touches only the tab it names, the strip, address bar and page always agree, the recent sites follow what was opened, closing the last tab leaves one new tab, and no error is logged.
