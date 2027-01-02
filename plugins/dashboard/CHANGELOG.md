# Changelog

All notable changes to the Dashboard plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

### Added

- A guide for agents (`GUIDE.md`, read with `papote__guide { "plugin": "dashboard" }`): the fields of the `dashboard.panel` slot, a panel's context, how to place one, and an example panel. It moved here from Papote's plugin-writing guide.

### Changed

- The dashboards are the page's header: their tabs start it, the current one underlined, the "+" of **New dashboard** right after them, then the count of panels, **Add a panel** and the ⋯ menu, on one 48 px row at every width. On a narrow page the count goes first, then the tabs scroll sideways (the current one kept in view) while "+", **Add a panel** and ⋯ stay; below 24 rem **Add a panel** is its icon alone, a grid with a "+" in a corner rather than a second bare "+". No more picker, and **Add a panel** is no longer in the ⋯ menu.
- Switching to another dashboard or renaming one keeps the strip where it was scrolled and the focus on its tab.
- What you typed and did not save comes back when you switch tabs, reload or restart Papote, each panel its own: a Note's editor or its "Have an agent write it…" form, a Todos panel's new todo, a By tag panel's tag, and the dashboard's rename dialog. A panel of fixed height keeps where it was scrolled. The search of **Add a panel** is not kept: it belongs to the slot it was opened on.

### Fixed

- At an address that names no dashboard ("No such dashboard"), **Add a panel** and the ⋯ menu's entries are disabled, and the ⋯ is named "Dashboard actions"; they were drawn enabled and did nothing.
- Panels of one plugin titled alike (two **URL check** panels, even on the same address) are regions a screen reader tells apart: each is named with its place among them, in reading order ("URL check (1 of 2), lent by Browser"). They bore one name (axe `landmark-unique`). Renaming one names them again, without restarting the lent views.

## [0.2.5] - 2026-12-30

### Changed

- Rebuilt for Papote 0.2.1.

## [0.2.4] - 2026-12-29

### Changed

