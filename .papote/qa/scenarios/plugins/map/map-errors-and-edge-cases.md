---
name: Map – errors and edge cases
script: worktree-preview
tags: [plugin, map, unhappy]
proposedBy: agent
---
## Goal
Check the place form's limits, a broken places file, unreachable tiles and a reload mid-save.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Map tab.
2. Press 'Add place here' and 'Add' with an empty Name; check 'Give the place a name.' shows and nothing is saved.
3. Enter a Name of 81 characters; check 'The name is longer than 80 characters.'; enter a note of 501 characters and check 'The note is longer than 500 characters.'.
4. Enter Latitude 91 and then 'abc'; check 'The latitude is a number from -90 to 90 (48.8566).'; Longitude 181; check 'The longitude is a number from -180 to 180 (2.3522).'.
5. Add a place with a valid name twice; check both are kept or a clear refusal shows, never a silent overwrite.
6. Zoom out and in to the limits; check the buttons stop safely with no error.
7. If tiles cannot be fetched (offline preview), check 'The map could not be drawn: …' shows with 'Retry', and the places list still works.
8. With the Files tab, write invalid JSON into .papote/map/places.json; back in Map, check 'Could not read the places: …' with 'Retry' and that adding a place is refused without overwriting the file; restore the file.
9. Press 'Add', then reload at once; check the place is fully saved or absent.
10. Delete the places the test made and restore the places file.
11. Read the browser logs for errors; stop the Runner run.
## Expected
Every invalid field shows its exact message and saves nothing; an unreadable places file is reported and never overwritten; an unreachable tile server shows a retryable message, not a blank view.
