// The bridge of the scroll box, the table, the progress bar, the empty state and the avatar: each
// reads its node's props into the library's part (ui/lib/display.tsx). A table row draws one cell
// per column, from its children in order. The grid's bridge is RemoteGrid.tsx.

import { For, Show, createMemo } from "solid-js";
import { progressOf, tableColumnsOf, textOf, toneOf } from "../../plugins/components";
import type { ElementNode } from "../../plugins/tree";
import { Avatar as LibAvatar, Empty as LibEmpty, Panel as LibPanel, Progress as LibProgress, Scroll as LibScroll, Table as LibTable, TableCell, TableRow } from "../lib/display";
import { sizeOf } from "./RemoteControls";
import { FramedContext, flag, type Part } from "./remoteCtx";
import { RemoteChildren } from "./RemoteNodes";

/** A labelled panel is the region of what it frames: a lent view in a `ui-slot` inside it adds no second one. */
export const Panel: Part = (props) => {
  const label = () => textOf(props.node.props.label) || undefined;
  const framed = () => label() !== undefined;
  return (
    <LibPanel label={label()} lent={flag(props.node.props.lent)} missing={flag(props.node.props.missing)} tone={toneOf(props.node.props.tone)} data-node={props.node.id}>
      <FramedContext.Provider value={framed}>
        <RemoteChildren ids={props.node.children} ctx={props.ctx} />
      </FramedContext.Provider>
    </LibPanel>
  );
};

export const Scroll: Part = (props) => (
  <LibScroll label={textOf(props.node.props.label)} data-node={props.node.id}>
    <RemoteChildren ids={props.node.children} ctx={props.ctx} />
  </LibScroll>
);

export const Table: Part = (props) => {
  const columns = createMemo(() => tableColumnsOf(props.node.props.columns));
  const rowOf = (id: string): ElementNode | null => {
    const n = props.ctx.rt.tree.nodes[id];
    return n?.kind === "element" ? n : null;
  };
  return (
    <LibTable label={textOf(props.node.props.label)} columns={columns()} data-node={props.node.id}>
      <For each={props.node.children}>
        {(id) => (
          <Show when={rowOf(id)} keyed>
            {(row) => (
              <TableRow data-node={row.id}>
                <For each={columns()}>
                  {(column, i) => (
                    <TableCell align={column.align}>
                      <Show when={row.children[i()]}>{(cell) => <RemoteChildren ids={[cell()]} ctx={props.ctx} />}</Show>
                    </TableCell>
                  )}
                </For>
              </TableRow>
            )}
          </Show>
        )}
      </For>
    </LibTable>
  );
};

export const Progress: Part = (props) => (
  <LibProgress
    label={textOf(props.node.props.label)}
    progress={progressOf(props.node.props.value, props.node.props.max)}
    tone={toneOf(props.node.props.tone)}
    data-node={props.node.id}
  />
);

export const Empty: Part = (props) => (
  <LibEmpty
    title={textOf(props.node.props.title)}
    text={textOf(props.node.props.text) || undefined}
    icon={textOf(props.node.props.icon) || undefined}
    level={Math.min(6, 2 + props.ctx.headingOffset) as 2 | 3 | 4 | 5 | 6}
    actions={props.node.children.length > 0 ? <RemoteChildren ids={props.node.children} ctx={props.ctx} /> : undefined}
  />
);

export const Avatar: Part = (props) => (
  <LibAvatar
    name={textOf(props.node.props.name)}
    label={textOf(props.node.props.label) || undefined}
    shape={props.node.props.shape === "square" ? "square" : "circle"}
    size={sizeOf(props.node.props.size)}
  />
);
