---
name: Email – errors and edge cases
script: worktree-preview
tags: [plugin, email, unhappy]
proposedBy: agent
---
## Goal
Check the Email plugin's setup screens refuse bad input and fail safely with no account: invalid hosts and ports, a wrong host, a fake user, an interrupted refresh and connected accounts being off. Only fake values are used; no real account or password.
## Steps
1. Start worktree-preview and open its URL; open a workspace and Settings > Plugins > Email.
2. In 'IMAP server 1: host' type 'bad host!/x'; check it is refused (only letters, digits, '.', ':' and '-' are allowed) with a clear message and not saved.
3. In 'IMAP server 1: port' type 0, 70000 and 'abc'; check each is refused with a clear message (1 to 65535) and the field can be restored to 993.
4. Enter a fake setup only: name 'QA fake', host 'imap.invalid', user 'qa@example.invalid' and a dummy password 'not-a-real-password'; save. Check the password field never shows its value back (kept in the secret store) and the settings save with no error.
5. Open the Email tab; check the fake mailbox shows with the state 'Password in the secret store' or no mailbox, and 'Refresh' gives no crash or blank view; do not ask any agent to read it.
6. Press 'Refresh' and reload the page at once; check the Email tab returns with 'Reading…' then a state, or 'Could not read the mailboxes: …' with the reason, never a blank view.
7. Set 'IMAP server 1: provider' to 'Gmail, with an app password' with an empty user name; check the tab shows no mailbox or a clear state and nothing crashes; set it back to 'Another mail server'.
8. With connected accounts off (Settings > Experimental), check the Email tab says 'Gmail through Google's API and Microsoft need connected accounts, an experimental feature that is off…' with a link to Settings › Experimental, and that 'Gmail with an app password does not need it.' shows.
9. Restore every changed setting: empty the name, host, user and password and set the port back to 993.
10. Read the browser logs for errors; stop the Runner run.
## Expected
Invalid hosts and ports are refused with clear messages; a fake server causes no crash or blank view; the password is never echoed; the Email tab shows 'Could not read the mailboxes: \u2026' or a state on failure; the off-by-default notice shows; every setting is restored and no real account was used.