- What fails is told in a toast, never drawn in the page: a file, a list of lent panels, conversations, an automated note's state or output that could not be read says "… not loaded" in its place, with **Retry** (on the toast too); a change that was not saved says why in a toast, and the editor, the form or the dialog stays open. A read that keeps failing behind the conversation panels also raises a bell entry, once.
- **Run now** says the run started, then, in the same toast, that the note was updated, that it was stopped, or why it failed. A save that takes over a second says "Saving the dashboard…", then how it ended.
- A missing grant, a plugin that did not load and a run that failed stay drawn in their panel: they are its state.
- In Ctrl K, the line under a dashboard's name says how many panels it holds.
- A panel's head stays on one line at every width: its title is cut, and its buttons are icons. The ⋯ button, "Actions for {title}", opens the panel's menu, as a right click does: **Width** and **Height** are submenus, a lent panel's menu starts with "From {plugin}", and the plugin's chip is left out where it would repeat the title or in a panel one column wide.
- A Note's head holds a pencil (its text; on an agent-written note, its prompt and schedule) and **Run now**. **Have an agent write it…** is in the panel's menu; its form says each run replaces the note's text and names the schedules in plain words.
- **Add a panel** is one searchable list, grouped by plugin (the Dashboard's own first, then by name), with ↓ ↑ Home End and Enter from the search field. A full-width **Add a panel** row always follows the last panel, and an empty dashboard shows one **Add a panel** button.
- The dashboards' ⋯ menu, "Actions for {name}", is the same at every width and adds **Move left** and **Move right**. The rename dialog says an empty name at its field and a failed save in the dialog.
- Todos lists first, with the box to add at the end, on one line in a panel one column wide. Working now says "Assistant · 2 steps · $0.00" under each conversation, with the caps only when there are any.
- Loading, empty, not set up and no access are each one state with its action (the tag's field, **Write the note**, the link that fixes it).
- One word, "todo" and "todos", wherever the page names them; deleting a dashboard that has none no longer says "and 0 todo items".
- **New dashboard** is the "+" at the end of the dashboards' strip, beside the picker on a narrow page; the ⋯ menu names it, disabled, only while it cannot be done (read-only, at the limit).
- A done todo is struck through and muted, at once when ticked, and back if the tick is not saved.
- A Spend panel one row tall shows its two totals as two lines of text, whole in a panel one column wide, instead of tiles cut in half.
- Closing a Note's editor (Escape, Cancel, Save) gives the focus back to its pencil. The text editor says the note's size only from 80% of the limit, counted as Save counts it; otherwise "Esc cancels".
- The automation form says what is wrong under each field (the prompt, the hours, the time), several at once, gone once that field is edited; no toast for them.
- Rebuilt for Papote 0.2.0.

### Fixed

- The grid keeps its four columns on a page a little wider than 768 px, where it folded to one column before the page did.
- In Ctrl K, when more dashboards match than are listed, the search says how many it left out (it said nothing), and the dashboards whose name starts with what was typed are the ones listed.
- A panel lent by another plugin has its headings, and the titles of its empty and failed states, one level under the panel's title for assistive software (`h4` under the title's `h3`), no longer its siblings or above it.

## [0.2.0] - 2026-12-18

### Added

- Four built-in conversation panels, beside Note and Todos in **Add a panel**, each fitting its content and read again when a conversation changes or the tab is shown, never on a timer:
  - **Needs you**: the conversations waiting on you, last active first, with why (a question, an approval, a paused turn, your turn); each title opens its conversation.
  - **Working now**: the conversations whose turn runs, with their agent, steps and cost against the turn's allowance.
  - **Spend**: what the conversations cost today and over the last 7 days, the top 5 by conversation or by agent (a toggle kept in the panel's settings), and the cost cap per turn for reference.
  - **By tag**: the open conversations carrying a tag set in the panel.
- The Assistant's `add_panel` adds them too (`needs-you`, `working`, `spend`, `by-tag`).

### Security

- New permission `capability:conversations.read` (**Sees this workspace's conversations, never what is said in them**): the panels read each conversation's title, state, tags, agent and costs through Papote's `conversation.list`. Without it they say so and link to the Dashboard's permissions.

## [0.1.18] - 2026-12-18

### Changed

- Rebuilt for Papote 0.1.17.

## [0.1.17] - 2026-12-18

### Added

- **Move to dashboard** in a panel's menu moves it to another dashboard, with its note or todo list; a full dashboard is marked so. A toast offers to open the dashboard it went to.

### Changed

- A panel's move handle shows a grip.
- Rebuilt for Papote 0.1.16.

## [0.1.16] - 2026-12-17

### Changed

- Rebuilt for Papote 0.1.15.

## [0.1.15] - 2026-12-16

### Changed

- Rebuilt for Papote 0.1.14.

## [0.1.14] - 2026-12-14

### Added

- **Automated notes.** A Note can be written by an agent instead of by hand: **Automate…** beside **Edit text** opens a form with a title, a prompt (up to 4,000 characters), the agent chip (agent, provider, model, effort) and a trigger: Manual, Every N hours (1 to 168), At Papote start, or Daily at a time. Each run's answer replaces the note's text.
- An automated note runs only on a computer where it was approved. Saving the form or pressing **Run now** approves what is shown; a note that came with the file (a pull, a clone, a hand edit) says "Not running on this computer" with its prompt and agent, and **Run here**. One whose prompt, agent or trigger changed outside Papote asks for approval again. **Turn off on this computer**, in the panel's pencil menu, removes the approval and leaves the automation in the file.
- The automated note's status line, in words and a mark: never run (with the next run in local time), running (with **Open the run** and **Stop**), done, failed (with why), skipped, not running here, changed, and why it cannot run with a link to where that is fixed. **Open the last run** opens the run's conversation, read only.
- Each run's output is kept on this computer only, in `.papote/dashboard/local/`, which git ignores: `dashboards.json` holds the prompt, the agent and the trigger, never the answer, so a run makes no commit. A teammate sees "No output on this computer yet." until a run on their computer.
- **Edit automation** replaces **Edit text** on an automated note. **Make it a manual note** in its form writes this computer's last output into the shared file as the note's text.
- Setting **Largest output of an automated note** (32 KB by default): a longer answer fails the run and the note keeps its text; an answer is never cut.
- Permission **Runs agents on its own** (`capability:automation`): without it the notes stay as they are and say that they cannot run.

### Changed

- Every Note, hand-written or automated, draws `[[wiki:Page]]`, `[[file:path]]` and `[[conversation:<id>]]` as link chips, and opens `http:` links as it does `https:` ones, their tooltip saying "not encrypted".
- Removing an automated note asks first: its prompt and its last output on this computer go with it.

## [0.1.13] - 2026-12-13

### Changed

- Rebuilt for Papote 0.1.13.
- Its backend builds with Rust 1.90.

## [0.1.12] - 2026-12-13

### Changed

- Rebuilt for Papote 0.1.12.

## [0.1.11] - 2026-12-11

### Changed

- Rebuilt for Papote 0.1.11.

## [0.1.10] - 2026-12-10

### Changed

- Rebuilt for Papote 0.1.10.

## [0.1.9] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.9.

## [0.1.8] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.8.

## [0.1.7] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.7.

## [0.1.6] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.6.

## [0.1.5] - 2026-12-08

### Changed

- Small change, no new permission: the Assistant's `rename_dashboard` and `delete_dashboard` take an optional version and are refused when the dashboards changed since it read them, as the panel tools are.

## [0.1.4] - 2026-12-06

### Changed

- Rebuilt for Papote 0.1.4.

## [0.1.3] - 2026-12-05

### Changed

- Rebuilt with the current plugin SDK; no change in behaviour.

## [0.1.1]

### Fixed

- Small fix, no new permission: the Ctrl K results of the Dashboard plugin take their group heading from a table of words picked by the shell’s language (English only for now), as Files does.
