// The bridge of `ui-table`: its columns and rows read into the library's table (ui/lib/display.tsx,
// ui/lib/tableRow.tsx). A row draws one cell per column from its children in order; a `span` row
// one cell across them all. It adds, each only when the view asks: sortable headings (`sort`
// sent), selectable rows (`select`, `activate`), tree rows (`toggle`), total and group rows,
// columns that hide when narrow, a virtual window of rows, row presses (`rowclick`), row menus (the
// table's `menu` place, else `rowcontextmenu`) and rows that move (`reorder`: drag, Alt+↑/↓). The
// view owns the order: a move is sent, not drawn; once the view's rows come back with the row at
// its new place, the move is said aloud and the row focused again (it is a new node by then).

import { For, Show, createEffect, createMemo, createSignal, createUniqueId, on } from "solid-js";
import { tableColumnsOf, textOf } from "../../plugins/components";
import type { ElementNode } from "../../plugins/tree";
import { tableSortOf } from "../lib/data/dataModel";
import { Table as LibTable, TableCell, TableGrip, TableLead, TableLine, TableRow, TableSpanCell } from "../lib/display";
import { dropTarget, stepTarget, type ReorderTarget } from "../lib/listOrder";
import { lt } from "../lib/listStrings";
import { rowMoveOf, rowMoveSettled, type PendingRowMove } from "../lib/rowMove";
import { MoveAnnouncer } from "../lib/SelectListBar";
import { smallContext } from "./RemoteList";
import { flag, keepOf, openNodeMenu, viewPoint, type Ctx, type Part } from "./remoteCtx";
import { RemoteChildren } from "./RemoteNodes";

const MAX_DEPTH = 64;

/** Whether a row moves: it has a key, and is neither a span row nor a total or group row. */
const movable = (n: ElementNode): boolean => textOf(n.props.key) !== "" && !flag(n.props.span) && n.props.kind !== "total" && n.props.kind !== "group";

export const Table: Part = (props) => {
  const id = () => props.node.id;
  const rt = () => props.ctx.rt;
  const columns = createMemo(() => tableColumnsOf(props.node.props.columns));
  const rowOf = (rowId: string): ElementNode | null => {
    const n = props.ctx.rt.tree.nodes[rowId];
    return n?.kind === "element" && n.tag === "ui-table-row" ? n : null;
  };
  const rowIds = createMemo(() => props.node.children.filter((c) => rowOf(c) !== null));
  const domIdOf = (rowId: string) => `${props.ctx.domId}-${rowId}`;
  /** The keys of the rows that move, in the view's order: what `reorder` counts. */
  const order = createMemo(() => rowIds().flatMap((r) => { const n = rowOf(r); return n && movable(n) ? [textOf(n.props.key)] : []; }));
  /** The span rows that detail a row: that row's key, to the span row's DOM id. */
  const details = createMemo(() => {
    const out = new Map<string, string>();
    for (const r of rowIds()) {
      const n = rowOf(r);
      const of = n && flag(n.props.span) ? textOf(n.props.detailOf) : "";
      if (of !== "") out.set(of, domIdOf(r));
    }
    return out;
  });
  const reorderable = () => flag(props.node.props.reorderable);
  const hasMenu = () => textOf(props.node.props.menu) !== "";
  /** Rows with a key take focus for more than selection: a press, a menu or a move. */
  const focusable = () => reorderable() || hasMenu() || rt().tree.listens(id(), "rowclick") || rt().tree.listens(id(), "rowcontextmenu");
  const uid = createUniqueId();
  const hintId = () => `${props.ctx.domId}-${props.node.id}-move-${uid}`;

  const [said, setSaid] = createSignal("");
  let pending: PendingRowMove | null = null;
  const send = (key: string, to: ReorderTarget | null) => {
    const move = to ? rowMoveOf(order(), key, to) : null;
    if (!move) return;
    pending = { key, to: move.to };
    rt().event(id(), "reorder", move);
  };
  createEffect(on(order, (keys) => {
    const p = pending;
    if (!p || !rowMoveSettled(p, (k) => { const i = keys.indexOf(k); return i < 0 ? undefined : i; })) return;
    pending = null;
    setSaid(lt("row.moved", { position: p.to + 1, total: keys.length }));
    const rowId = rowIds().find((r) => textOf(rowOf(r)?.props.key) === p.key);
    const el = rowId === undefined ? null : document.getElementById(domIdOf(rowId));
    const active = document.activeElement;
    // The row came back as a new node: the focus that fell from it goes to it again.
    if (el && (active === null || active === document.body || el.closest("table")?.contains(active) === true)) el.focus();
  }, { defer: true }));

  const menuOn = (row: ElementNode, at: { x: number; y: number }, via: "mouse" | "key") => {
    const key = textOf(row.props.key);
    const from = document.getElementById(domIdOf(row.id));
    if (openNodeMenu(props.ctx, { menu: props.node.props.menu, menuContext: smallContext(row.props.menuContext) }, at, from)) return;
    rt().event(id(), "rowcontextmenu", { key, ...viewPoint(props.ctx, at.x, at.y), via });
  };

  // Accessors rather than conditions in the props below: a condition there is a memo, and the
  // rows' handlers read these outside any tracking scope.
  const rowMoves = (r: ElementNode) => reorderable() && movable(r);
  const menus = () => hasMenu() || rt().tree.listens(id(), "rowcontextmenu");

  const row = (rowId: string) => (
    <Show when={rowOf(rowId)} keyed>
      {(r) => (
        <Show when={!flag(r.props.span)} fallback={<SpanRow row={r} columns={columns().length} domId={domIdOf(r.id)} ctx={props.ctx} />}>
          <Row
            row={r}
            columns={columns()}
            table={props.node}
            domId={domIdOf(r.id)}
            selected={textOf(props.node.props.selected)}
            selectable={flag(props.node.props.selectable)}
            focusable={focusable()}
            moves={rowMoves(r)}
            hintId={hintId()}
            controls={details().get(textOf(r.props.key))}
            onMove={(key, step) => { send(key, stepTarget([order()], [key], step, false)); }}
            menus={menus()}
            onMenu={(at, via) => { menuOn(r, at, via); }}
            ctx={props.ctx}
          />
        </Show>
      )}
    </Show>
  );

  return (
    <>
      <LibTable
        label={textOf(props.node.props.label)}
        columns={columns()}
        sort={tableSortOf(props.node.props.sort)}
        onSort={(sort) => { rt().event(id(), "sort", sort); }}
        virtual={flag(props.node.props.virtual) ? { count: rowIds().length, rows: (from, to) => <For each={rowIds().slice(from, to)}>{row}</For> } : undefined}
        reorder={reorderable() ? { target: (key, over, side) => dropTarget([order()], [key], over, side, false), drop: (key, to) => { send(key, to); } } : undefined}
        data-node={id()}
        keep={keepOf(props.node)}
      >
        <For each={rowIds()}>{row}</For>
      </LibTable>
      <Show when={reorderable()}>
        <MoveAnnouncer id={hintId()} said={said()} hint={lt("row.moveHint")} />
      </Show>
    </>
  );
};

