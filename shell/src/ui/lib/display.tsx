// The library's grid, scroll box, table, progress bar, empty state and avatar: `ui-grid`,
// `ui-grid-cell`, `ui-scroll`, `ui-table`, `ui-progress`, `ui-empty` and `ui-avatar` of the
// plugin contract (packages/plugin/src/display.ts), for plugin views and the shell alike. None
// sends anything: each is drawn from its props. The empty state and the avatar are the brand's own
// (ui/brand), so a plugin's look like the core's.

import { For, Show, createContext, createEffect, createSignal, onCleanup, onMount, splitProps, useContext, type Accessor, type JSX } from "solid-js";
import type { Gap, Size, TableSort, Tone } from "@papote/plugin";
import { TABLE_PLUS } from "./data/dataLook";
import { ariaSortOf, nextSort, rowWindow } from "./data/dataModel";
import { gapStepOf, type DrawnColumn, type GridPlace } from "../../plugins/components";
import { NameAvatar } from "../brand/Avatar";
import { EmptyState } from "../brand/EmptyState";
import { Icon } from "./Icon";
import { GAP, MIRROR_RTL } from "./look";
import { lib } from "./libStrings";
import { AVATAR_LABELLED, AVATAR_SIZE_OF, GRID, panelLook, GRID_CELL, GRID_CELL_FIT, GRID_CELL_FOLD, GRID_CELL_FIXED, GRID_FIXED_ROWS, GRID_GAP_VAR, PROGRESS, PROGRESS_FILL, PROGRESS_UNKNOWN, SCROLL, TABLE } from "./displayLook";
import { GRID_CELL_PICKED } from "./gridEditLook";
import type { BarSegment } from "./meters/meterModel";
import { BAR_ANCHOR, BAR_MARK, BAR_SEGMENTED, SEGMENT_FILL } from "./meters/meterLook";
import { classes, cx, inControl, toneAttr, type Native } from "./native";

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
 * `fit`, one row that grows with its content. `picked`: an editable grid's gesture holds it.
 */
