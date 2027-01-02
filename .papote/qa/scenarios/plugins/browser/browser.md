---
name: Browser
script: worktree-preview
tags: [plugin, browser]
proposedBy: agent
---
## Goal
Check the Browser tab: new-tab page, address bar, navigation buttons, several tabs and their menu, and the share dialog.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Browser tab.
2. Check the new-tab page shows the title 'New tab', the line asking to type an address in the bar above, and the line about agents' pages.
3. Type the preview's own address (localhost:<port>) in the address bar and press Enter; check the page loads, the address bar's site mark reads 'Local' and the title shows on the tab.
4. Check 'Back', 'Forward' and 'Reload' work after opening a second page; check 'Stop' shows while a page loads.
5. Press 'New tab'; check a second tab opens on the new-tab page and the first site now shows under 'Recent sites'; click that chip and check it opens.
6. Open the tab's menu ('More actions' in the toolbar, or right-click the tab): choose 'Duplicate', then 'Close your other tabs'; check one tab is left; then 'Close' the last tab and check the strip is still usable (a new tab or the new-tab page).
7. Open 'Share with an agent…'; check the dialog 'Share this tab with an agent' names the tab it shares ('Tab: <its title>, at <its host>', the one you see), shows 'Agent and conversation', the choices 'Read only' and 'Control' (the group's name, 'Access', is for screen readers) and the choices 'Until I stop sharing' and 'This turn only' (group 'For how long', for screen readers); press 'Cancel' and check nothing is shared.
8. Open the dialog again, pick a conversation if one is listed, press 'Share read only'; check the chip '<conversation> · read only' and the banner 'Shared with <conversation>' show; press 'Stop sharing with <conversation>' in the banner and check both go. If no conversation is listed, check the text 'No conversation to share with yet.'
9. Reload the page; check the tabs list is coherent and nothing is left shared.
10. Close every tab the test opened.
11. Read the browser logs for errors; stop the Runner run.
## Expected
Tabs open, navigate, duplicate, close and share as labelled; the site mark and banners match the state; Stop sharing ends access at once; no error is logged and no test tab or share is left.
