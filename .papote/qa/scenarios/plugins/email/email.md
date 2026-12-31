---
name: Email
script: worktree-preview
tags: [plugin, email]
proposedBy: agent
---
## Goal
Check the Email tab and settings screens with no account connected: the empty state, the Gmail steps, the connect help and the IMAP settings. No real account is ever connected.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Email tab (placed after the Browser tab). NEVER enter a real address or password.
2. Check the header 'Email' and its intro 'Lets agents read your mail from Gmail, Outlook and Microsoft 365, and IMAP servers…', and the toolbar action 'Refresh'.
3. With no mailbox set, check the empty state 'No mailbox yet' with 'Read Gmail with an app password, connect a Google or Microsoft account, or set an IMAP server, as below.'
4. Check the section 'Read Gmail' shows 'The easy way to read Gmail…' with three steps: '1. Turn on 2-Step Verification…', '2. Create an app password at myaccount.google.com/apppasswords.', '3. In the Email plugin's settings, pick Gmail…'; check the links point to Google's pages (do not follow them).
5. Check the section 'Connect a mailbox' shows the line about 'Settings › Security › Connected accounts', the 'Settings › Experimental' note when connected accounts are off, and the IMAP line; check the note 'Read only: folders are opened read only and nothing is marked read…'.
6. Press 'Refresh'; check 'Reading…' shows briefly then the same state, with no error.
7. Click 'the Email plugin's settings'; check Settings > Plugins > Email opens and lists 'IMAP server 1: provider' (Another mail server / Gmail, with an app password), 'IMAP server 1: name', 'host', 'port' (993), 'user name, or Gmail address' and 'password'; servers 2 and 3 are under advanced. Change nothing.
8. Back on the Email tab, check no mailbox appears; open Settings > Plugins > Email's tools or agent list and check list_accounts, list_folders, list_messages and read_message are listed.
9. Read the browser logs for errors; stop the Runner run.
## Expected
The Email tab renders its header, empty state, Gmail steps and connect help with working links to the plugin's settings; the settings list the three IMAP servers; Refresh works; nothing is changed or connected; no error is logged.