export function GridCell(props: Native<HTMLDivElement> & { place: GridPlace; fixedRows?: boolean; fold?: boolean; picked?: boolean; children?: JSX.Element }) {
  const [own, rest] = splitProps(props, ["place", "fixedRows", "fold", "picked", "children", "class"]);
  const fixed = () => own.fixedRows === true && own.place.fit !== true;
  return (
    <div
      {...rest}
      class={classes(cx(GRID_CELL, own.fold !== false && GRID_CELL_FOLD, fixed() && GRID_CELL_FIXED, own.fixedRows === true && own.place.fit === true && GRID_CELL_FIT, own.picked === true && GRID_CELL_PICKED), own.class)}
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

/** A box whose content scrolls; `label` names it, as a region the keyboard can scroll. */
export function Scroll(props: Native<HTMLElement> & { label: string; children?: JSX.Element }) {
  const [own, rest] = splitProps(props, ["label", "children", "class"]);
  return (
    <section {...rest} class={classes(SCROLL, own.class)} aria-label={own.label} tabindex="0">
      {own.children}
    </section>
  );
}

/**
 * What a table tells its rows when they are selectable: which row holds the tab stop (one for the
 * whole table, the arrows move along the rows), and how many rows are selectable and selected.
 */
interface RowStop {
  /** The row last focused, while it is drawn. */
  focused: Accessor<HTMLElement | undefined>;
  setFocused: (row: HTMLElement | undefined) => void;
  count: (what: "selectable" | "selected", by: 1 | -1) => void;
}

const RowStopContext = createContext<RowStop>();

/**
 * A table under `columns`; its children are the rows ({@link TableRow}). Wider than its box, it
 * scrolls sideways there, and only then is that box a focusable region (named as the table), so the
 * keyboard can scroll it without a second stop and name on every table. With selectable rows it is
 * a `grid` (where `aria-selected` on a row is read) with one tab stop: the row last focused, else
 * the selected one, else the table, which hands the focus to its first row.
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
  children?: JSX.Element;
}) {
  const [own, rest] = splitProps(props, ["label", "columns", "sort", "onSort", "virtual", "children", "class"]);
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
      ref={box}
      class={classes(cx(TABLE.wrap, hides() && TABLE_PLUS.container, own.virtual && TABLE_PLUS.scroller), own.class)}
      role={wide() || own.virtual ? "region" : undefined}
      aria-label={wide() || own.virtual ? own.label : undefined}
      tabindex={wide() || own.virtual ? "0" : undefined}
      onScroll={(e) => { if (own.virtual) setTop(e.currentTarget.scrollTop); }}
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

/** The class that hides a column below a size class of the table's own box. */
export function hideClass(below: "regular" | "wide" | undefined): string | undefined {
  if (below === "regular") return TABLE_PLUS.hideRegular;
  return below === "wide" ? TABLE_PLUS.hideWide : undefined;
}

/**
 * A row. `kind` `total` or `group`: the totals row, or a band heading the rows after it.
 * `selectable`: a row the pointer and keys select (`selected` says whether it is: `aria-selected`).
 */
export function TableRow(props: Native<HTMLTableRowElement> & {
  kind?: "total" | "group";
  selectable?: boolean;
  selected?: boolean;
  /** A click or Space on a selectable row. */
  onPress?: () => void;
  /** A double-click or Enter on a selectable row. */
  onActivate?: () => void;
  /** → on a closed tree row (`true`) or ← on an open one (`false`). */
  onFold?: (open: boolean) => void;
  expanded?: boolean | null;
  children?: JSX.Element;
}) {
  const [own, rest] = splitProps(props, ["kind", "selectable", "selected", "onPress", "onActivate", "onFold", "expanded", "children", "class"]);
  const stop = useContext(RowStopContext);
  let self: HTMLTableRowElement | undefined;
  createEffect(() => {
    if (!stop || own.selectable !== true) return;
    stop.count("selectable", 1);
    onCleanup(() => { stop.count("selectable", -1); });
  });
  createEffect(() => {
    if (!stop || own.selectable !== true || own.selected !== true) return;
    stop.count("selected", 1);
    onCleanup(() => { stop.count("selected", -1); });
  });
  onCleanup(() => { if (stop && self !== undefined && stop.focused() === self) stop.setFocused(undefined); });
  /** One tab stop per table: this row when it was focused last, else when it is selected. */
  const tabStop = () => {
    if (own.selectable !== true) return undefined;
    if (!stop) return 0;
    const focused = stop.focused();
    if (focused !== undefined) return focused === self ? 0 : -1;
    return own.selected === true ? 0 : -1;
  };
  const step = (row: HTMLElement, next: boolean) => {
    const rows = [...(row.parentElement?.querySelectorAll<HTMLElement>("tr[tabindex]") ?? [])];
    rows[rows.indexOf(row) + (next ? 1 : -1)]?.focus();
  };
  const onKeyDown = (e: KeyboardEvent & { currentTarget: HTMLTableRowElement }) => {
    if (!own.selectable || inControl(e) || e.altKey || e.ctrlKey || e.metaKey) return;
    const fold = own.expanded == null ? null : !own.expanded;
    const arrow = e.key === "ArrowDown" || e.key === "ArrowUp";
    const folds = (e.key === "ArrowRight" && fold === true) || (e.key === "ArrowLeft" && fold === false);
    if (e.key !== " " && e.key !== "Enter" && !arrow && !folds) return;
    e.preventDefault();
    if (e.key === " ") own.onPress?.();
    else if (e.key === "Enter") own.onActivate?.();
    else if (arrow) step(e.currentTarget, e.key === "ArrowDown");
    else if (fold !== null) own.onFold?.(fold);
  };
  return (
    <tr
      {...rest}
      class={classes(cx(TABLE_PLUS.row, own.kind && TABLE_PLUS[own.kind], own.selectable && TABLE_PLUS.selectable), own.class)}
      role={own.selectable ? "row" : undefined}
      ref={(el) => { self = el; }}
      tabindex={tabStop()}
      aria-selected={own.selectable ? own.selected === true : undefined}
      onClick={(e) => { if (own.selectable && !inControl(e)) own.onPress?.(); }}
      onDblClick={(e) => { if (own.selectable && !inControl(e)) own.onActivate?.(); }}
      onKeyDown={onKeyDown}
      onFocus={(e) => { if (own.selectable === true && e.target === e.currentTarget) stop?.setFocused(e.currentTarget); }}
    >
      {own.children}
    </tr>
  );
}

export function TableCell(props: { align: "start" | "end"; hide?: "regular" | "wide"; children?: JSX.Element }) {
  return <td class={cx(TABLE.td, TABLE[props.align], hideClass(props.hide))}>{props.children}</td>;
}

/**
 * The lead of a tree row's first cell: a guide for each level of `depth`, then a chevron
 * (`expanded` true or false) that calls `onToggle`, or an empty space of its width (a leaf).
 */
export function TableLead(props: { depth: number; expanded: boolean | null; onToggle: () => void }) {
  return (
    <span class={TABLE_PLUS.lead}>
      <For each={Array.from({ length: props.depth }, (_, i) => i)}>{() => <span class={TABLE_PLUS.guide} aria-hidden="true" />}</For>
      <Show when={props.expanded !== null} fallback={<span class={TABLE_PLUS.spacer} aria-hidden="true" />}>
        <button type="button" class={TABLE_PLUS.chevron} aria-expanded={props.expanded === true} aria-label={lib(props.expanded === true ? "table.collapse" : "table.expand")} onClick={(e) => { e.stopPropagation(); props.onToggle(); }}>
          <Icon name={props.expanded === true ? "chevron-down" : "chevron-right"} class={props.expanded === true ? undefined : MIRROR_RTL} />
        </button>
      </Show>
    </span>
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
export function Empty(props: { title: string; text?: string; icon?: string; level: 1 | 2 | 3 | 4 | 5 | 6; actions?: JSX.Element }) {
  return (
    <EmptyState
      area="pane"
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
