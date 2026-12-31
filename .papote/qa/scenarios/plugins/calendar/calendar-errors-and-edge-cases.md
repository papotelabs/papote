---
name: Calendar – errors and edge cases
script: worktree-preview
tags: [plugin, calendar, unhappy]
proposedBy: agent
---
## Goal
Check the event form's validation, an unreadable events file, cancelling and a reload mid-save.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Calendar tab.
2. Press 'Add event' and 'Save' with an empty Title; check 'Give the event a title.' shows and nothing is saved.
3. Enter a very long title; check 'The title is longer than … characters.' shows.
4. Clear Day; check 'Pick the event's day.'. Untick 'All day' with Starts empty; check 'Give a start time, or tick All day.'. Set Ends before Starts; check 'The event ends before it starts.'.
5. Enter a very long note; check 'The note is longer than … characters.'.
6. Set Repeats weekly with Every 0 and a huge number; check 'Repeat every 1 to ….'. Stops 'On a day' with a Last day before the First day: check 'The last day is before the first.'. 'After a number of times' with 0: check 'Give a number of times from 1 to ….'.
7. Add a monthly event on the 31st; check 'Months without this day are skipped.' and the short months are skipped.
8. Open 'Add event', fill it, then Cancel; check nothing is saved. Open 'Delete', press Cancel; check the event stays.
9. With the Files tab, write invalid JSON into .papote/calendar/events.json; back in Calendar, check the message '… cannot be read, so the Calendar leaves it as it is' with 'Retry', and that a save is refused without overwriting the file; restore the file.
10. Press 'Save' and reload at once; check the event is fully saved or absent.
11. Delete every event the test made.
12. Read the browser logs for errors; stop the Runner run.
## Expected
Each invalid field shows its exact message and saves nothing; an unreadable events file is reported and left untouched; cancelling keeps the state; no half-saved event after a reload.
