---
name: Mockups – errors and edge cases
script: worktree-preview
tags: [plugin, mockups, unhappy]
proposedBy: agent
---
## Goal
Check the Mockups tab with empty names, duplicates, odd folders, very long text, broken sources and a reload mid-action.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Mockups tab.
2. Press 'New mockup' and 'Make it' with the Name empty; check 'A mockup needs a name.' shows and nothing is created.
3. Make 'QA dup' (Wireframe); make 'QA dup' again; check a clear refusal or distinct name, never an overwrite.
4. Make a mockup with a 300-character name and one with odd characters ('a/b?*<>'); check a clear message or a safe name, no crash.
5. Use Folder '../escape' and an absolute path; check each is refused with a message and nothing is written outside .papote/mockups.
6. Open 'QA dup' source via Files, break it (invalid JSON for a Papote UI mockup, or a <script> tag in HTML); back in Mockups check 'This mockup cannot be drawn live: …' or 'Could not read …' shows and the other mockups still work.
7. Press 'New mockup', start typing, then Cancel; check nothing is created.
8. Press 'Make it' and reload the page at once; check the list shows the mockup fully made or not at all.
9. Delete the mockup in Files while it is open in the Mockups tab, then press 'Read the mockups again'; check 'There is no mockup …' or the list updates, no blank view.
10. Delete every mockup and folder the test made.
11. Read the browser logs for errors; stop the Runner run.
## Expected
Each bad input gives a clear message (name required, duplicate, could not make/read) and leaves a safe state; nothing is written outside the mockups folder; no half-written mockup; no blank view.
