// The library's grid, scroll box, table, progress bar, empty state and avatar: `ui-grid`,
// `ui-grid-cell`, `ui-scroll`, `ui-table`, `ui-progress`, `ui-empty` and `ui-avatar` of the
// plugin contract (packages/plugin/src/display.ts), for plugin views and the shell alike. None
// sends anything: each is drawn from its props. The empty state and the avatar are the brand's own
// (ui/brand), so a plugin's look like the core's.

import { For, Show, createSignal, onCleanup, onMount, splitProps, type JSX } from "solid-js";
import { SCROLL_FOCUS } from "./scrollFocus";
import { useKeptScroll } from "./keptScroll";
import type { Gap, Size, TableSort, Tone } from "@papote/plugin";
import { TABLE_PLUS } from "./data/dataLook";
import { ariaSortOf, nextSort, rowWindow } from "./data/dataModel";
import { gapStepOf, type DrawnColumn, type GridPlace } from "../../plugins/components";
import { NameAvatar } from "../brand/Avatar";
import { EmptyState } from "../brand/EmptyState";
import { Icon } from "./Icon";
import { GAP } from "./look";
import { AVATAR_LABELLED, AVATAR_SIZE_OF, GRID, panelLook, GRID_CELL, GRID_CELL_DOC, GRID_CELL_FIT, GRID_CELL_FOLD, GRID_CELL_FIXED, GRID_CELL_HEAD, GRID_FIXED_ROWS, GRID_GAP_VAR, PROGRESS, PROGRESS_FILL, PROGRESS_UNKNOWN, SCROLL, SCROLL_WIDE, SCROLL_WIDE_CONTENT, TABLE } from "./displayLook";
import { GRID_CELL_PICKED } from "./gridEditLook";
import type { DropSide, ReorderTarget } from "./listOrder";
import type { BarSegment } from "./meters/meterModel";
import { BAR_ANCHOR, BAR_MARK, BAR_SEGMENTED, SEGMENT_FILL } from "./meters/meterLook";
import { classes, cx, toneAttr, type Native } from "./native";
import { createRowDrag } from "./rowDrag";
import { RowStopContext, hideClass, type RowStop } from "./tableRow";

export { TableCell, TableGrip, TableLead, TableLine, TableRow, TableSpanCell, hideClass } from "./tableRow";

/**
 * `columns` equal columns, `gap` apart (2 by default); one column under the `regular` width of its
 * box, unless `fold` is false (its cells then keep their places at any width). `fixedRows`: rows of the shell's row height at least, for cells of a fixed number of rows.
 */
export function Grid(props: Native<HTMLDivElement> & { columns: number; gap?: Gap; fixedRows?: boolean; fold?: boolean; children?: JSX.Element }) {
  const [own, rest] = splitProps(props, ["columns", "gap", "fixedRows", "fold", "children", "class"]);
  const step = () => gapStepOf(own.gap);
  return (
    <div
      {...rest}
      class={classes(cx(GRID, GAP[step()], own.fixedRows === true && GRID_FIXED_ROWS, own.fixedRows === true && GRID_GAP_VAR[step()]), own.class)}
      style={{ "--grid-cols": String(own.columns) }}
      data-columns={own.columns}
      data-fold={own.fold === false ? "off" : undefined}
    >
      {own.children}
    </div>
  );
}

const SORT_ICON = { ascending: "arrow-up", descending: "arrow-down", none: "arrow-up-down" } as const;

const line = (start: number | "auto", span: number) => (start === "auto" ? `auto / span ${span}` : `${start} / span ${span}`);

/**
 * One cell of a {@link Grid}, at `place`. In a `fixedRows` grid it is exactly its rows tall, or,
 * `fit`, as tall as its content (one row at least) at the top of its row, whatever its
 * neighbours' height; elsewhere it stretches to its row. `picked`: an editable grid's gesture holds it.
 */
