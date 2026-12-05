# Grid widget

**`ui-grid` is a layout the shell draws, and with `editable` it also owns the gestures that move and resize its cells: a worker cannot follow a pointer, so the shell does the hit-testing and the view receives one event at the drop.** For plugins that lay out panels, such as the [[Dashboard plugin]].

Code: `GridProps` in `packages/plugin/src/display.ts`, `components.ts`, `RemoteGrid.tsx`; the gestures in `shell/src/ui/lib/{gridGeometry,gridEdit,gridEditText,gridEditLook,gridFocus}.ts` and `GridEditParts.tsx`. Tests: `packages/plugin/test/{slot,display}.test.ts`, `shell/test/{hostedSlot,gridGeometry,display}.test.ts`.

## Props and events
**`ui-grid` `{ columns, gap?, fixedRows?, fold?, editable?, maxRows?, label? }`**, events `move { key, column, row }` and `resize { key, columns, rows: number | "fit" }`. `label` names it (`role="group"`).

- **`fold`**: `true` or absent folds the grid to one column under 48rem of its own width, ignoring every place and span; `fold: false` keeps `columns` and every cell's place and span at any width, the columns staying `minmax(0, 1fr)` so cells shrink to their share. A non-boolean counts as folding. It is a flag rather than a numeric minimum because a container query's width cannot come from a variable. Example: `v.el("ui-grid", { columns: 2, gap: 3, fold: false }, [a, b])`.
- **`fixedRows`**: rows of 6rem at least, the gap as `--grid-gap`; a cell of N `rows` is N rows and N − 1 gaps tall, in the one-column layout too, its content clipped (`overflow: hidden`; a frame scrolls its body with a `ui-scroll`); `rows: "fit"` is one row as tall as its content. Without `fixedRows`, rows follow their content.
- **`maxRows`**: 1 to 12, 12 when absent.
- **`ui-grid-cell`** takes `key` (its id in the grid's events), `label` (its name in the live region and on its grip; the key when absent), `column`, `row`, `columns`, `rows` (a number or `"fit"`). A cell without a `key`, or without its own `column` and `row`, cannot be moved.
- **`ui-grid-handle`** (no props, no events, any children): the move handle of the cell it is in, at any depth, usually the frame's title. A button in an editable grid, its text alone elsewhere. A view hosted inside the cell never reaches the cell (`RemoteView` resets the context), so a lent panel cannot move its host's cells.

## Editing
With `editable`, each keyed, placed cell gets the shell's own **corner grip** ("Resize Runs: drag, or press Space then the arrows"), and its `ui-grid-handle` becomes a button.

- **Pointer**: a mouse or pen starts after 4 px; a finger held still for 450 ms (moving 8 px before that is a scroll), and the page does not scroll during the drag.
- **Keyboard**: Space or Enter picks the cell up, the arrows move (or, on the grip, resize) by a column or a row, Space or Enter drops, Escape cancels; the arrows mirror in a right-to-left page. The keyboard stays inside the grid: never past an edge, the last column or `maxRows`. A resize starts from the cell's size; a fitting cell kept at one row stays `fit`. A note in the held cell lists the keys.
- **Hit-testing** is the shell's: it measures the grid's resolved tracks (rows past the last at the smallest row's height) and turns the pointer into a cell. It draws an outline as an in-flow item on the target (so a view should place every cell of an editable grid itself): a translucent accent with a word, dashed when it fits, dotted and hatched when refused (outside the grid, past `maxRows`). Other cells do not move during the drag; the picked cell keeps its place, ringed. A live region (`role="status"`) announces each step ("Runs: column 2, row 1, 2 columns wide") and the result ("Runs moved to column 1, row 4.").
- **One event at the drop**, none while it lasts, and none for a cancel (Escape, blur, `pointercancel`), a drop where the cell already was, or a refused drop. The view decides the layout (the Dashboard runs `placePanel` or `resizePanel`, writes its file and sends the new positions); a drop on an occupied cell is the same event. The shell clamps children to the grid, so a view that sends a bad position cannot draw outside it.
- Editing is off in the one-column layout (the grid's box under 48rem, read by a `ResizeObserver`), unless `fold: false`.
