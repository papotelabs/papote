---
name: Calendar
script: worktree-preview
tags: [plugin, calendar]
proposedBy: agent
---
## Goal
Check the Calendar tab: month, week and agenda views, adding, editing, repeating and deleting events.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Calendar tab.
2. Check the header 'Calendar', the note 'Events kept in .papote/calendar/events.json', and 'Previous month', 'Next month', 'Today', 'Add event' and the 'View' choice (Month, Week, Agenda).
3. Press 'Add event'; check the form 'Add an event' shows Title, Day, All day, Starts, Ends, Note and Repeats.
4. Add 'QA meeting' today from 09:00 to 10:30 with a note; press 'Save'; check '… was saved.' and the event shows on today's cell.
5. Switch to Week and Agenda; check the event shows in each, with its time '09:00 – 10:30'.
6. Add 'QA weekly' as All day, Repeats Every 1 week, Stops 'After a number of times' with Times 3; check it shows on three days.
7. Edit 'QA weekly' ('Edit QA weekly'); choose Change 'Only this day' and change its title; check only that day changed.
8. Delete 'QA weekly' with 'This event and all its repeats'; check the dialog 'Delete this event?' and that all repeats go.
9. Delete 'QA meeting'; check '… was deleted.'; reload to check nothing comes back.
10. Read the browser logs for errors; stop the Runner run.
## Expected
Events can be added, shown in all three views, repeated, edited by scope and deleted, with each message shown and the state kept across a reload; no error is logged and no test event is left.
