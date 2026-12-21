# Changelog

All notable changes to the Calendar plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- A week view in the Calendar tab, next to the month grid and the agenda; Previous and Next move by a week there.
- Repeating events: daily, weekly, monthly or yearly, every N, until a day or a number of times; one day of them changed or deleted alone, or all of them. They show in every view and in the **Upcoming events** panel, and the agent tools read and write repeat rules.

### Changed

- The event dialog picks the day and the times with date and time fields, shown in the person's locale.
- Lighter day cells in the month grid.
- What fails is told in a toast, never drawn in the tab or the **Upcoming events** panel: events that could not be read (the backend not answering, or `events.json` not readable) say "Events not loaded" in their place, with **Retry** (on the toast too), and the events read before stay shown. A read the tab or the panel makes again by itself tells the same failure once.
- A field of the event form that is wrong, an event not saved or not deleted says why in a toast; the form stays open with what was typed, with no red line of its own.
- A change that takes over a second says so ("Saving …", "Deleting …"), then how it ended, in the same toast.
- The **Upcoming events** panel: Enter on an event opens the Calendar on its day, as a click does; the month grid shows from two columns wide (Half included), with today in a filled pill and a dot under each day with events, named for screen readers, and one-letter weekdays in a narrow panel; "Reading the events…" until the first read ends, instead of "Nothing in the next 7 days"; its link reads "Open Calendar".
- A calendar too full to show at once no longer stops the tab or fails to read: a read answers the first 5,000 days of events (2 MiB at most) and counts the later ones, a list shows its first 500 rows (500 kB at most), and a day of the week its first 20 events. The tab, the **Upcoming events** panel and `list_events` say how many events they do not show.

## [0.1.0] - 2026-12-19

### Added

- A Calendar tab: a month grid or an agenda, Previous, Today and Next, and events added, edited and deleted (title, day, all day or start and end times, note), in the person's locale and with the week starting on its first day.
- The events in `.papote/calendar/events.json`, a file with a format version, written only by the plugin's sandboxed backend.
- An **Upcoming events** panel for the Dashboard; an event opens the tab on its day.
- Agent tools: `list_events`, `add_event`, `update_event` and `remove_event`.
