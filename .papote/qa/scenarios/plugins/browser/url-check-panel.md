---
name: URL check panel
script: worktree-preview
tags: [plugin, browser, dashboard, url-check]
proposedBy: agent
---
## Goal
Check the Browser plugin's URL check panel on the Dashboard with an address that answers.
## Steps
1. Start worktree-preview and open its URL. Make a new workspace for this test on an empty folder (never use one on the real project folder: its dashboards are the real ones); add the Browser and Dashboard plugins to it from the Marketplace. Create a dashboard named 'QA URL check' and add the 'URL check' panel.
2. Check the panel says 'No URL to check' and offers 'Set the URL'.
3. Press it, type the preview's own address (localhost:<port>), set 'Check every' to 1 min and press 'Save'.
4. Check it says it is checking for the first time, then shows 'Up', a status code, a response time, the page title, the problems on the page, 'Last checked' and a thumbnail.
5. Press 'Check now'; check the button is off while it checks and 'Last checked' is renewed.
6. Wait a little over a minute; check it checks again by itself.
7. Resize the panel to two columns and back to one; check the facts and thumbnail stay readable and nothing overlaps.
8. Click the thumbnail; check the Browser tab opens with the address waiting in its bar, not opened until Enter is pressed.
9. Go back to the Dashboard and reload; check the address and interval are kept.
10. Open 'Panel settings', change the interval, press 'Cancel'; check the old interval is kept.
11. Delete the 'QA URL check' dashboard; read the browser logs for errors; stop the Runner run.
## Expected
The panel checks at once, on demand and at its interval, shows true and readable facts, keeps its settings across a reload, and its thumbnail only puts the address in the bar; no error is logged.
