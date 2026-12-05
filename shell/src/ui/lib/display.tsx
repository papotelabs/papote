// The library's grid, scroll box, table, progress bar, empty state and avatar: `ui-grid`,
// `ui-grid-cell`, `ui-scroll`, `ui-table`, `ui-progress`, `ui-empty` and `ui-avatar` of the
// plugin contract (packages/plugin/src/display.ts), for plugin views and the shell alike. None
// sends anything: each is drawn from its props. The empty state and the avatar are the brand's own
// (ui/brand), so a plugin's look like the core's.

import { For, Show, createSignal, onCleanup, onMount, splitProps, type JSX } from "solid-js";
import type { Gap, Size, Tone } from "@papote/plugin";
import { gapStepOf, type DrawnColumn, type GridPlace } from "../../plugins/components";
import { NameAvatar } from "../brand/Avatar";
import { EmptyState } from "../brand/EmptyState";
import { Icon } from "./Icon";
import { GAP } from "./look";
import { AVATAR_LABELLED, AVATAR_SIZE_OF, GRID, panelLook, GRID_CELL, GRID_CELL_FIT, GRID_CELL_FOLD, GRID_CELL_FIXED, GRID_FIXED_ROWS, GRID_GAP_VAR, PROGRESS, PROGRESS_FILL, PROGRESS_UNKNOWN, SCROLL, TABLE } from "./displayLook";
import { GRID_CELL_PICKED } from "./gridEditLook";
import { classes, cx, toneAttr, type Native } from "./native";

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
 * A table under `columns`; its children are the rows ({@link TableRow}). Wider than its box, it
 * scrolls sideways there, and only then is that box a focusable region (named as the table), so the
 * keyboard can scroll it without a second stop and name on every table.
 */
export function Table(props: Native<HTMLDivElement> & { label: string; columns: readonly DrawnColumn[]; children?: JSX.Element }) {
  const [own, rest] = splitProps(props, ["label", "columns", "children", "class"]);
  const [wide, setWide] = createSignal(false);
  let box: HTMLDivElement | undefined;
  let table: HTMLTableElement | undefined;
  onMount(() => {
    if (!box || !table) return;
    const measured = box;
    const watch = new ResizeObserver(() => { setWide(measured.scrollWidth > measured.clientWidth + 1); });
    watch.observe(measured);
    watch.observe(table);
    onCleanup(() => { watch.disconnect(); });
  });
  return (
    <div
      {...rest}
      ref={box}
      class={classes(TABLE.wrap, own.class)}
      role={wide() ? "region" : undefined}
      aria-label={wide() ? own.label : undefined}
      tabindex={wide() ? "0" : undefined}
    >
      <table ref={table} class={TABLE.table} aria-label={own.label}>
        <thead>
          <tr>
            <For each={own.columns}>{(c) => <th scope="col" class={cx(TABLE.th, TABLE[c.align])}>{c.label}</th>}</For>
          </tr>
        </thead>
        <tbody>{own.children}</tbody>
      </table>
    </div>
  );
}

export function TableRow(props: Native<HTMLTableRowElement> & { children?: JSX.Element }) {
  const [own, rest] = splitProps(props, ["children", "class"]);
  return <tr {...rest} class={classes("ui-table-row", own.class)}>{own.children}</tr>;
}

export function TableCell(props: { align: "start" | "end"; children?: JSX.Element }) {
  return <td class={cx(TABLE.td, TABLE[props.align])}>{props.children}</td>;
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
}) {
  const [own, rest] = splitProps(props, ["label", "progress", "tone", "valueText", "class"]);
  const percent = () => (own.progress ? (own.progress.value / own.progress.max) * 100 : null);
  return (
    <div
      {...rest}
      class={classes(cx(own.progress ? PROGRESS : PROGRESS_UNKNOWN, PROGRESS_FILL[toneAttr(own.tone)]), own.class)}
      role="progressbar"
      aria-label={own.label}
      aria-valuemin={0}
      aria-valuemax={own.progress?.max}
      aria-valuenow={own.progress?.value}
      aria-valuetext={own.valueText}
      data-tone={toneAttr(own.tone)}
    >
      <i style={percent() === null ? undefined : { "inline-size": `${String(percent())}%` }} />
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
