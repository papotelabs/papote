// `ui-list` and `ui-tree`: a view's virtual list, drawn by the library's VirtualList (wiki: Remote
// rendering, "Virtual lists"). The view inserts `ui-list-item` children for the ranges the shell
// asks for; this bridge finds each by its `index`, sends `range`, `select` (with a seq: the shell
// shows the selection at once; `via` says whether a click, a key or a right-click made it), `activate`, `toggle`, `typeahead`, `key`, `focus`, `blur` and
// `contextmenu`, and opens the list's `menu` place with the row's `menuContext`. Focus and the
// selection are written in the tree as the person moves them, so the view's props stay true.

import { createMemo } from "solid-js";
import type { Density, RowRef, ScrollTo } from "@papote/plugin";
import { textOf } from "../../plugins/components";
import { matchKeys, modsOf, onMac } from "../../plugins/keys";
import type { ElementNode } from "../../plugins/tree";
import { VirtualList, type RowInfo } from "../lib/VirtualList";
import { countOf } from "../lib/virtual";
import { RemoteChildren } from "./RemoteNodes";
import { flag, openNodeMenu, scopeOf, viewPoint, type Part } from "./remoteCtx";
import { WandHosted } from "./NodeWand";

/** A `menuContext` over this many bytes of JSON is not passed on (the spec's 1 KB). */
const MAX_MENU_CONTEXT = 1024;

const densityOf = (value: unknown): Density => (value === "regular" ? "regular" : "compact");

function scrollToOf(value: unknown): ScrollTo | undefined {
  if (typeof value !== "object" || value === null) return undefined;
  const v = value as Record<string, unknown>;
  return typeof v.index === "number" && typeof v.seq === "number" ? { index: v.index, seq: v.seq, align: textOf(v.align) as ScrollTo["align"] } : undefined;
}

const keysOf = (value: unknown): string[] => (Array.isArray(value) ? value.filter((k): k is string => typeof k === "string") : []);

function smallContext(value: unknown): Record<string, unknown> | undefined {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return undefined;
  try {
    return JSON.stringify(value).length <= MAX_MENU_CONTEXT ? (value as Record<string, unknown>) : undefined;
  } catch {
    return undefined;
  }
}

export const List: Part = (props) => {
  const id = () => props.node.id;
  const nodes = () => props.ctx.rt.tree.nodes;
  const rt = () => props.ctx.rt;

  /** The held rows by index, and indexes by key: read again when the children change. */
  const held = createMemo(() => {
    const byIndex = new Map<number, string>();
    const byKey = new Map<string, number>();
    for (const child of props.node.children) {
      const n = nodes()[child];
      if (n?.kind !== "element" || n.tag !== "ui-list-item") continue;
      const index = n.props.index;
      const key = textOf(n.props.key);
      if (typeof index !== "number" || !Number.isInteger(index) || index < 0 || key === "") continue;
      byIndex.set(index, child);
      byKey.set(key, index);
    }
    return { byIndex, byKey, indexes: [...byIndex.keys()] };
  });

  const item = (index: number): ElementNode | undefined => {
    const child = held().byIndex.get(index);
    const n = child === undefined ? undefined : nodes()[child];
    return n?.kind === "element" ? n : undefined;
  };

  const row = (index: number): RowInfo | undefined => {
    const n = item(index);
    if (!n) return undefined;
    const depth = n.props.depth;
    return {
      key: textOf(n.props.key),
      label: textOf(n.props.label),
      depth: typeof depth === "number" && Number.isInteger(depth) ? Math.min(64, Math.max(0, depth)) : 0,
      expanded: flag(n.props.expandable) ? flag(n.props.expanded) : null,
      dim: flag(n.props.dim),
      icon: textOf(n.props.icon) || undefined,
    };
  };

  let rangeSeq = 0;

  const onMenu = (r: RowRef | null, at: { x: number; y: number }, via: "mouse" | "key", from: HTMLElement | null) => {
    const menuProps = { menu: props.node.props.menu, menuContext: r ? smallContext(item(r.index)?.props.menuContext) : undefined };
    if (r && openNodeMenu(props.ctx, menuProps, at, from)) return;
    const point = viewPoint(props.ctx, at.x, at.y);
    rt().event(id(), "contextmenu", { ...r, ...point, via });
  };

  const onKey = (e: KeyboardEvent, r: RowRef | null): boolean => {
    if (!rt().tree.listens(id(), "key")) return false;
    const name = matchKeys(props.node.props.keys, e, onMac());
    if (name === null) return false;
    rt().event(id(), "key", { name, mods: modsOf(e), ...r });
    return true;
  };

  return (
    <div
      class="ui-list flex min-block-0 flex-1 flex-col"
      data-node={props.node.id}
      data-key-scope={scopeOf(props.ctx, props.node.props.scope)}
      ref={(el) => { props.ctx.setEl(props.node.id, el); }}
      onFocusIn={(e) => { if (!(e.relatedTarget instanceof Node && e.currentTarget.contains(e.relatedTarget))) rt().event(id(), "focus", {}); }}
      onFocusOut={(e) => { if (!(e.relatedTarget instanceof Node && e.currentTarget.contains(e.relatedTarget))) rt().event(id(), "blur", {}); }}
    >
      <VirtualList
        label={textOf(props.node.props.label)}
        tree={props.node.tag === "ui-tree"}
        count={countOf(props.node.props.count)}
        density={densityOf(props.node.props.density)}
        multiselect={flag(props.node.props.multiselect)}
        typeahead={flag(props.node.props.typeahead)}
        selected={keysOf(props.node.props.selected)}
        focusKey={textOf(props.node.props.focusKey) || undefined}
        scrollTo={scrollToOf(props.node.props.scrollTo)}
        domId={`${props.ctx.domId}-${props.node.id}`}
        row={row}
        indexOfKey={(key) => held().byKey.get(key)}
        held={() => held().indexes}
        content={(index) => {
          const n = item(index);
          return n ? (
            <WandHosted ctx={props.ctx} menu={props.node.props.menu} menuContext={smallContext(n.props.menuContext)} inRow>
              <RemoteChildren ids={n.children} ctx={props.ctx} />
            </WandHosted>
          ) : null;
        }}
        onRange={(from, to) => { rangeSeq += 1; rt().event(id(), "range", { from, to, seq: rangeSeq }); }}
        onSelect={(selected, r, mods, anchor, via) => { rt().select(id(), selected, { ...r, via, mods, ...(anchor === undefined ? {} : { anchor }) }); }}
        onFocusKey={(key) => { if (key !== "") rt().tree.local(id(), "focusKey", key); }}
        onActivate={(r) => { rt().event(id(), "activate", r); }}
        onToggle={(r, expanded) => { rt().event(id(), "toggle", { ...r, expanded }); }}
        onMenu={onMenu}
        onKey={onKey}
        onTypeaheadMiss={(text, from) => { rt().event(id(), "typeahead", { text, from }); }}
      />
    </div>
  );
};
