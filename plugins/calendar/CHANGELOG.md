# Changelog

All notable changes to the Calendar plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- **Page Up** and **Page Down** in the grids: the month goes to the same day of the previous or next month (Shift: of the year), counted from the focused day; a day the month lacks becomes its last (January 31 to February 28 or 29). The week goes to the same weekday of the previous or next week (Shift: the same day of the month). The day arrived at is picked, the address follows, and the focus is on it once its month is drawn; Pages pressed before that each count.

### Changed

- The Add or Edit event form left open comes back with what you typed when you switch tabs, reload or restart Papote, for the same day of the same event; once saved or closed it does not, and it is dropped when the event is gone.

## [0.1.5] - 2026-12-30

### Changed

- Rebuilt for Papote 0.2.1.

## [0.1.4] - 2026-12-29

### Added

- A week view in the Calendar tab, next to the month grid and the agenda; Previous and Next move by a week there.
- Repeating events: daily, weekly, monthly or yearly, every N, until a day or a number of times; one day of them changed or deleted alone, or all of them. They show in every view and in the **Upcoming events** panel, and the agent tools read and write repeat rules.

### Changed

- The event dialog picks the day and the times with date and time fields, shown in the person's locale.
- Lighter day cells in the month grid.
- What fails is told in a toast, never drawn in the tab or the **Upcoming events** panel: events that could not be read (the backend not answering, or `events.json` not readable) say "Events not loaded" in their place, with **Retry** (on the toast too), and the events read before stay shown. A read the tab or the panel makes again by itself tells the same failure once.
- The event form tells what is wrong under each wrong field, all at once, as what to do ("Enter a title."), and a title or a note too long as it is typed rather than cut; an edit clears the field's error. A save the backend refuses is told in the dialog, with its cause; the form stays open with what was typed. Its button reads "Add event" when adding. A delete that fails is told in a toast; the delete dialog names the event, its day, and that it cannot be undone.
- Lists of events are tables (time, title with how it repeats and the note, Edit and Delete), the agenda's day said once per day; an empty list says what fills it. The month's weeks are all as tall, the week's days tall with their titles wrapping, and the days of a grid are one Tab stop moved with the arrow keys.
- The **Upcoming events** panel with nothing ahead shows an empty state whose one button opens the Calendar; "Reading the events…" is an empty state with a spinner, in the tab too.
- A change that takes over a second says so ("Saving …", "Deleting …"), then how it ended, in the same toast.
- The **Upcoming events** panel: Enter on an event opens the Calendar on its day, as a click does; the month grid shows from two columns wide (Half included), with today in a filled pill and a dot under each day with events, named for screen readers, and one-letter weekdays in a narrow panel; "Reading the events…" until the first read ends, instead of "Nothing in the next 7 days"; its link reads "Open Calendar".
- A calendar too full to show at once no longer stops the tab or fails to read: a read answers the first 5,000 days of events (2 MiB at most) and counts the later ones, a list shows its first 500 rows (500 kB at most), and a day of the week the events that fit it. The tab, the **Upcoming events** panel and `list_events` say how many events they do not show.
- Rebuilt for Papote 0.2.0.

## [0.1.0] - 2026-12-19

### Added

- A Calendar tab: a month grid or an agenda, Previous, Today and Next, and events added, edited and deleted (title, day, all day or start and end times, note), in the person's locale and with the week starting on its first day.
- The events in `.papote/calendar/events.json`, a file with a format version, written only by the plugin's sandboxed backend.
- An **Upcoming events** panel for the Dashboard; an event opens the tab on its day.
- Agent tools: `list_events`, `add_event`, `update_event` and `remove_event`.
