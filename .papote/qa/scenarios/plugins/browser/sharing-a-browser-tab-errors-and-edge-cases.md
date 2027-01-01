---
name: Sharing a Browser tab – errors and edge cases
script: worktree-preview
tags: [plugin, browser, sharing, echo, unhappy]
proposedBy: agent
---
## Goal
Check that a tab cannot be shared when it should not be, and that a share never outlives the site, conversation or tab it was given for.
## Steps
1. Start worktree-preview, open its URL, open a workspace with no conversation and its Browser tab. On the new-tab page open 'More actions'; check 'Share with an agent…' is off.
2. Open https://example.com and choose 'Share with an agent…'; if no conversation exists, check it says there is none to share with yet and the share button is off. Press 'Cancel'.
3. Start two conversations with the demo provider, model echo, send 'hello' in each and rename them 'QA one' and 'QA two'.
4. Share the tab with 'QA one' with control, then try to share it with 'QA two' with control; check it is refused in plain words, inside the dialog, which stays open and can be corrected.
5. Change to 'Read only' for 'QA two' and submit; check the banner and the tab name both conversations truthfully.
6. While shared, open another site (https://www.iana.org) in the tab; check what is shown about the share is still true for the new site.
7. Go back to example.com and stop any share still shown, then share it with 'QA one' and delete that conversation; check the share goes by itself once the delete's Undo message is gone.
8. Share the tab with 'QA two' and close the tab; check it closes and no other tab shows as shared.
9. Open https://example.com in the tab that is shown now, open the share dialog from 'More actions' and close it with Escape; check nothing is shared and the focus returns to a sensible place.
10. Delete the test conversations and close the tabs; read the browser logs for errors; stop the Runner run.
## Expected
Only a web page can be shared, one conversation controls at a time, refusals are readable and recoverable, and no share is shown or kept once its conversation or tab is gone.
