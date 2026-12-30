# Calendar

A calendar of the workspace's own events. It adds a Calendar tab (a month grid, a week, or an agenda of the month), a Dashboard panel of the coming days, and agent tools. No sync with an outside calendar.

## The file

The events are kept in `.papote/calendar/events.json` in the workspace folder, written only by the plugin's backend (a WebAssembly component whose one grant is `files.write` on that folder):

```json
{
  "version": 1,
  "events": [
    { "id": "ev_01J…", "title": "Dentist", "date": "2026-12-21", "start": "09:00", "end": "09:30", "note": "Bring the card" },
    { "id": "ev_01K…", "title": "Holiday", "date": "2026-12-25" },
    { "id": "ev_01L…", "title": "Standup", "date": "2026-12-07", "start": "09:30", "repeat": { "every": "weekly", "until": "2027-03-29" }, "except": ["2026-12-28"] }
  ]
}
```

- `version` is the file's format. A file of a newer format, or one that does not read (broken JSON, a bad event, two events with one id, over 1 MiB), is shown as such and never written over.
- An event without `start` lasts all day; `end` needs a `start` and is not before it. Days are `YYYY-MM-DD`, times `HH:MM` (24-hour), a title at most 200 characters, a note at most 2,000; at most 5,000 events.
- `repeat` makes an event repeat from its `date`: `every` is `daily`, `weekly`, `monthly` or `yearly`; `interval` (1 to 99, 1 when absent) every how many; `until` (a day, included) or `count` (1 to 999, the first day included) when it stops, never both. A monthly repeat on the 31st skips the months without one, a yearly one on 29 February the years without one. `except` lists the days of it deleted alone (at most 1,000). A rule key the plugin does not know makes the file unreadable rather than show wrong days.
- Repeats needed no new format: an older Calendar keeps `repeat` and `except` as unknown keys and shows the event on its first day.
- Keys the plugin does not know, at the top or in an event, are written back unchanged.
- Each write goes through a temporary file renamed over the file.

## The tab

- **Month**: one light frame per day of the month, every week as tall, with its first title or two and a count of the others; today's number in the accent colour, the picked day filled. The days are one Tab stop, the arrow keys move between them; Page Up and Page Down go to the same day of the previous or next month (Shift: of the year), a day the month lacks becoming its last (January 31 goes to February 28 or 29).
- **Week**: the picked day's seven days, from the locale's first day, in tall cells, each with its events (all-day first, then by start time; each time on its own line and its title wrapping under it, as many as fit, then a count); one day a row when narrow. Its days are one Tab stop too; Page Up and Page Down go to the same weekday of the previous or next week (Shift: the same day of the previous or next month).
- The day Page Up or Page Down arrives at becomes the picked day, as with Previous and Next: the address follows, and the focus is on it once its month is drawn.
- **Agenda**: the month's events in one table, the day said on its first event.

Under the month or the week, the picked day's events are a table: time, title (with how it repeats and the note under it), Edit and Delete.

A calendar may hold more than a view can show at once, so each part is bounded and says what it leaves out: a read answers the first 5,000 days of events of its weeks (2 MiB at most) and counts the later ones, and a list shows its first 500 rows (500 kB at most) and counts the others.

Previous and Next move by month, or by week in the week; Today comes back; Add event opens the form on the picked day, its day and times picked with date and time fields. Each event has Edit and Delete (with a confirmation). A day of a repeating event is edited or deleted alone (an edit makes it an event of its own) or with all its repeats. The picked day and the view are in the tab's address: `/w/<workspace>/calendar?day=2026-12-21&view=week`. Dates, weekday names, times and the week's first day follow the person's locale.

## Dashboard panel

- **Upcoming events**: today's and the next six days' events, a repeating event on each of its days (eight at most, then a count), and this month's small grid when the panel is two columns wide or more. An event opens the Calendar tab on its day.

## Agent tools

`list_events` (`from`, `to`; a repeating event on each of its days), `add_event`, `update_event` and `remove_event`, each sized small. `add_event` and `update_event` take a `repeat` rule; `update_event` and `remove_event` take an `occurrence` day to change or delete only that day of a repeating event.
