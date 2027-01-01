---
name: Browser addresses that do not open
script: worktree-preview
tags: [plugin, browser, navigation, unhappy]
proposedBy: agent
---
## Goal
Check that text that is no address, forbidden schemes and sites that fail each give a clear message and leave the tab usable.
## Steps
1. Start worktree-preview, open its URL, open a workspace and its Browser tab. Press Enter with the address bar empty, then with only spaces; check nothing happens.
2. Type 'hello world' and press Enter; check the message says it is not an address and names what was typed.
3. Try 'file:///C:/Windows/win.ini', 'javascript:alert(1)', 'data:text/html,hi' and 'ftp://example.com' in turn; check each is refused, saying only http and https open, and none runs or loads.
4. Open 'http://localhost:59999' (nothing listens); check 'This page did not load' says the connection was refused, with 'Retry' and an error code, and that the address stays in the bar.
5. Press 'Retry'; check the same clear page comes back, with no endless loading.
6. Open 'http://localhost:1'; check it says browsers do not open this port.
7. Open 'https://no-such-site.invalid'; check it says no site answers there.
8. Open 'https://expired.badssl.com'; check it says the site could not prove it is the real one, and the page is not shown.
9. Type a long address: 'https://example.com/?n=' followed by the numbers 1 to 200 joined by '-' (about 700 characters; never a run of one repeated letter, which can make an agent type without end); check there is a clear answer, no freeze and the toolbar does not grow.
10. Now open 'https://example.com'; check it loads, every error is gone and the failed hosts are not under 'Recent sites' in a new tab.
11. Read the browser logs for errors; close the tabs opened; stop the Runner run.
## Expected
Every bad address gets a plain message matching its real cause; nothing forbidden loads; the bar keeps what was asked; the next good address works at once and clears the error.
