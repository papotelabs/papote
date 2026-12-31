---
name: QA – errors and edge cases
script: worktree-preview
tags: [plugin, qa, unhappy]
proposedBy: agent
---
## Goal
Check the QA tab with invalid scenario forms, duplicate names, scenario files with invalid front matter, a scenario whose Runner script is missing or not allowed, unsafe folder names, cancelled dialogs, a reload mid-save and a narrow window.
## Steps
1. Start worktree-preview and wait for 'papote preview: ready on'; open that URL, open a workspace and its QA tab.
2. Press 'New scenario'; check the form 'New scenario' shows Name, Runner script, Tags, Goal, 'Steps (one per line)', 'Expected result' and Folder. Press 'Save' with everything empty; check a clear message ('Give a name.' or 'Could not save the scenario: …') and no file is made.
3. Fill a name of 121+ characters and Save; check a message such as 'name must be 1 to 120 characters' under 'Could not save the scenario'. Use a name with no letter or digit ('!!!'); check it is refused with a clear reason.
4. Fill a valid name 'QA zz tmp' with Runner script 'worktree-preview', 1 step; Save; check it shows in the list. Create 'QA zz tmp' again; check the duplicate is refused or renamed with a clear message, never overwriting the first.
5. In a new form give a Runner script of 61+ characters, 11 tags, a tag of 31+ characters, a Goal of 4,001+ characters, 51 steps and a step of 501+ characters, one at a time; check each is refused with a clear 'Could not save the scenario: … is longer than … / holds more than …' message and nothing is saved.
6. Use Folder '../escape' and an absolute path ('C:/x') for a new scenario; check each is refused with a clear message and no file is made outside .papote/qa/scenarios/.
7. Press 'New folder', type an empty name and 'Create folder'; check 'Give a name.'. Create folder 'qa-tmp'; create it again; check a clear message. Put a scenario in it and try 'Delete' on the folder; check 'Only an empty folder can be deleted.'
8. Select 'QA zz tmp', press 'Delete'; check the dialog 'Delete QA zz tmp?' ('The file .papote/qa/scenarios/… is removed. Its runs and findings stay.'); press Cancel and check the scenario stays.
9. With the Files tab, create '.papote/qa/scenarios/qa-bad.md' with broken front matter (a first line '---', 'name: [unclosed', no closing '---'). Back in QA, reload; check the list shows '1 scenario file could not be read:' with the file, the other scenarios still list, and nothing is overwritten. Also try a file with an empty name and one with a non-list 'tags: 5'; check each is reported or read tolerantly, never a blank tab.
10. Press 'Retry' (if shown) after fixing the file; check the scenario appears. Delete '.papote/qa/scenarios/qa-bad.md' and re-read; check the problem line goes.
11. Edit 'QA zz tmp' and set its Runner script to a name that is not a Runner script ('no-such-script'); Save; select it and press 'Run'; check a conversation starts or a clear 'Could not start the QA run: …' / 'Could not prepare a run of …' message shows; if a conversation starts, check it ends the run as failed with a finding that the script is missing or not allowed, and stop that conversation; check the scenario shows 'Failed' or 'Running' coherently, not a stuck state.
12. Select two scenarios and press 'Run 2 scenarios'; check 'Started 2 QA runs.' or a clear failure; stop any conversation started and check the results list is coherent.
13. Open 'All findings'; with no findings check 'No finding matches the filters.' or the empty state; open a finding and press 'Ignore' with an empty Reason; check 'Give a reason to ignore this finding.' and press Cancel.
14. In the filter 'Search name or tag' type 'zzzzqqqq'; check 'No scenario matches the filter.'; clear it.
15. Open the form, type a name, and reload the page without saving; check the QA tab comes back with no half-made scenario and no blank view. Press browser Back and Forward; check the tab stays coherent.
16. Resize the window to 360x640; check the scenario list, detail and form stay usable and nothing is cut off.
17. Delete the scenarios 'QA zz tmp' and 'qa-tmp' folder and any run or file the test made.
18. Read the browser logs for errors; stop the Runner run.
## Expected
Each invalid form value shows its exact 'Could not save the scenario: \u2026' reason and saves nothing; unsafe folders are refused; unreadable scenario files are listed apart without hiding the good ones or being overwritten; a missing Runner script gives a clear failure, not a stuck run; cancelled dialogs change nothing; no blank view after a reload; the narrow layout stays usable.
