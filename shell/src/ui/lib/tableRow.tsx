// A table's rows and cells (the table itself: display.tsx). A row that takes focus (`selectable`,
// or `focusable`: it is clicked, opens a menu or moves) holds the table's one Tab stop when it was
// focused last, else when it is selected; ↑ ↓ move among such rows, Enter and Space press it, the
// Menu key and Shift+F10 open its menu, Alt+↑/↓ move it, → ← open and close a tree row. A drag
// (the table's, rowDrag.ts) ends with a click the row does not take as a press.

import { For, Show, createContext, createEffect, onCleanup, splitProps, useContext, type Accessor, type JSX } from "solid-js";
import { TABLE_PLUS } from "./data/dataLook";
import { TABLE } from "./displayLook";
import { Icon } from "./Icon";
import { lib } from "./libStrings";
import { MIRROR_RTL } from "./look";
import { isMenuKey } from "./menuKey";
import { classes, cx, inControl, type Native } from "./native";
import { MOVE_KEYS, RowGrip } from "./RowGrip";

/**
 * What a table tells its rows: which row holds the tab stop (one for the whole table, the arrows
 * move along the rows), how many rows take focus and are selected, and whether the click a row
 * hears ends a drag.
 */
export interface RowStop {
  /** The row last focused, while it is drawn. */
  focused: Accessor<HTMLElement | undefined>;
  setFocused: (row: HTMLElement | undefined) => void;
  count: (what: "selectable" | "selected", by: 1 | -1) => void;
  /** True once for the click a row drag's release makes. */
  takeClick: () => boolean;
}

export const RowStopContext = createContext<RowStop>();

/** The class that hides a column below a size class of the table's own box. */
export function hideClass(below: "regular" | "wide" | undefined): string | undefined {
  if (below === "regular") return TABLE_PLUS.hideRegular;
  return below === "wide" ? TABLE_PLUS.hideWide : undefined;
}

/** Where a row's menu opens for a key: under the row's start. */
const menuPoint = (row: HTMLElement) => {
  const r = row.getBoundingClientRect();
  return { x: r.left, y: r.bottom };
};

export interface TableRowProps extends Native<HTMLTableRowElement> {
  kind?: "total" | "group";
  /** A row the pointer and keys select (`selected` says whether it is: `aria-selected`). */
  selectable?: boolean;
  selected?: boolean;
  /** Takes focus though not selectable: it is clicked (`onClickRow`), opens a menu or moves. */
  focusable?: boolean;
  /** A click or Space on a selectable row. */
  onPress?: () => void;
  /** A double-click or Enter on a row that takes focus. */
  onActivate?: () => void;
  /** A click on a row that takes focus (not on a control in it), or Enter or Space on it. */
  onClickRow?: (via: "mouse" | "key") => void;
  /** A right-click, the Menu key or Shift+F10; `at` in window pixels. */
  onMenu?: (at: { x: number; y: number }, via: "mouse" | "key") => void;
  /** Alt+↑ (`-1`) or Alt+↓ (`1`): the row moves. */
  onMove?: (step: -1 | 1) => void;
  /** → on a closed tree row (`true`) or ← on an open one (`false`). */
  onFold?: (open: boolean) => void;
  expanded?: boolean | null;
  children?: JSX.Element;
}

