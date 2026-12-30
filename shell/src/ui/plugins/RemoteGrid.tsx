// The bridge of `ui-grid` and `ui-grid-handle` (wiki: Remote rendering, the display components;
// Dashboard plugin, "Dragging: a shell widget"). A grid wraps each child that is not a
// `ui-grid-cell` in a cell of its own, so every child is placed the same way. In its `editable`
// mode, a keyed cell placed at a column and a row gets a corner grip and gives its handle the
// gestures (ui/lib/gridEdit.ts); the view hears `move` or `resize` once, at the drop. The one-column
// layout (the grid's box under 48rem) offers no gesture. `roving` makes its buttons one tab stop,
// and Page Up or Down on one sends `page` to a view that listens (gridRoving.ts).

import { For, Show, createEffect, createMemo, createSignal, on, onCleanup, onMount, untrack } from "solid-js";
import type { Gap } from "@papote/plugin";
import { gridColumnsOf, gridMaxRowsOf, gridPlaceOf, textOf, type GridPlace } from "../../plugins/components";
import type { ElementNode } from "../../plugins/tree";
import { currentLocale } from "../../state/locale";
import { Grid as LibGrid, GridCell } from "../lib/display";
import { GridCellEditContext, GridGrip, GridHandle as LibGridHandle, GridKeys, GridLive, GridOutline, type GridCellEdit } from "../lib/GridEditParts";
import { createGridEdit, type Gesture } from "../lib/gridEdit";
import { outlineWord } from "../lib/gridEditText";
import { drawnSpot, type Spot } from "../lib/gridGeometry";
import { noteFocusLeaving, takeFocusLeft, watchGridRoving, type GridPage } from "./gridRoving";
import { RemoteChildren } from "./RemoteNodes";
import { flag, type Part } from "./remoteCtx";
import { observeSizeClass } from "./viewSize";

/** Where a child that is not a `ui-grid-cell` goes: the next free place, one cell. */
const NEXT_FREE: GridPlace = { column: "auto", row: "auto", columns: 1, rows: 1 };

/** A placed cell's spot; null when the grid places it (no column or row of its own). */
function spotOf(place: GridPlace): Spot | null {
  if (place.column === "auto" || place.row === "auto") return null;
  const spot: Spot = { column: place.column, row: place.row, columns: place.columns, rows: place.fit ? 1 : place.rows };
  if (place.fit) spot.fit = true;
  return spot;
}

/**
 * A resize by the keyboard says the outline's word in the cell's keys note, not in the outline: a
 * cell of one row has no room for its title, the note and a word at the outline's bottom.
 */
const wordInKeys = (g: Gesture): boolean => g.via === "key" && g.mode === "resize";

