// The bridge for the components that draw a set of choices or panes: `ui-radio-group` and
// `ui-listbox` (a choice is shown at once, then sent as `change`; an option's toggle sends
// `toggle`, the view sets `pressed` back), `ui-rail` with its
// `ui-rail-item`s (a press is sent as `select`; the view sets `pressed`), and `ui-splitter` (its
// first two children are the regions; the share is shown at once and sent as `change` when a drag
// ends or a key moves it; with `narrow`, the regions take turns under 40rem, `narrow` sent at
// each crossing).

import { choiceOptionsOf, listboxGroupsOf, splitShareOf, textOf, toneOf } from "../../plugins/components";
import type { ElementNode } from "../../plugins/tree";
import { Listbox as LibListbox } from "../lib/Listbox";
import { RadioGroup as LibRadioGroup } from "../lib/RadioGroup";
import { Rail as LibRail, type RailEntry } from "../lib/Rail";
import { SplitView } from "../lib/Splitter";
import { bind, flag, keepOf, type Ctx, type Part } from "./remoteCtx";
import { RemoteChildren } from "./RemoteNodes";

/** Shows the choice at once in the tree, then tells the view. */
function choose(props: Parameters<Part>[0], value: string): void {
  props.ctx.rt.tree.local(props.node.id, "value", value);
  props.ctx.rt.event(props.node.id, "change", { value });
}

export const RadioGroup: Part = (props) => (
  <LibRadioGroup
    label={textOf(props.node.props.label) || "Choice"}
    value={textOf(props.node.props.value)}
    options={choiceOptionsOf(props.node.props.options)}
    disabled={flag(props.node.props.disabled)}
    data-node={props.node.id}
    onChange={(value) => { choose(props, value); }}
  />
);

/**
 * A view's list inside its `ui-dialog` (Files' Go to file: a field, then 50 results) scrolls
 * itself, at most as tall as the window leaves under the dialog's title and a field, so those stay
 * in sight instead of the whole dialog scrolling. Anywhere else a list is as tall as its options.
 */
export const LIST_IN_DIALOG = "[.ui-dialog-body_&]:max-block-[max(9rem,100dvh_-_17rem)] [.ui-dialog-body_&]:overflow-y-auto [.ui-dialog-body_&]:overscroll-contain";

export const Listbox: Part = (props) => (
  <LibListbox
    ref={(el) => { bind(el, props.node.id, props.ctx); }}
    class={LIST_IN_DIALOG}
    label={textOf(props.node.props.label) || "Choice"}
    value={textOf(props.node.props.value)}
    options={choiceOptionsOf(props.node.props.options)}
    disabled={flag(props.node.props.disabled)}
    detailBelow
    mono={flag(props.node.props.mono)}
    check={props.node.props.check === "start" ? "start" : "end"}
    groups={listboxGroupsOf(props.node.props.groups)}
    data-node={props.node.id}
    onChange={(value) => { choose(props, value); }}
    onOptionToggle={(value, pressed) => { props.ctx.rt.event(props.node.id, "toggle", { value, pressed }); }}
  />
);

/** The rail's items in order, each marked when a `ui-divider` stands before it. */
function railItemsOf(ctx: Ctx, rail: ElementNode): RailEntry[] {
  const out: RailEntry[] = [];
  let separated = false;
  for (const id of rail.children) {
    const n = ctx.rt.tree.nodes[id];
    if (n?.kind !== "element") continue;
    if (n.tag === "ui-divider") {
      separated = out.length > 0;
      continue;
    }
    if (n.tag !== "ui-rail-item") continue;
    out.push(entryOf(n, separated));
    separated = false;
  }
  return out;
}

/** An item as the library reads it: getters over the node, so a prop change redraws in place. */
function entryOf(item: ElementNode, separated: boolean): RailEntry {
  return {
    separated,
    get key() { return textOf(item.props.key); },
    get label() { return textOf(item.props.label); },
    get icon() { return textOf(item.props.icon) || undefined; },
    get detail() { return textOf(item.props.detail) || undefined; },
    get badge() { return textOf(item.props.badge) || undefined; },
    get badgeTone() { return item.props.badgeTone === undefined ? undefined : toneOf(item.props.badgeTone); },
    get pressed() { return flag(item.props.pressed); },
    get lent() { return flag(item.props.lent); },
  };
}

export const Rail: Part = (props) => (
  <LibRail
    ref={(el) => { bind(el, props.node.id, props.ctx); }}
    label={textOf(props.node.props.label) || "Panes"}
    side={props.node.props.side === "end" ? "end" : "start"}
    orientation={props.node.props.orientation === "horizontal" ? "horizontal" : "vertical"}
    items={railItemsOf(props.ctx, props.node)}
    data-node={props.node.id}
    onSelect={(key) => { props.ctx.rt.event(props.node.id, "select", { key }); }}
  />
);

/** A `ui-splitter`'s `narrow`: the region shown alone under 40rem, or none (both always). */
function narrowOf(value: unknown): "first" | "second" | undefined {
  return value === "first" || value === "second" ? value : undefined;
}

export const Splitter: Part = (props) => {
  const region = (i: number) => {
    const id = props.node.children[i];
    return id === undefined ? undefined : <RemoteChildren ids={[id]} ctx={props.ctx} />;
  };
  return (
    <SplitView
      label={textOf(props.node.props.label) || "Resize"}
      direction={props.node.props.direction === "column" ? "column" : "row"}
      share={splitShareOf(props.node.props)}
      data-node={props.node.id}
      keep={keepOf(props.node)}
      first={region(0)}
      second={region(1)}
      narrow={narrowOf(props.node.props.narrow)}
      onNarrow={(narrow) => { props.ctx.rt.event(props.node.id, "narrow", { narrow }); }}
      onChange={(value) => {
        props.ctx.rt.tree.local(props.node.id, "value", value);
        props.ctx.rt.event(props.node.id, "change", { value });
      }}
    />
  );
};
