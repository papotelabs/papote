# Graph widget

**`ui-graph` draws boxes and arrows a view gives as data: the shell lays them out and draws them, so a plugin needs no layout code and no SVG of its own.** The [[Docker plugin]]'s Connections view uses it; anything with nodes and links (a pipeline, dependencies, services) can.

## The contract (`packages/plugin/src/graph.ts`)
| Prop | |
|---|---|
| `label` | Required, for assistive software |
| `nodes` | `{ id, label?, detail?, tone?, group?, dim? }[]`, at most 500 |
| `edges` | `{ from, to, label?, tone?, dashed? }[]`, at most 2,000; unknown ends and self-loops are dropped |
| `groups` | `{ id, label }[]`: a dashed box around the nodes naming it |
| `direction` | `right` (default) or `down` |
| `selected` | A node outlined; changing it does not redraw |
| `fit` | `width` (default) or `none`, as `ui-svg` |
| `empty` | Said when there is no node |

Event **`select { id }`**: a node pressed, or Enter or Space on it (each node is a focusable `role="button"` named by its label and detail).

## Layout (`shell/src/ui/lib/diagrams/graphLayout.ts`, pure)
1. Cycles broken by depth-first search (back edges kept for drawing, ignored for layering).
2. Layers by the longest path from the sources.
3. Order in each layer by the mean place of neighbours, four sweeps down and up; a group's nodes kept together.
4. Box sizes from their words (90–260 px), layers 72 px apart, each layer centred.
5. Forward edges are curves from side to side; back and same-layer edges loop outside. Edges are not routed around boxes, so a long edge across many layers may cross one.

## Drawing (`shell/src/ui/plugins/RemoteGraph.tsx`)
An SVG in the theme's Tailwind colours (tones as `ui-badge`), arrowheads per tone, long words cut with a `<title>`. Shown in `DiagramViewer`, so zoom, pan and maximise are `ui-svg`'s. **The drawing is made again only when nodes, edges, groups or direction change** (compared as JSON), so a view that reads the same graph every few seconds keeps the person's zoom.
