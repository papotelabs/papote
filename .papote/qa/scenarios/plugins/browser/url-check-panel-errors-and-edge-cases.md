---
name: URL check panel – errors and edge cases
script: worktree-preview
tags: [plugin, browser, dashboard, url-check, settings, unhappy]
proposedBy: agent
---
## Goal
Check the URL check panel with bad addresses, servers that are down and hosts not allowed, and the plugin's setting that allows hosts.
## Steps
1. Start worktree-preview and open its URL. Make a new workspace for this test on an empty folder (never use one on the real project folder: its settings and dashboards are the real ones); add the Browser and Dashboard plugins to it from the Marketplace. Create a dashboard named 'QA URL errors' and add the 'URL check' panel.
2. In its settings, try to save an empty address, 'not an address', 'file:///C:/x' and 'https://user:pass@example.com'; check each is refused with a message by the field and nothing is saved.
3. Type 0, then 99999, in 'Check every'; check the value is brought back within 1 to 1440 minutes.
4. Save 'http://localhost:59999' (nothing listens); check it shows 'Down' and says the connection was refused, with the raw words only behind 'Details'.
5. Save an address of a local server that really answers 404 (the preview answers 200 on every path, so it cannot be used); check it shows 'Down' with the code. With no such server, list the step as not played.
6. Save 'https://example.com'; check it says the host is not allowed and links to the Browser plugin's settings.
7. Follow the link; add 'https://x.com/a' in 'Other hosts agents may open'; check it is refused or its uselessness is made clear, then remove it.
8. Add 'example.com' there, go back to the panel and press 'Check now'; check it now shows 'Up'.
9. Add a second URL check panel on the same address and press both 'Check now' buttons; check both end with a result, with no error about another check.
10. Remove 'example.com' from the setting and delete the 'QA URL errors' dashboard; read the browser logs for errors; stop the Runner run.
## Expected
Bad settings are never saved, each failure is told in plain words with its real cause and the way out, allowing the host is enough to make the check work, and two panels do not disturb each other.