export function GridCell(props: Native<HTMLDivElement> & { place: GridPlace; fixedRows?: boolean; fold?: boolean; picked?: boolean; children?: JSX.Element }) {
  const [own, rest] = splitProps(props, ["place", "fixedRows", "fold", "picked", "children", "class"]);
  const fixed = () => own.fixedRows === true && own.place.fit !== true;
  const look = () => cx(
    GRID_CELL,
    GRID_CELL_HEAD,
    own.fold !== false && GRID_CELL_FOLD,
    own.fixedRows === true && GRID_CELL_DOC,
    fixed() && GRID_CELL_FIXED,
    own.fixedRows === true && own.place.fit === true && GRID_CELL_FIT,
    own.picked === true && GRID_CELL_PICKED,
  );
  return (
    <div
      {...rest}
      class={classes(look(), own.class)}
      style={{
        "--cell-col": line(own.place.column, own.place.columns),
        "--cell-row": line(own.place.row, own.place.fit === true ? 1 : own.place.rows),
        "--cell-h": fixed() ? String(own.place.rows) : undefined,
      }}
    >
      {own.children}
    </div>
  );
}

/**
 * A framed surface, its children in a column (a dashboard's panel). With `label`, a named region
 * (`<section>`); without, a plain box. `lent`: another plugin's content; `missing`: not there.
 * `tone` (but `neutral`): a notice box, filled in the tone, padded, as tall as its content.
 */
export function Panel(props: Omit<Native<HTMLElement>, "ref"> & { label?: string; lent?: boolean; missing?: boolean; tone?: Tone; children?: JSX.Element }) {
  const [own, rest] = splitProps(props, ["label", "lent", "missing", "tone", "children", "class"]);
  const look = () => classes(panelLook(own), own.class);
  return (
    <Show when={own.label} fallback={<div {...rest} class={look()}>{own.children}</div>}>
      {(label) => <section {...rest} class={look()} aria-label={label()}>{own.children}</section>}
    </Show>
  );
}

/**
 * A box whose content scrolls; `label` names it, as a region the keyboard can scroll. With
 * `contentWidth` (px), the content is at least that wide and the box scrolls sideways when narrower.
 * With `keep`, its scroll place is kept under that name and put back when drawn again (keptScroll.ts).
 */
export function Scroll(props: Native<HTMLElement> & { label: string; contentWidth?: number; keep?: string; children?: JSX.Element }) {
  const [own, rest] = splitProps(props, ["label", "contentWidth", "keep", "children", "class", "ref"]);
  const keptRef = useKeptScroll(() => own.keep);
  return (
    <section
      {...rest}
      ref={(el) => {
        keptRef(el);
        if (typeof own.ref === "function") own.ref(el);
      }}
      class={classes(own.contentWidth === undefined ? SCROLL : SCROLL_WIDE, own.class)} role="region" aria-label={own.label} {...SCROLL_FOCUS}>
      <Show when={own.contentWidth} fallback={own.children}>
        {(w) => <div class={SCROLL_WIDE_CONTENT} style={{ "--content-w": `${w()}px` }}>{own.children}</div>}
      </Show>
    </section>
  );
}

/**
 * A table's rows that move by drag: `target` says where `key` dropped on the `side` half of row
 * `over` would go (null: nowhere, the line is not drawn), `drop` moves it there. Rows that move
 * carry `data-reorder` and their key in `data-key`.
 */
export interface TableReorder {
  target: (key: string, over: string, side: DropSide) => ReorderTarget | null;
  drop: (key: string, to: ReorderTarget) => void;
}

/**
 * A table under `columns`; its children are the rows ({@link TableRow}). Wider than its box, it
 * scrolls sideways there, and only then is that box a focusable region (named as the table), so the
 * keyboard can scroll it without a second stop and name on every table. With rows that take focus
 * it is a `grid` (where `aria-selected` on a row is read) with one tab stop: the row last focused,
 * else the selected one, else the table, which hands the focus to its first row. With `reorder`,
 * a row is dragged (rowDrag.ts) to where `reorder` says.
 */
