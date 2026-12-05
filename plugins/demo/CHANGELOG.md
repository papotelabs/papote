# Demo: release notes of earlier versions

The store page (`releaseNotes` in `plugin.json`) holds the current version only. The notes of the earlier versions are kept here, newest first, as they were published.

## 0.6.1

The Log tab opens a path link's workspace file in Files at its line at once (`navigate` with a `papote:` address), and says in a line what it opened, instead of offering a link to click. No new permission.

## 0.6.0

The Log tab's ticker is a timer the backend holds (`out.every`, one line every 100 ms on its own clock), so it keeps filling the log while the tab is hidden; the tab asks the backend whether it runs and says how far it went. The log shows the widget's stage L2: its whole toolbar (find, filter by text and level, wrap, the time column, follow, copy), and links: `https:` and loopback `http:` URLs open outside Papote, and a path with its line, read from the plugin's folder (`cwd`), opens the file in Files. **Send 100,000 lines** replaces Flood 5,000, and the log asks to hold the most the person's setting allows. No new permission.

## 0.5.0

A Log tab, the first user of Papote's log widget (`ui-log`). **Generate a build** writes a fake build from the tab through `logAppender` (ANSI colours, levels, a progress line that overwrites itself, a time on each line); **Start ticker** has the backend send a line every 100 ms and **Flood 5,000 lines** sends them at once, both as the notice `log.feed` the widget takes straight from the shell; the log holds 2,000 lines, so a flood shows the oldest ones dropped. **Clear** empties it. No new permission.

## 0.4.1

The backend now reports its own version (0.4.1) in `initialize`; it said 0.3.1. Nothing else changes, no new permission.

## 0.4.0

A Dice rolls panel for the Dashboard plugin (`dashboard.panel`): the last roll, how many so far, a Roll button, and the dice it rolls, a setting each panel keeps on its dashboard (`saveConfig`). No new permission.

## 0.3.1

The Dice tab and the dice card follow Papote’s language for their numbers and plurals, and take every word from one table (`views/strings.ts`, English for now, as Files does), so the tutorial shows how a view is translated. The demo answers the one MCP revision it speaks.
