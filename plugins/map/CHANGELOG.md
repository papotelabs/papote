# Changelog

All notable changes to the Map plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- The map keeps where you left it (its centre and zoom) and the place selected, which is now in the tab's address, when you switch tabs, reload or restart Papote; the Add or Edit place form left open comes back with what you typed, and is dropped when the place it edits is gone.

## [0.1.5] - 2026-12-30

### Changed

- Rebuilt for Papote 0.2.1.

## [0.1.4] - 2026-12-29

### Added

- The mouse on the map: drag to move it, scroll to zoom around the cursor, click the map to add a place there, click a pin to pick it. Every move keeps its button, for the keyboard.

### Changed

- A compact header, and a map that follows the tab's width.
- The header's east and west buttons move the map by half its width, and by a quarter of the world at most, so they still move a map zoomed all the way out.
- The tile cache is capped at about 50 MB: the tiles used longest ago are removed first. A larger cache left by an earlier version is cut down at the first map drawn.
- The plugin, its tab and its panel use the `map` icon.
- What fails is told in a toast, never drawn in the tab or the **Places** panel: places that could not be read say "Places not loaded" in their place, with **Retry** (on the toast too), and the places read before stay shown. A map that could not be drawn is told the same way, with **Retry**. A read the tab or the panel makes again by itself tells the same failure once.
- The place form tells what is wrong under each wrong field, all at once, and the error goes when the field is edited; a place the backend did not save is the form's own error, with the backend's words. The form stays open with what was typed. A place not deleted is told in a toast.
- A place added or saved is told once, in a toast, rather than in a line that stayed in the tab; a link to a place no longer on the map is a warning toast.
- The places table keeps every fact at any width: the note is a quiet line under the name, the coordinates are shown with four decimals, the actions come last. The tab says "Reading the places…" while it first reads them.
- The credit to OpenStreetMap is written once, in the map; the link under it reads **Map licence**.
- The delete dialog says which place goes and its button reads **Delete place**; the add form's button reads **Add place**.
- A change that takes over a second says so ("Saving …", "Deleting …"), then how it ended, in the same toast.
- The **Places** panel lists each place as a link, one a line, named by the place's name, so a long name wraps instead of being cut at a narrow width; it says "Reading the places…" while it reads, and with no place it shows an empty state with **Open Map**. Its map's label gives the centre with four decimals.
- Rebuilt for Papote 0.2.0.

### Fixed

- A place name over 80 characters is no longer cut without a word: the Name field says its limit, and a longer name is told under it as it is typed.
- A map of many places with long names is no longer cleared for being too large: the names are counted first, and the tiles that no longer fit are drawn grey.

## [0.1.0] - 2026-12-19

### Added

- A Map tab drawn from OpenStreetMap's tiles: pan, zoom, and the workspace's places on it, each a pin with a name and an optional note, added where the cross in the middle stands or by its coordinates, edited and removed from the list.
- The places in `.papote/map/places.json`, written only by the plugin's sandboxed backend.
- A **Places** panel for the Dashboard; a place opens the tab on it.
- Agent tools: `list_places`, `add_place` and `remove_place`.
- The tiles fetched from `tile.openstreetmap.org` only, with a User-Agent naming Papote, and kept in the plugin's cache folder for a week.
