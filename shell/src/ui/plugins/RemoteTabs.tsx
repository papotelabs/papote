// The bridge for `ui-tabs` (drawn by ui/lib/Tabs.tsx): the strip sends the events, each with the
// tab's `key`: `select` (shown at once: the shell moves `current`), `close`, `reorder { key, to }`,
// `activate` (a double-click) and `contextmenu`, unless the tab names a `shell.menu` place, which
// the shell opens itself (right-click, the Menu key, its ⋯). A tab with `editing` draws its label
// in a field: `rename { key, value }` or `renamecancel { key }` when it ends, `editing` turned off
// at once (the view sets it back, and sets the new `label`). A tab's `mark` is drawn after its label.
// A view that listens to `add` gets a "+" (named by `addLabel`) on any look, after the strip, or
// beside the picker when `collapse` has folded it.

import { maxLengthOf, tabMarkOf, textOf } from "../../plugins/components";
import type { ElementNode } from "../../plugins/tree";
import { Tabs as LibTabs, type TabItem, type TabMenuRequest } from "../lib/Tabs";
import { Show } from "solid-js";
import { Picker as LibPicker } from "../lib/nav/Picker";
import { IconButton as LibIconButton } from "../lib/Button";
import { tabText } from "../lib/tabStrings";
import { createCompact } from "./compactOf";
import { focusedTabOf } from "./focusedTab";
import { bind, flag, openNodeMenu, scopeOf, viewPoint, type Ctx, type Part } from "./remoteCtx";

/** The strip's tabs as drawn, in order. */
function tabsOf(ctx: Ctx, strip: ElementNode): ElementNode[] {
  const out: ElementNode[] = [];
  for (const id of strip.children) {
    const n = ctx.rt.tree.nodes[id];
    if (n?.kind === "element" && n.tag === "ui-tab") out.push(n);
  }
  return out;
}

/** A tab as the library reads it: getters over the node, so a prop change redraws in place. */
function itemOf(tab: ElementNode): TabItem {
  return {
    get key() { return textOf(tab.props.key); },
    get label() { return textOf(tab.props.label); },
    get icon() { return textOf(tab.props.icon) || undefined; },
    get dot() { return flag(tab.props.dot); },
    get lock() { return flag(tab.props.lock); },
    get preview() { return flag(tab.props.preview); },
    get closable() { return flag(tab.props.closable); },
    get current() { return flag(tab.props.current); },
    get menu() { return textOf(tab.props.menu) !== ""; },
    get editing() { return flag(tab.props.editing); },
    get maxLength() { return maxLengthOf(tab.props.maxLength); },
    get mark() { return tabMarkOf(tab.props.mark); },
  };
}

export const Tabs: Part = (props) => {
  const items = new WeakMap<ElementNode, TabItem>();
  const nodes = () => tabsOf(props.ctx, props.node);
  const tabs = () => nodes().map((n) => {
    let item = items.get(n);
    if (!item) {
      item = itemOf(n);
      items.set(n, item);
    }
    return item;
  });
  const nodeOf = (key: string) => nodes().find((n) => textOf(n.props.key) === key);
  const send = (name: string, payload: unknown) => { props.ctx.rt.event(props.node.id, name, payload); };
  const menu = (r: TabMenuRequest) => {
    const tab = nodeOf(r.key);
    if (tab && openNodeMenu(props.ctx, tab.props, { x: r.x, y: r.y }, r.from)) return;
    send("contextmenu", { key: r.key, ...viewPoint(props.ctx, r.x, r.y), via: r.via });
  };
  const compact = createCompact(() => props.ctx.root());
  const select = (key: string) => {
    for (const t of nodes()) props.ctx.rt.tree.local(t.id, "current", textOf(t.props.key) === key);
    send("select", { key });
  };
  const label = () => textOf(props.node.props.label) || "Tabs";
  const current = () => tabs().find((t) => t.current)?.key;
  const addLabel = () => textOf(props.node.props.addLabel) || undefined;
  const sendAdd = () => { send("add", null); };
  /** The "+" is drawn only while the view listens to `add`. */
  const add = () => (props.ctx.rt.tree.listens(props.node.id, "add") ? sendAdd : undefined);
  return (
    <Show
      when={flag(props.node.props.collapse) && compact()}
      fallback={
        <LibTabs
          ref={(el) => { bind(el, props.node.id, props.ctx, (target) => focusedTabOf(el, target)); }}
          label={label()}
          tabs={tabs()}
          reorderable={flag(props.node.props.reorderable)}
          look={props.node.props.look === "browser" ? "browser" : undefined}
          addLabel={addLabel()}
          onAdd={add()}
          focusRoot={() => props.ctx.root()}
          data-node={props.node.id}
          data-key-scope={scopeOf(props.ctx, props.node.props.scope)}
          onSelect={select}
          onClose={(key) => { send("close", { key }); }}
          onReorder={(key, to) => { send("reorder", { key, to }); }}
          onContextMenu={menu}
          onActivate={(key) => { send("activate", { key }); }}
          onRename={(key, end) => {
            const tab = nodeOf(key);
            if (tab) props.ctx.rt.tree.local(tab.id, "editing", false);
            if (end.kind === "commit") send("rename", { key, value: end.value });
            else send("renamecancel", { key });
          }}
        />
      }
    >
      {/* Folded, the "+" stands beside the picker: one box, so a toolbar measures them as one entry. */}
      <span class="ui-tabs-picker inline-flex min-inline-0 max-inline-full items-center gap-1">
        <LibPicker
          label={label()}
          value={current()}
          options={tabs().map((t) => ({ value: t.key, label: t.label, icon: t.icon }))}
          data-node={props.node.id}
          onChange={select}
        />
        <Show when={add()}>
          {(onAdd) => <LibIconButton icon="plus" size="small" label={addLabel() ?? tabText("add")} data-action="add-tab" onPress={() => { onAdd()(); }} />}
        </Show>
      </span>
    </Show>
  );
};
