---
name: Map
script: worktree-preview
tags: [plugin, map]
proposedBy: agent
---
## Goal
Check the Map tab: the map, zoom and pan, adding, editing and deleting places, and the list.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Map tab.
2. Check the hint 'Drag to move, scroll to zoom, click to add a place or pick a pin.', the attribution '© OpenStreetMap contributors' and, with no places, 'No place yet'.
3. Press 'Zoom in', 'Zoom out', 'Move west', 'Move north', 'Move south' and 'Move east'; check the subtitle 'Centre … · zoom …' changes each time.
4. Press 'Add place here'; check the 'Add a place' form shows Name, Note, Latitude and Longitude.
5. Enter Name 'QA Paris', Latitude 48.8566, Longitude 2.3522, a note; press 'Add'; check 'Added QA Paris.' and a pin and a row in 'Places' show with 'Saved in …'.
6. Click the map elsewhere; check the add form opens at that spot; Cancel it.
7. Edit 'QA Paris' ('Edit QA Paris'): change the note, press 'Save'; check 'Saved QA Paris.'.
8. Press 'Show all places'; check the map frames the pin; reload and check the place is kept.
9. Delete 'QA Paris'; check the dialog 'Delete QA Paris?' names the file; press 'Delete'; check 'Deleted QA Paris.' and the empty state returns.
10. Read the browser logs for errors; stop the Runner run.
## Expected
The map draws and moves, places are added, edited and removed with each message shown and kept across a reload, and no error is logged. No test place is left.