export function Table(props: Native<HTMLDivElement> & {
  label: string;
  columns: readonly DrawnColumn[];
  /** The sort in force: `aria-sort` on its heading. */
  sort?: TableSort | null;
  /** A sortable heading was pressed: the sort it asks for. */
  onSort?: (sort: TableSort) => void;
  /** A long table: only the rows `[from, to)` near the window are drawn, `rows` makes them. */
  virtual?: { count: number; rows: (from: number, to: number) => JSX.Element };
  reorder?: TableReorder;
  /** The owner's name for this table (useKept.ts): its scroll place is kept under it. */
  keep?: string;
  children?: JSX.Element;
}) {
  const [own, rest] = splitProps(props, ["label", "columns", "sort", "onSort", "virtual", "reorder", "keep", "children", "class"]);
  const keptRef = useKeptScroll(() => own.keep);
  const drag = createRowDrag({
    enabled: () => own.reorder !== undefined,
    moving: (key) => [key],
    target: (keys, over, side) => (keys[0] === undefined ? null : own.reorder?.target(keys[0], over, side) ?? null),
    drop: (keys, to) => { if (keys[0] !== undefined) own.reorder?.drop(keys[0], to); },
    item: "tr[data-reorder]",
  });
  const [wide, setWide] = createSignal(false);
  const [top, setTop] = createSignal(0);
  const [height, setHeight] = createSignal(0);
  const [rowHeight, setRowHeight] = createSignal(0);
  const [focusedRow, setFocusedRow] = createSignal<HTMLElement>();
  const [selectableRows, setSelectableRows] = createSignal(0);
  const [selectedRows, setSelectedRows] = createSignal(0);
  const rowStop: RowStop = {
    focused: focusedRow,
    setFocused: setFocusedRow,
    count: (what, by) => { (what === "selectable" ? setSelectableRows : setSelectedRows)((n) => n + by); },
    takeClick: () => drag.takeClick(),
  };
  const grid = () => selectableRows() > 0;
  // No row holds the tab stop yet (none focused, none selected): the table does.
  const tableStop = () => grid() && focusedRow() === undefined && selectedRows() === 0;
  let box: HTMLDivElement | undefined;
  let table: HTMLTableElement | undefined;
  onMount(() => {
    if (!box || !table) return;
    const measured = box;
    const grid = table;
    const watch = new ResizeObserver(() => {
      setWide(measured.scrollWidth > measured.clientWidth + 1);
      setHeight(measured.clientHeight);
      const row = grid.querySelector<HTMLElement>("tbody tr.ui-table-row");
      if (row && row.offsetHeight > 0) setRowHeight(row.offsetHeight);
    });
    watch.observe(measured);
    watch.observe(table);
    onCleanup(() => { watch.disconnect(); });
  });
  const win = () => rowWindow(own.virtual?.count ?? 0, top(), height(), rowHeight());
  const hides = () => own.columns.some((c) => c.hideBelow !== undefined);
  const sorted = (i: number) => ariaSortOf(own.sort ?? null, i);
  return (
    <div
      {...rest}
      ref={(el) => {
        box = el;
        keptRef(el);
      }}
      class={classes(cx(TABLE.wrap, hides() && TABLE_PLUS.container, own.virtual && TABLE_PLUS.scroller), own.class)}
      role={wide() || own.virtual ? "region" : undefined}
      aria-label={wide() || own.virtual ? own.label : undefined}
      tabindex={wide() || own.virtual ? "0" : undefined}
      onScroll={(e) => { if (own.virtual) setTop(e.currentTarget.scrollTop); }}
      {...drag.handlers}
    >
      <table
        ref={table}
        class={TABLE.table}
        role={grid() ? "grid" : undefined}
        aria-label={own.label}
        aria-rowcount={own.virtual ? own.virtual.count + 1 : undefined}
        tabindex={tableStop() ? 0 : undefined}
        onFocus={(e) => { if (e.target === e.currentTarget) e.currentTarget.querySelector<HTMLElement>("tbody tr[tabindex]")?.focus(); }}
      >
        <thead>
          <tr>
            <For each={own.columns}>
              {(c, i) => (
                <th scope="col" class={cx(TABLE.th, TABLE[c.align], hideClass(c.hideBelow))} aria-sort={c.sortable ? sorted(i()) : undefined}>
                  <Show when={c.sortable} fallback={c.label}>
                    <button type="button" class={TABLE_PLUS.sortButton} onClick={() => { own.onSort?.(nextSort(own.sort ?? null, i())); }}>
                      {c.label}
                      <Icon name={SORT_ICON[sorted(i())]} class={sorted(i()) === "none" ? "opacity-40" : undefined} />
                    </button>
                  </Show>
                </th>
              )}
            </For>
          </tr>
        </thead>
        <tbody>
          <RowStopContext.Provider value={rowStop}>
          <Show when={own.virtual} fallback={own.children}>
            {(v) => (
              <>
                <tr role="presentation" style={{ "block-size": `${String(win().before)}px` }}><td colSpan={own.columns.length || 1} class="border-0 p-0" /></tr>
                {v().rows(win().from, win().to)}
                <tr role="presentation" style={{ "block-size": `${String(win().after)}px` }}><td colSpan={own.columns.length || 1} class="border-0 p-0" /></tr>
              </>
            )}
          </Show>
          </RowStopContext.Provider>
        </tbody>
      </table>
    </div>
  );
}

