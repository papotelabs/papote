# Map

A Papote plugin: a **Map** tab drawn from OpenStreetMap's tiles, with the workspace's own places, and a **Places** panel for the Dashboard.

- **The tab** has a compact header (the centre and zoom as its subtitle, the map's actions on the right) and a map as wide as the tab: drag to pan, scroll to zoom around the pointer, click to add a place there, click a pin to pick it. The header's actions do the same from the keyboard. A place is a pin with a name and an optional note: **Add place here** puts one where the cross in the middle stands (its coordinates can be typed in the form too); the list edits and deletes them, and picking one centres the map on it. `/w/<workspace>/map?place=<id>` opens the tab on a place.
- **The panel** (`dashboard.panel`, `places`) shows the places on a small map, and each as a link that opens the tab on it.
- **Agent tools**: `list_places`, `add_place`, `remove_place`.

## Where things are

| What | Where |
|---|---|
| The places | `.papote/map/places.json` in the workspace: `{ "version": 1, "places": [ { "id", "name", "note", "lat", "lon" } ] }` |
| The tiles | The plugin's own cache folder (`/cache/tiles/<z>/<x>/<y>.png` in the sandbox), fresh a week, about 50 MB at most: the tiles used longest ago (their access time) are deleted first |

The backend never writes over a places file it cannot read (bad JSON, a newer `version`, a place out of shape): the change is refused with what is wrong. Keys of a place it does not know are written back unchanged.

## How the map is drawn

A view runs in a Web Worker with Papote's `ui-*` components only, and the shell shows images as `data:` URLs only. So the backend fetches the tiles from `https://tile.openstreetmap.org` (with a User-Agent naming Papote, as the [tile usage policy](https://operations.osmfoundation.org/policies/tiles/) asks), and answers the handler `image` with the whole map as one SVG: the tiles inlined as PNGs, the pins, the cross and the attribution. The views show it with `ui-image`. `ui-image` sends the view its clicks, drags and wheel steps in the image's own pixels, which the view turns into places with the same Web Mercator (`views/geo.ts`). A view is told its size class, not its pixels, so the map is drawn at a size per class (640 × 640, 1024 × 640, 1536 × 864; at most 1600 × 1024 and 1.8 MB of tiles) and `contain` shrinks it to the tab's width. A drag moves the map when it ends: each map is a new SVG of many tiles.

Map data © [OpenStreetMap contributors](https://www.openstreetmap.org/copyright), under the ODbL.

## Permissions

| Item | Why |
|---|---|
| `files.write:${workspace}/.papote/map` | The places file |
| `network:https://tile.openstreetmap.org` | The tiles, fetched by the backend |

## Building and testing

```
pnpm build        # views (esbuild) and the backend (wasm32-wasip2) into dist/
pnpm test         # vitest, cargo fmt --check, cargo test
pnpm typecheck
pnpm lint         # clippy -D warnings on the backend
```

| File | What |
|---|---|
| `backend/src/geo.rs` | Web Mercator: tiles for a view, a place's pixel |
| `backend/src/places.rs` | The places file: read, check, change, write |
| `backend/src/tiles.rs` | Tiles from the cache or the server |
| `backend/src/render.rs` | The map as an SVG |
| `backend/src/plugin.rs` | Handlers and tools |
| `views/tab.ts`, `views/placeForm.ts` | The tab and its form |
| `views/panel.ts` | The Dashboard panel |
| `views/geo.ts`, `views/model.ts` | Panning, framing, checks |
