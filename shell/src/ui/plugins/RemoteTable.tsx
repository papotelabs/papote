// The bridge of `ui-table`: its columns and rows read into the library's table (ui/lib/display.tsx).
// A row draws one cell per column from its children in order. It adds, each only when the view asks:
// sortable headings (`sort` sent), selectable rows (`select`, `activate`), tree rows (`toggle`), total
// and group rows, columns that hide when narrow, and a virtual window of rows.

import { For, Show, createMemo } from "solid-js";
import { tableColumnsOf, textOf } from "../../plugins/components";
import type { ElementNode } from "../../plugins/tree";
import { tableSortOf } from "../lib/data/dataModel";
import { Table as LibTable, TableCell, TableLead, TableRow } from "../lib/display";
import { flag, type Ctx, type Part } from "./remoteCtx";
import { RemoteChildren } from "./RemoteNodes";

const MAX_DEPTH = 64;

export const Table: Part = (props) => {
  const id = () => props.node.id;
  const columns = createMemo(() => tableColumnsOf(props.node.props.columns));
  const selectable = () => flag(props.node.props.selectable);
  const selected = () => textOf(props.node.props.selected);
  const rowOf = (rowId: string): ElementNode | null => {
    const n = props.ctx.rt.tree.nodes[rowId];
    return n?.kind === "element" && n.tag === "ui-table-row" ? n : null;
  };
  const rowIds = createMemo(() => props.node.children.filter((c) => rowOf(c) !== null));
  const rt = () => props.ctx.rt;

  const row = (rowId: string) => (
    <Show when={rowOf(rowId)} keyed>
      {(r) => <Row row={r} columns={columns()} table={props.node} selectable={selectable()} selected={selected()} ctx={props.ctx} />}
    </Show>
  );

  return (
    <LibTable
      label={textOf(props.node.props.label)}
      columns={columns()}
      sort={tableSortOf(props.node.props.sort)}
      onSort={(sort) => { rt().event(id(), "sort", sort); }}
      virtual={flag(props.node.props.virtual) ? { count: rowIds().length, rows: (from, to) => <For each={rowIds().slice(from, to)}>{row}</For> } : undefined}
      data-node={id()}
    >
      <For each={rowIds()}>{row}</For>
    </LibTable>
  );
};

function Row(props: { row: ElementNode; columns: ReturnType<typeof tableColumnsOf>; table: ElementNode; selectable: boolean; selected: string; ctx: Ctx }) {
  const key = () => textOf(props.row.props.key);
  /** Selection and events need a key to name the row by. */
  const keyed = () => props.selectable && key() !== "";
  const depth = () => {
    const d = props.row.props.depth;
    return typeof d === "number" && Number.isInteger(d) ? Math.min(MAX_DEPTH, Math.max(0, d)) : 0;
  };
  const expanded = (): boolean | null => (flag(props.row.props.expandable) ? flag(props.row.props.expanded) : null);
  const kind = () => (props.row.props.kind === "total" || props.row.props.kind === "group" ? props.row.props.kind : undefined);
  const toggle = (open: boolean) => {
    if (key() !== "") props.ctx.rt.event(props.table.id, "toggle", { key: key(), expanded: open });
  };
  const tree = () => depth() > 0 || expanded() !== null;
  return (
    <TableRow
      data-node={props.row.id}
      kind={kind()}
      selectable={keyed()}
      selected={key() !== "" && key() === props.selected}
      expanded={expanded()}
      onPress={() => {
        props.ctx.rt.tree.local(props.table.id, "selected", key());
        props.ctx.rt.event(props.table.id, "select", { key: key() });
      }}
      onActivate={() => { props.ctx.rt.event(props.table.id, "activate", { key: key() }); }}
      onFold={toggle}
    >
      <For each={props.columns}>
        {(column, i) => (
          <TableCell align={column.align} hide={column.hideBelow}>
            <Show when={i() === 0 && tree()}>
              <TableLead depth={depth()} expanded={expanded()} onToggle={() => { toggle(expanded() !== true); }} />
            </Show>
            <Show when={props.row.children[i()]}>{(cell) => <RemoteChildren ids={[cell()]} ctx={props.ctx} />}</Show>
          </TableCell>
        )}
      </For>
    </TableRow>
  );
}
