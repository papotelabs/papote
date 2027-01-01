---
name: Browser address bar and navigation
script: worktree-preview
tags: [plugin, browser, navigation]
proposedBy: agent
---
## Goal
Check the address bar, its site mark, Back, Forward, Reload and Stop, and using the page itself, with addresses that work.
## Steps
1. Start worktree-preview, open its URL, open a workspace and its Browser tab. Check 'Back', 'Forward' and 'Reload' are off on the new-tab page.
2. Type 'example.com' with no scheme and press Enter; check it opens as https and the site mark reads 'Secure'.
3. Type 'http://example.com' and press Enter; check the mark reads 'Not secure' if the page stays on http, or 'Secure' if the site moved it to https.
4. Type the preview's own address (localhost:<port>) with no scheme; check it opens as http and the mark reads 'Local'.
5. Press 'Back' twice, then 'Forward'; check the page, the address bar and the mark follow each time, and that each button goes off when there is nowhere left to go.
6. Press 'Reload'; check it turns into 'Stop' while the page loads and back to 'Reload' after.
7. Open https://example.com and click the link in the page; check the page follows it and the address bar shows the new address within about two seconds.
8. Start typing in the address bar without pressing Enter and wait three seconds; check the text typed is kept.
9. Type ' https://example.com ' with spaces around it and press Enter; check it opens.
10. Make the window narrow (about 480 px) and then wide again; check the toolbar stays usable and nothing overlaps.
11. Read the browser logs for errors; close the tabs opened; stop the Runner run.
## Expected
Addresses open with the right scheme and site mark, the buttons do what they say and are off when they cannot act, the bar follows the page but never overwrites typing, and no error is logged.
