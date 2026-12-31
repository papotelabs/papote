---
name: Homepage – errors and edge cases
script: worktree-preview
tags: [shell, homepage, unhappy]
proposedBy: agent
---
## Goal
Check the home page, the New workspace dialog and the routes stay safe with empty or invalid names, an unknown workspace or address, an empty prompt, the no-provider dialog, back/forward, a reload mid-action and a narrow window.
## Steps
1. Start worktree-preview and wait for 'papote preview: ready on'; open that URL; check Home shows 'What do you want to do?' and 'Your workspaces'.
2. On Home, check the 'Ask →' button is disabled while the prompt 'Ask or change anything' is empty; type only spaces and press Enter in the prompt; check nothing is sent and no conversation is made.
3. If the dialog 'No AI provider found' shows, check it offers 'Detect again', 'Continue with the demo' and the link 'Settings › Agents & models › Providers'; press 'Detect again' and check 'Checked again at …' shows, not a stuck 'Looking for claude, gemini and API keys…'; press Escape and check Home is usable. If it does not show, say so (a provider is set up).
4. Press 'New workspace'; with Name empty press 'Create'; check 'Give it a name.' shows, the focus goes to Name and no workspace is made.
5. Type a Name of 300+ characters, then one of only spaces, then 'a/b?*'; press 'Create' each time; check a clear message or a safe slug, never a crash; delete any workspace made ('Delete…' in its card menu).
6. Type Name 'QA zz tmp' and Folder '/no/such/folder' (or 'C:\\no\\such\\folder'), press 'Create'; check the server's refusal shows in the dialog as an alert with the Investigate button and no workspace is added. Type a relative path 'x/y'; check the same.
7. Create 'QA zz tmp' with no folder; check it opens. Go back to Home and create 'QA zz tmp' again; check a second workspace is made with a distinct address or a clear refusal. Press Cancel in a dialog with typed text, reopen it, and check the fields start empty.
8. In a workspace card menu choose 'Rename…', clear the name and press 'Rename'; check 'Give it a name.' and the old name stays. Choose 'Delete…' and press 'Cancel'; check the workspace stays.
9. Open '/w/does-not-exist'; check 'There is no workspace “does-not-exist”.' with a 'Go to Home' link and that it works. Open '/w/BAD_SLUG!', '/w/a//b' and '/zzz/yy'; check 'Nothing lives at this address.' with 'Go to Home'; open '/w/%E0%A4%A' (bad escape); check the same notice, not a crash.
10. Open '/c/c_doesnotexist' and '/c/notanid'; check 'This conversation does not exist, or was deleted.' (or 'Nothing lives at this address.') with a way back.
11. Open the real workspace, press browser Back and Forward across Home, the workspace and Settings; check each page shows what its address says, never a blank page.
12. Open the New workspace dialog and reload the page; check Home loads again with no dialog stuck open and no half-made workspace. Type a prompt on Home, reload, and check the page is normal.
13. Resize the window to 360x640; check the prompt, 'Ask →', the 'New workspace' button and the cards stay reachable and nothing is cut off; open the New workspace dialog and check it fits.
14. Delete every workspace and conversation the test made.
15. Read the browser logs for errors; stop the Runner run.
## Expected
Empty or invalid names and folders are refused with a clear message and nothing is created; unknown workspaces, conversations and addresses show their notice with a link to Home; an empty prompt sends nothing; the no-provider dialog can be left; back/forward and reload leave no blank view or half-made workspace; the narrow layout stays usable; no errors in the logs.