/**
 * A progress bar: `value` out of `max`, or `progress` null when it is not known (a bar slides
 * along). `valueText` says it in words for assistive software (`3 of 8 files`).
 */
export function Progress(props: Native<HTMLDivElement> & {
  label: string;
  progress: { value: number; max: number } | null;
  tone?: Tone;
  valueText?: string;
  /** Parts instead of one fill (the meters' bar model). */
  segments?: readonly BarSegment[] | null;
  /** A threshold mark's place, in percent of the bar. */
  mark?: number | null;
}) {
  const [own, rest] = splitProps(props, ["label", "progress", "tone", "valueText", "segments", "mark", "class"]);
  const percent = () => (own.progress ? (own.progress.value / own.progress.max) * 100 : null);
  const parts = () => (own.segments && own.segments.length > 0 ? own.segments : null);
  const base = () => {
    if (parts()) return BAR_SEGMENTED;
    return own.progress ? PROGRESS : PROGRESS_UNKNOWN;
  };
  return (
    <div
      {...rest}
      class={classes(cx(base(), PROGRESS_FILL[toneAttr(own.tone)], own.mark != null && BAR_ANCHOR), own.class)}
      role="progressbar"
      aria-label={own.label}
      aria-valuemin={0}
      aria-valuemax={own.progress?.max}
      aria-valuenow={own.progress?.value}
      aria-valuetext={own.valueText}
      data-tone={toneAttr(own.tone)}
    >
      <Show when={parts()} fallback={<i style={percent() === null ? undefined : { "inline-size": `${String(percent())}%` }} />}>
        {(list) => <For each={list()}>{(s) => <i class={SEGMENT_FILL[s.tone]} style={{ "inline-size": `${String(s.percent)}%` }} title={s.label || undefined} />}</For>}
      </Show>
      {/* A mark at 0 (the bar's start) is drawn too: `when` is a test, not the value. */}
      <Show when={own.mark != null}><b class={BAR_MARK} style={{ "inset-inline-start": `calc(${String(Math.min(own.mark ?? 0, 100))}% - 1px)` }} aria-hidden="true" /></Show>
    </div>
  );
}

/** An empty state: `title`, the line `text`, an `icon` above them, and its `actions` (none when absent). */
/** A plugin's empty state; `compact` (inside a card or a panel): the icon beside the words, as tall as they are. */
export function Empty(props: { title: string; text?: string; icon?: string; level: 1 | 2 | 3 | 4 | 5 | 6; actions?: JSX.Element; compact?: boolean }) {
  return (
    <EmptyState
      area={props.compact === true ? "popover" : "pane"}
      layout={props.compact === true ? "compact" : "stacked"}
      name="plugin"
      level={props.level}
      title={props.title}
      icon={props.icon ? <Icon name={props.icon} /> : undefined}
      actions={props.actions}
    >
      {props.text}
    </EmptyState>
  );
}

/** A face from `name`; decorative unless `label` names it. */
export function Avatar(props: { name: string; label?: string; shape?: "circle" | "square"; size?: Size }) {
  const face = () => <NameAvatar name={props.name} shape={props.shape ?? "circle"} size={AVATAR_SIZE_OF[props.size ?? "regular"]} />;
  return (
    <Show when={props.label} fallback={<span class={AVATAR_LABELLED} aria-hidden="true">{face()}</span>}>
      {(label) => <span class={AVATAR_LABELLED} role="img" aria-label={label()}>{face()}</span>}
    </Show>
  );
}
