# Changelog

All notable changes to the Calendar plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] - 2026-12-19

### Added

- A Calendar tab: a month grid, a week or an agenda, Previous, Today and Next, and events added, edited and deleted (title, day and times picked with date and time fields, or all day, note), in the person's locale and with the week starting on its first day.
- Repeating events: daily, weekly, monthly or yearly, every N, until a day or a number of times; one day of them changed or deleted alone, or all of them.
- The events in `.papote/calendar/events.json`, a file with a format version, written only by the plugin's sandboxed backend.
- An **Upcoming events** panel for the Dashboard; an event opens the tab on its day.
- Agent tools: `list_events`, `add_event`, `update_event` and `remove_event`, repeat rules included.