export const Grid: Part = (props) => {
  const columns = createMemo(() => gridColumnsOf(props.node.props.columns));
  const fixedRows = () => flag(props.node.props.fixedRows);
  const maxRows = () => gridMaxRowsOf(props.node.props.maxRows);
  const label = () => textOf(props.node.props.label);
  const [box, setBox] = createSignal<HTMLDivElement>();
  // The one-column layout follows the grid's own width, as its container query does.
  const [oneColumn, setOneColumn] = createSignal(false);
  onMount(() => {
    const el = box();
    if (el) onCleanup(observeSizeClass(el, (size) => { setOneColumn(size === "compact"); }));
  });
  const fold = () => props.node.props.fold !== false;
  const editable = () => flag(props.node.props.editable) && !(fold() && oneColumn());

  const cellOf = (id: string): ElementNode | null => {
    const n = props.ctx.rt.tree.nodes[id];
    return n?.kind === "element" && n.tag === "ui-grid-cell" ? n : null;
  };
  const keyOf = (cell: ElementNode): string => {
    const key = cell.props.key;
    return typeof key === "string" ? key : "";
  };
  /** The keyed cell `key`, placed: its spot and its name. */
  const keyed = (key: string): { spot: Spot; label: string } | null => {
    for (const id of props.node.children) {
      const cell = cellOf(id);
      if (!cell || keyOf(cell) !== key) continue;
      const spot = spotOf(gridPlaceOf(cell.props, columns()));
      return spot ? { spot, label: textOf(cell.props.label) || key } : null;
    }
    return null;
  };

  const edit = createGridEdit({
    grid: box,
    columns,
    maxRows,
    enabled: editable,
    cell: keyed,
    locale: currentLocale,
    onMove: (key, column, row) => { props.ctx.rt.event(props.node.id, "move", { key, column, row }); },
    onResize: (key, cols, rows) => { props.ctx.rt.event(props.node.id, "resize", { key, columns: cols, rows }); },
  });
  const held = (key: string) => {
    const g = edit.gesture();
    return g !== null && g.key === key ? g : null;
  };

  // `roving`: the buttons are one tab stop, and a redrawn cell keeps the focus (gridRoving.ts).
  const roving = () => flag(props.node.props.roving) && !flag(props.node.props.editable);
  const rovingKey = () => textOf(props.node.props.rovingKey);
  /** Page Up or Down: `page`, only to a view that listens, so another keeps the browser's scrolling. */
  const page = (p: GridPage): boolean => {
    if (!props.ctx.rt.tree.listens(props.node.id, "page")) return false;
    props.ctx.rt.event(props.node.id, "page", p);
    return true;
  };
  createEffect(() => {
    const el = box();
    if (!el || !roving()) return;
    // Untracked: its first sync reads `rovingKey`, which `rekey` follows without starting over.
    const watch = untrack(() => watchGridRoving(el, { view: props.ctx.rt, columns: () => (fold() && oneColumn() ? 1 : columns()), key: rovingKey, page }));
    onCleanup(watch.stop);
    createEffect(on(rovingKey, watch.rekey, { defer: true }));
  });
  /** A cell, keyed (`key`) or a child's own: takes the focus its key lost, and notes the one it holds as it goes. */
  const keepFocus = (own: () => HTMLDivElement | undefined, key: () => string) => {
    onMount(() => { const el = own(); if (el && roving()) takeFocusLeft(props.ctx.rt, el, key()); });
    onCleanup(() => { const el = own(), grid = box(); if (el && grid && roving()) noteFocusLeaving(props.ctx.rt, grid, el, key()); });
  };

  /** A child that is not a `ui-grid-cell`, in a cell of its own: a focus its redraw loses goes to the stop. */
  const Wrapped = (p: { id: string }) => {
    let own: HTMLDivElement | undefined;
    keepFocus(() => own, () => "");
    return <GridCell ref={own} place={NEXT_FREE} fixedRows={fixedRows()} fold={fold()}><RemoteChildren ids={[p.id]} ctx={props.ctx} /></GridCell>;
  };

  const Cell = (p: { cell: ElementNode }) => {
    const place = createMemo(() => gridPlaceOf(p.cell.props, columns()));
    const key = () => keyOf(p.cell);
    let own: HTMLDivElement | undefined;
    keepFocus(() => own, key);
    const movable = () => editable() && key() !== "" && spotOf(place()) !== null;
    const name = () => textOf(p.cell.props.label) || key();
    const cellEdit: GridCellEdit = {
      handle: () => (movable() ? edit.handlers(key(), "move") : null),
      picked: () => held(key())?.via === "key" && held(key())?.mode === "move",
      label: () => textOf(p.cell.props.label),
    };
    return (
      <GridCell ref={own} place={place()} fixedRows={fixedRows()} fold={fold()} picked={held(key()) !== null} data-node={p.cell.id} data-grid-key={key() || undefined}>
        <GridCellEditContext.Provider value={cellEdit}>
          <RemoteChildren ids={p.cell.children} ctx={props.ctx} />
        </GridCellEditContext.Provider>
        <Show when={movable()}>
          <GridGrip label={name()} handlers={edit.handlers(key(), "resize")} picked={held(key())?.via === "key" && held(key())?.mode === "resize"} cell={key()} />
        </Show>
        <Show when={(() => { const g = held(key()); return g?.via === "key" ? g : null; })()}>
          {(g) => <GridKeys label={name()} mode={g().mode} word={wordInKeys(g()) ? outlineWord(g().mode, g().spot, g().fits, currentLocale()) : undefined} />}
        </Show>
      </GridCell>
    );
  };

  return (
    <LibGrid
      ref={setBox}
      columns={columns()}
      gap={props.node.props.gap as Gap | undefined}
      fixedRows={fixedRows()}
      fold={fold()}
      role={label() ? "group" : undefined}
      aria-label={label() || undefined}
      data-node={props.node.id}
      data-editable={editable() ? "" : undefined}
    >
      <For each={props.node.children}>
        {(id) => (
          <Show when={cellOf(id)} keyed fallback={<Wrapped id={id} />}>
            {(cell) => <Cell cell={cell} />}
          </Show>
        )}
      </For>
      <Show when={edit.gesture()}>
        {(g) => <GridOutline spot={g().spot} drawn={drawnSpot(g().spot, columns(), maxRows())} fits={g().fits} mode={g().mode} locale={currentLocale()} fold={fold()} wordless={wordInKeys(g())} />}
      </Show>
      <Show when={flag(props.node.props.editable)}>
        <GridLive text={edit.live()} />
      </Show>
    </LibGrid>
  );
};

/** `ui-grid-handle`: its cell's move handle, drawn by the library from the cell's context. */
export const GridHandle: Part = (props) => (
  <LibGridHandle data-node={props.node.id}>
    <RemoteChildren ids={props.node.children} ctx={props.ctx} />
  </LibGridHandle>
);
