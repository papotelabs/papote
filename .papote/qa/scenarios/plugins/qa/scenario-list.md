---
name: Scenario list
script: worktree-preview
tags: [plugin, qa]
proposedBy: agent
---
## Goal
Check the scenario list: folders, filter, result labels, the 'Proposed by agent' mark, and the report of unreadable scenario files.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its QA tab.
2. Create three scenarios with the form: 'Alpha' tagged 'one', 'Beta' tagged 'two', 'Gamma' tagged 'one'.
3. Type 'beta' in the filter; check only Beta shows. Type 'one'; check Alpha and Gamma show. Type 'zzz'; check 'No scenario matches the filter.'. Clear it.
4. If scenarios in folders exist, check they are grouped by folder and nested folders show under their parent.
5. Check each row's result label reads 'Never run', 'Passed', 'Running' or 'Failed · N findings' as its last run says.
6. If a scenario is proposed by an agent, check its 'Proposed by agent' mark and note; Edit then Save it and check the mark goes.
7. With the Files tab, write an invalid file .papote/qa/scenarios/broken.md (no front matter); back in QA, check the '1 scenario file could not be read:' notice names it.
8. Delete broken.md, Alpha, Beta and Gamma; check the list is back as it was.
9. Read the browser logs for errors; stop the Runner run.
## Expected
The list filters by name and tag, groups by folder, labels each scenario's last result correctly, clears the proposed mark on save, and reports an unreadable file without breaking the rest.