function SpanRow(props: { row: ElementNode; columns: number; domId: string; ctx: Ctx }) {
  return (
    <TableRow id={props.domId} data-node={props.row.id} data-span="">
      <TableSpanCell columns={props.columns}>
        <RemoteChildren ids={props.row.children} ctx={props.ctx} />
      </TableSpanCell>
    </TableRow>
  );
}

function Row(props: {
  row: ElementNode;
  columns: ReturnType<typeof tableColumnsOf>;
  table: ElementNode;
  domId: string;
  selectable: boolean;
  selected: string;
  focusable: boolean;
  moves: boolean;
  hintId: string;
  controls: string | undefined;
  onMove: (key: string, step: -1 | 1) => void;
  /** Whether a right-click, the Menu key or Shift+F10 opens a menu (`onMenu`). */
  menus: boolean;
  onMenu: (at: { x: number; y: number }, via: "mouse" | "key") => void;
  ctx: Ctx;
}) {
  const key = () => textOf(props.row.props.key);
  /** Selection and events need a key to name the row by. */
  const keyed = () => props.selectable && key() !== "";
  const live = () => key() !== "" && (props.selectable || props.focusable);
  // Read by the row's handlers: accessors, not conditions in the props (those are memos).
  const focusOnly = () => !keyed() && live();
  const menu = () => (live() && props.menus ? props.onMenu : undefined);
  const moveBy = (step: -1 | 1) => { props.onMove(key(), step); };
  const move = () => (props.moves ? moveBy : undefined);
  const depth = () => {
    const d = props.row.props.depth;
    return typeof d === "number" && Number.isInteger(d) ? Math.min(MAX_DEPTH, Math.max(0, d)) : 0;
  };
  const expanded = (): boolean | null => (flag(props.row.props.expandable) ? flag(props.row.props.expanded) : null);
  const kind = () => (props.row.props.kind === "total" || props.row.props.kind === "group" ? props.row.props.kind : undefined);
  const event = (name: string, payload: unknown) => { props.ctx.rt.event(props.table.id, name, payload); };
  const toggle = (open: boolean) => { if (key() !== "") event("toggle", { key: key(), expanded: open }); };
  const tree = () => depth() > 0 || expanded() !== null;
  return (
    <TableRow
      id={props.domId}
      data-node={props.row.id}
      data-key={key() || undefined}
      data-reorder={props.moves ? "" : undefined}
      aria-controls={props.controls}
      aria-describedby={props.moves ? props.hintId : undefined}
      kind={kind()}
      selectable={keyed()}
      focusable={focusOnly()}
      selected={key() !== "" && key() === props.selected}
      expanded={expanded()}
      onPress={() => {
        props.ctx.rt.tree.local(props.table.id, "selected", key());
        event("select", { key: key() });
      }}
      onActivate={() => { if (key() !== "") event("activate", { key: key() }); }}
      onClickRow={(via) => { if (key() !== "") event("rowclick", { key: key(), via }); }}
      onMenu={menu()}
      onMove={move()}
      onFold={toggle}
    >
      <For each={props.columns}>
        {(column, i) => {
          const content = () => <Show when={props.row.children[i()]}>{(cell) => <RemoteChildren ids={[cell()]} ctx={props.ctx} />}</Show>;
          // The first cell's grip and tree lead share one line with its content, whatever it is.
          const start = () => (
            <>
              <Show when={props.moves}><TableGrip /></Show>
              <Show when={tree()}>
                <TableLead depth={depth()} expanded={expanded()} onToggle={() => { toggle(expanded() !== true); }} />
              </Show>
            </>
          );
          return (
            <TableCell align={column.align} hide={column.hideBelow}>
              <Show when={i() === 0 && (props.moves || tree())} fallback={content()}>
                <TableLine start={start()}>{content()}</TableLine>
              </Show>
            </TableCell>
          );
        }}
      </For>
    </TableRow>
  );
}
