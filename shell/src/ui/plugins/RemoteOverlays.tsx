// The bridge for `ui-menu` (of `ui-menu-item`s and `ui-divider`s) and `ui-popover`, drawn by
// ui/lib/Menu.tsx above the view, placed by their anchor node (or a menu's `at`, which counts
// from the view's top-left corner). Closing is shown at once and told to the view.

import { For, Match, Switch } from "solid-js";
import { isRecord } from "../../api/patch";
import { compactWidthOf, popoverWidthOf, textOf } from "../../plugins/components";
import { placementOf } from "../../plugins/placement";
import { Menu as LibMenu, MenuDivider, MenuItem, Popover as LibPopover } from "../lib/Menu";
import { closeOverlay, flag, type Ctx, type Part } from "./remoteCtx";
import { RemoteChildren } from "./RemoteNodes";

function MenuEntry(props: { id: string; ctx: Ctx }) {
  const node = () => {
    const n = props.ctx.rt.tree.nodes[props.id];
    return n?.kind === "element" ? n : null;
  };
  return (
    <Switch>
      <Match when={node()?.tag === "ui-divider"}>
        <MenuDivider />
      </Match>
      <Match when={node()?.tag === "ui-menu-item" ? node() : null}>
        {(item) => {
          const p = () => item().props;
          const checked = () => p().checked;
          return (
            <MenuItem
              label={textOf(p().label)}
              icon={textOf(p().icon) || undefined}
              keys={textOf(p().keys) || undefined}
              danger={flag(p().danger)}
              disabled={flag(p().disabled)}
              checked={typeof checked() === "boolean" ? checked() === true : undefined}
              data-node={item().id}
              onSelect={() => { props.ctx.rt.event(item().id, "select"); }}
            />
          );
        }}
      </Match>
    </Switch>
  );
}

/** The anchor node's element, or none. */
function anchorOf(ctx: Ctx, id: unknown): HTMLElement | undefined {
  const name = textOf(id);
  return name === "" ? undefined : ctx.el(name);
}

export const Menu: Part = (props) => {
  /** `at` counts from the view's top-left corner; the library takes window pixels. */
  const at = () => {
    const a = props.node.props.at;
    if (!isRecord(a) || typeof a.x !== "number" || typeof a.y !== "number") return null;
    const r = props.ctx.root()?.getBoundingClientRect();
    return { x: (r?.left ?? 0) + a.x, y: (r?.top ?? 0) + a.y };
  };
  return (
    <LibMenu
      open={flag(props.node.props.open)}
      anchor={anchorOf(props.ctx, props.node.props.anchor)}
      near={props.ctx.root()}
      at={at()}
      label={textOf(props.node.props.label) || "Menu"}
      data-node={props.node.id}
      onClose={(reason) => { closeOverlay(props.ctx, props.node.id, reason); }}
    >
      <For each={props.node.children}>{(id) => <MenuEntry id={id} ctx={props.ctx} />}</For>
    </LibMenu>
  );
};

export const Popover: Part = (props) => (
  <LibPopover
    open={flag(props.node.props.open)}
    anchor={anchorOf(props.ctx, props.node.props.anchor)}
    near={props.ctx.root()}
    placement={placementOf(props.node.props.placement)}
    width={popoverWidthOf(props.node.props.width)}
    compactWidth={compactWidthOf(props.node.props.compactWidth)}
    label={textOf(props.node.props.label) || "Popover"}
    data-node={props.node.id}
    onClose={(reason) => { closeOverlay(props.ctx, props.node.id, reason); }}
  >
    <RemoteChildren ids={props.node.children} ctx={props.ctx} />
  </LibPopover>
);