export function TableRow(props: TableRowProps) {
  const [own, rest] = splitProps(props, ["kind", "selectable", "selected", "focusable", "onPress", "onActivate", "onClickRow", "onMenu", "onMove", "onFold", "expanded", "children", "class"]);
  const stop = useContext(RowStopContext);
  let self: HTMLTableRowElement | undefined;
  /** It takes focus: selectable, or focusable. */
  const live = () => own.selectable === true || own.focusable === true;
  createEffect(() => {
    if (!stop || !live()) return;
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
    if (!live()) return undefined;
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
    if (!live() || inControl(e)) return;
    if (isMenuKey(e) && own.onMenu) {
      e.preventDefault();
      own.onMenu(menuPoint(e.currentTarget), "key");
      return;
    }
    if ((e.key === "ArrowDown" || e.key === "ArrowUp") && e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey && own.onMove) {
      e.preventDefault();
      own.onMove(e.key === "ArrowUp" ? -1 : 1);
      return;
    }
    pressKey(e);
  };
  /** A plain key: Space and Enter act, the arrows step, and the side arrows fold or unfold. */
  const pressKey = (e: KeyboardEvent & { currentTarget: HTMLTableRowElement }) => {
    if (e.altKey || e.ctrlKey || e.metaKey) return;
    const arrow = e.key === "ArrowDown" || e.key === "ArrowUp";
    const fold = own.expanded == null ? null : !own.expanded;
    const folds = (e.key === "ArrowRight" && fold === true) || (e.key === "ArrowLeft" && fold === false);
    if (e.key !== " " && e.key !== "Enter" && !arrow && !folds) return;
    e.preventDefault();
    if (e.key === " ") {
      if (own.selectable === true) own.onPress?.();
      own.onClickRow?.("key");
    } else if (e.key === "Enter") {
      own.onActivate?.();
      own.onClickRow?.("key");
    } else if (arrow) step(e.currentTarget, e.key === "ArrowDown");
    else if (fold !== null) own.onFold?.(fold);
  };
  const look = () => {
    if (own.selectable === true) return TABLE_PLUS.selectable;
    return own.focusable === true ? TABLE_PLUS.focusable : undefined;
  };
  return (
    <tr
      {...rest}
      class={classes(cx(TABLE_PLUS.row, own.kind && TABLE_PLUS[own.kind], look()), own.class)}
      role={live() ? "row" : undefined}
      ref={(el) => { self = el; }}
      tabindex={tabStop()}
      aria-selected={own.selectable ? own.selected === true : undefined}
      aria-keyshortcuts={live() && own.onMove ? MOVE_KEYS : undefined}
      onClick={(e) => {
        if (!live() || inControl(e) || stop?.takeClick() === true) return;
        if (own.selectable === true) own.onPress?.();
        own.onClickRow?.("mouse");
      }}
      onDblClick={(e) => { if (live() && !inControl(e)) own.onActivate?.(); }}
      onContextMenu={(e) => {
        if (!own.onMenu || inControl(e)) return;
        e.preventDefault();
        e.stopPropagation();
        own.onMenu({ x: e.clientX, y: e.clientY }, "mouse");
      }}
      onKeyDown={onKeyDown}
      onFocus={(e) => { if (live() && e.target === e.currentTarget) stop?.setFocused(e.currentTarget); }}
    >
      {own.children}
    </tr>
  );
}

export function TableCell(props: { align: "start" | "end"; hide?: "regular" | "wide"; children?: JSX.Element }) {
  return <td class={cx(TABLE.td, TABLE[props.align], hideClass(props.hide))}>{props.children}</td>;
}

/** A row's one cell across all `columns` (a detail under a row: a log, a form). */
export function TableSpanCell(props: { columns: number; children?: JSX.Element }) {
  return <td class={cx(TABLE.td, TABLE_PLUS.span)} colSpan={Math.max(1, props.columns)}>{props.children}</td>;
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
 * A first cell's `start` (TableGrip, TableLead) and its content on one line: the start never
 * wraps away from the content, which takes the room left (a block, a truncated link, wrapping text).
 */
export function TableLine(props: { start: JSX.Element; children?: JSX.Element }) {
  return (
    <div class={TABLE_PLUS.line}>
      {props.start}
      <div class={TABLE_PLUS.lineBody}>{props.children}</div>
    </div>
  );
}

/** A movable row's grip, at the start of its first cell. */
export function TableGrip() {
  return <RowGrip class={TABLE_PLUS.grip} />;
}
