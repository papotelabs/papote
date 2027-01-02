---
name: Sharing a Browser tab with an agent
script: worktree-preview
tags: [plugin, browser, sharing, echo]
proposedBy: agent
---
## Goal
Check that a person can share a tab read only or with control, sees clearly who has access, and ends it at once.
## Steps
1. Start worktree-preview, open its URL and open a workspace. Start a conversation with the demo provider, model echo, send 'hello', wait for the reply and rename it 'QA share'.
2. Open the Browser tab, open https://example.com, then choose 'Share with an agent…' in 'More actions'.
3. Check the dialog 'Share this tab with an agent': it names the tab it shares, 'Tab: Example Domain, at example.com', and says the agent works in the one you see; 'Agent and conversation' offers 'QA share', 'Read only' and 'Until I stop sharing' are chosen (their groups 'Access' and 'For how long' are named for screen readers only), and it warns that the tab uses the signed-in profile.
4. Press 'Cancel'; check nothing is shared.
5. Open it again, choose 'QA share' and press 'Share read only'; check the chip 'QA share · read only', the banner 'QA share sees this page, read only' and the mark on the tab.
6. Press 'Allow QA share to control' in the banner; check the chip reads 'QA share · control', the banner says 'QA share can control this page', and the page can still be clicked and scrolled.
7. Press 'Stop sharing with QA share' in the banner; check the chip, the banner and the tab's mark all go.
8. Share again, choosing 'Control' (the button becomes 'Share with control') and 'This turn only'; check the banner says 'for this turn'.
9. Reload Papote's page; check the share shown is still the true one, then end it with 'Stop sharing' in 'More actions'.
10. Read the browser logs for errors; close the tabs opened and delete the test conversation; stop the Runner run.
## Expected
Nothing is shared before the person submits; the level, conversation and duration shown are the ones chosen; control is given only by an explicit choice; Stop sharing clears every sign of the share; no error is logged.
