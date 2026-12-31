---
name: Settings – errors and edge cases
script: worktree-preview
tags: [shell, settings, unhappy]
proposedBy: agent
---
## Goal
Check Settings refuses out-of-range and invalid values with a clear message and keeps the old value, handles unknown pages and workspaces, a provider that is not set up, back/forward and reload, and a narrow window.
## Steps
1. Start worktree-preview and wait for 'papote preview: ready on'; open that URL, open a workspace and open Settings.
2. Open '/settings/zzzz/nope' and '/settings/papote/nope'; check 'There is no settings page “…”.' with 'Go to Workspace › Folder'; press it and check Workspace › Folder opens.
3. Open '/settings/plugins/marketplace/no-such-plugin'; check 'No plugin “no-such-plugin”' with 'No plugin with this id was found in the plugin folder when Papote started.' and not a blank page.
4. Type 'zzzzqqqq' in 'Search settings'; check 'No setting matches'; clear it and check the full list returns.
5. On Papote › General, find 'Lines kept per log'; type 0, then a huge number (99999999), then letters and an empty value; check each shows 'Enter a number from … to …. Logs keep … lines until then.' and the saved value does not change after reload.
6. On the same page, in 'Automations', type 0, -1 and 1.5 into 'Runs at once' and 'Runs kept per automation'; check 'Enter a whole number from … to …. It stays … until then.' each time. Set a valid value, reload and check it kept, then restore the original value.
7. Open Workspace › Limits; in 'Max steps per turn' and 'Max cost per turn' type a negative number, letters and a very large number; check a clear refusal ('The cap was not saved: …' or an invalid mark), not a crash; set both back to 0.
8. Open Workspace › Folder; in 'Folder path' type '/no/such/folder', then a relative path and press 'Save'; check a clear error and the 'Current folder' does not change; type the current folder and check 'Nothing to save: this is the folder in use.'
9. Open Agents & models › Providers; check each provider that is not set up shows its state and a way forward (such as 'Detect again' or a setup note), no blank card; press the detect button and check it returns. Do not enter any real key.
10. Open Security › Secrets; check a locked or empty state is explained, and that submitting an empty secret name or value is refused with a message. Create nothing.
11. Open Agents & models › Approval levels; add a rule with an empty value if the page allows it; check it is refused with a message and the rules list is unchanged.
12. Change a harmless setting (the theme in Appearance), press browser Back and Forward across three Settings pages and reload on a sub-page; check the setting is kept, each page matches its address, and the side list highlights the right page. Set the theme back.
13. Resize the window to 360x640; open General, Limits and Providers; check the side list and every field stay reachable and nothing is cut off.
14. Restore every setting changed during the test.
15. Read the browser logs for errors; stop the Runner run.
## Expected
Every invalid value shows its exact message, keeps the previous saved value and survives a reload; unknown settings pages and plugins show their notice with a way back; providers that are not set up explain themselves; back/forward and reload keep Settings coherent; the narrow layout stays usable; no errors in the logs.
