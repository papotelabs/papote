# Calendar

A calendar of the workspace's own events. It adds a Calendar tab (a month grid, or an agenda of the month), a Dashboard panel of the coming days, and agent tools. No sync with an outside calendar.

## The file

The events are kept in `.papote/calendar/events.json` in the workspace folder, written only by the plugin's backend (a WebAssembly component whose one grant is `files.write` on that folder):

```json
{
  "version": 1,
  "events": [
    { "id": "ev_01J…", "title": "Dentist", "date": "2026-12-21", "start": "09:00", "end": "09:30", "note": "Bring the card" },
    { "id": "ev_01K…", "title": "Holiday", "date": "2026-12-25" }
  ]
}
```

- `version` is the file's format. A file of a newer format, or one that does not read (broken JSON, a bad event, two events with one id, over 1 MiB), is shown as such and never written over.
- An event without `start` lasts all day; `end` needs a `start` and is not before it. Days are `YYYY-MM-DD`, times `HH:MM` (24-hour), a title at most 200 characters, a note at most 2,000; at most 5,000 events.
- Keys the plugin does not know, at the top or in an event, are written back unchanged.
- Each write goes through a temporary file renamed over the file.

## The tab

Previous, Today and Next move between months; Add event opens the form on the picked day. Each event has Edit and Delete (with a confirmation). The picked day and the view are in the tab's address: `/w/<workspace>/calendar?day=2026-12-21&view=agenda`. Dates, weekday names, times and the week's first day follow the person's locale.

## Dashboard panel

- **Upcoming events**: today's and the next six days' events (eight at most, then a count), and this month's small grid when the panel is two columns wide or more. An event opens the Calendar tab on its day.

## Agent tools

`list_events` (`from`, `to`), `add_event`, `update_event` and `remove_event`, each sized small.
