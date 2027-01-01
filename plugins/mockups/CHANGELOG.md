# Changelog

All notable changes to the Mockups plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

### Changed

- A live mockup's box keeps its minimum height (17rem, the page scrolling below that) in Safari and Firefox too, not only in engines with `calc-size`.
- The Mockups tab and pane come back as you left them after a tab switch, a reload or a restart: New mockup or Rename or move open with what was typed (a Rename of a mockup deleted meanwhile does not come back), Live, Picture or Source for each mockup, the scroll of the live view, the picture and the source, the pane's filter and its open folders. A delete question is not kept.

## [0.1.20] - 2026-12-30

### Changed

- Rebuilt for Papote 0.2.1.

## [0.1.19] - 2026-12-29

### Changed

- What fails is told in a toast, never drawn in the tab or the Mockups pane: mockups or a mockup that could not be read say "… not loaded" in their place, with **Retry** (on the toast too), and what was read before stays shown. A read the tab or the pane makes again by itself tells the same failure once.
- In Ctrl K, the line under a mockup's name is its folder, then its kind (Papote UI, Wireframe or HTML); it was the folder alone, and nothing for a mockup in no folder.
- New mockup and Rename or move say under the name what to type when it is empty, too long or taken in that folder, and the error goes as soon as it is edited; a write the backend then refuses says why at the top of the dialog, which stays open with what was typed. A dialog or a delete is busy while its write runs, and a second submit does nothing. The buttons name the act: **Create mockup**, **Save**, **Delete mockup**.
- Every change that ends well says so in one short toast ("Mockup created", "Saved", "… deleted"); the green line in the tab is gone. A delete asks "Delete {name}?" and says which file goes and what stays.
- **Edit** is **Edit in Files**, named for its mockup, and opens the file as Text. The header's actions fold into its menu as the tab narrows (Rename or move, Delete mockup), Edit in Files last; the wand sits in the header, and the line under the title is the file's path in every mode, the mode's note going to the body.
- A live mockup is laid out at its own width rather than squeezed into the tab, in a box that scrolls sideways; a mockup taller than the room left scrolls both ways inside it, so its sideways bar stays in view. Source shows one wrapped block, ready to paste, with Copy.
- Cards name the mockup's kind in words; the pane's search reads "Search mockups", and a result is the mockup's name as a link, then its folder. The kinds' descriptions are in plain words.
- A `ui` mockup's `ui-checkbox` takes `done` (a done to-do: its label struck through). The guide says when a `ui-scroll` is capped at 24rem and when it fills its room.
- Rebuilt for Papote 0.2.0.

### Fixed

- In Ctrl K, when more mockups match than are listed, the mockups whose name starts with the first word typed are the ones listed. Any other match could take their place.

## [0.1.15] - 2026-12-18

### Changed

- Rebuilt for Papote 0.1.17.

## [0.1.14] - 2026-12-18

### Changed

- Rebuilt for Papote 0.1.16.

## [0.1.13] - 2026-12-17

### Changed

- Rebuilt for Papote 0.1.15.

## [0.1.12] - 2026-12-16

### Changed

- Rebuilt for Papote 0.1.14.

## [0.1.11] - 2026-12-13

### Changed

- Rebuilt for Papote 0.1.13.
- Its backend builds with Rust 1.90.

## [0.1.10] - 2026-12-13

### Changed

- Rebuilt for Papote 0.1.12.

## [0.1.9] - 2026-12-11

### Changed

- Rebuilt for Papote 0.1.11.

## [0.1.8] - 2026-12-10

### Changed

- Rebuilt for Papote 0.1.10.

## [0.1.7] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.9.

## [0.1.6] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.8.

## [0.1.5] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.7, which fixes plugin tabs that could not load their data since 0.1.6 ("unknown argument _meta").

## [0.1.4] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.6.

## [0.1.3] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.5.

## [0.1.2] - 2026-12-06

### Changed

- Rebuilt for Papote 0.1.4.

The first release (the Mockups tab and pane, three kinds of mockup, the mockup fences, `mockup:` links, the conversation card, six tools and the designer agent) and the other versions before 0.1.2 predate this file.
