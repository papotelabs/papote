---
name: Conversations – errors and edge cases
script: worktree-preview
tags: [shell, conversations, echo, unhappy]
proposedBy: agent
---
## Goal
Check the conversation list and view with the demo provider (model echo) when the address is unknown, a message is empty or huge, a turn is stopped, a conversation is deleted or closed meanwhile, the page is reloaded mid-turn, back/forward is used and the window is narrow.
## Steps
1. Start worktree-preview and wait for 'papote preview: ready on'; open that URL and open a workspace.
2. Open '/c/c_doesnotexist'; check 'This conversation does not exist, or was deleted.' with a back button, not a blank view. Open '/c/notanid'; check 'Nothing lives at this address.' with 'Go to Home'.
3. Start a new conversation on the demo provider (model echo); in the composer 'Message' check the Send button is disabled while it is empty; type only spaces and press Enter; check nothing is sent and no empty turn shows.
4. Send a very long message (about 100,000 characters pasted); check the page stays responsive and the turn either echoes or shows a clear refusal, no endless spinner; then send 'hello' and check the echo.
5. Send a message with HTML ('<script>alert(1)</script><img src=x onerror=alert(1)>') and Markdown with a javascript: link; check it shows as text or cleaned, no alert, and the turn ends.
6. While a turn runs (send a message and act fast, or when the 'Stop' button is visible), press 'Stop'; check the turn ends, the composer comes back with focus and no error shows. If the echo reply is too quick to catch, check the Stop button is absent when no turn runs and say so.
7. Send a message while another is still being processed (if Send is offered as queue); check the order of turns is kept and nothing is lost.
8. Rename the conversation from its menu with an empty title, then with a 500-character title; check the empty one is refused or keeps the old title, and the long one is cut or refused with a message; the header and list agree.
9. In the conversation list, search for 'zzzzqqqq'; check an empty-state line shows (no row), not a blank list; clear it. Mark the conversation done, then try to send a message; check 'Reopen' is offered or the state is explained, nothing breaks.
10. Open the same conversation in a second browser window; delete or close it there; in the first window send a message or press Back; check the first shows 'This conversation does not exist, or was deleted.' or a clear error and the app stays usable.
11. Send a message and reload the page at once; check the conversation reopens ('Opening…' then the turns), with the turn complete or not started, never a duplicated or half turn.
12. Press browser Back and Forward between the list, a conversation and Home; check each address shows the right page, never a blank view.
13. Resize the window to 360x640; check the list, the header, the composer and the Send button stay reachable and nothing overlaps.
14. Delete or close every conversation the test made.
15. Read the browser logs for errors; stop the Runner run.
## Expected
An unknown conversation shows 'This conversation does not exist, or was deleted.' with a way back; empty messages are never sent; huge or hostile messages neither freeze nor run code; Stop ends a turn safely; a conversation deleted or closed elsewhere is reported without a crash; reload and back/forward leave no blank view or duplicated turn; the narrow layout stays usable; no errors in the logs.
