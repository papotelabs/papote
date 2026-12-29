// The wand the shell adds to a plugin node naming a `menu` place (a `ui-stack`, a `ui-row`, a list's
// row, a `ui-page-header`), with its `menuContext`: no prop of its own. It goes at the end of the node
// (a header's title row), or at the end of a `wandSlot` row or stack inside it (wandSlots.ts); the
// node's right-click is not moved.

import { Show, createComputed, createMemo, onCleanup, useContext, type JSX } from "solid-js";
import { textOf } from "../../plugins/components";
import { normalizePlace } from "../../plugins/contributions";
import { menuContextOf } from "../../state/shellMenu";
import { flag, type Ctx } from "./remoteCtx";
import { WandButton } from "./WandButton";
import { WandHostContext, createWandHost, namedHost, type WandHost } from "./wandSlots";

/** A row's wand shows while the row is hovered or focused, as its other tools do. */
const ROW_WAND = "opacity-0 group-hover/row:opacity-100 group-data-focused/row:opacity-100 focus-visible:opacity-100";

function NodeWand(props: { ctx: Ctx; menu: unknown; menuContext: unknown; inRow: boolean }) {
  const place = () => {
    const name = textOf(props.menu);
    return name === "" ? "" : normalizePlace(props.ctx.plugin, name);
  };
  return (
    <Show when={place() !== ""}>
      <WandButton
        workspace={props.ctx.workspace}
        place={place()}
        context={menuContextOf(props.menuContext)}
        owner={props.ctx.plugin}
        inRow={props.inRow}
        class={props.inRow ? ROW_WAND : undefined}
      />
    </Show>
  );
}

/**
 * A node's children as a wand host, then the node's own wand unless a `wandSlot` inside took it,
 * then, when the node is itself a `wandSlot`, the wand of the nearest named host around it.
 */
export function WandHosted(props: {
  ctx: Ctx;
  menu: unknown;
  menuContext: unknown;
  wandSlot?: unknown;
  /** A list row's: out of the tab order, shown on hover. */
  inRow?: boolean;
  children: JSX.Element;
}) {
  const parent = useContext(WandHostContext);
  const host = createWandHost(parent, {
    menu: () => props.menu,
    menuContext: () => props.menuContext,
    inRow: () => props.inRow === true,
  });
  return (
    <>
      <WandHostContext.Provider value={host}>{props.children}</WandHostContext.Provider>
      <HostWand ctx={props.ctx} host={host} />
      <Show when={flag(props.wandSlot)}>
        <SlotWand ctx={props.ctx} from={parent} />
      </Show>
    </>
  );
}

/**
 * A host's own wand, for a node that draws it somewhere of its choosing (a page header: at the end
 * of its title row) rather than after its children: none while a `wandSlot` inside claimed it.
 */
export function HostWand(props: { ctx: Ctx; host: WandHost }) {
  return (
    <Show when={!props.host.claimed()}>
      <NodeWand ctx={props.ctx} menu={props.host.menu()} menuContext={props.host.menuContext()} inRow={props.host.inRow()} />
    </Show>
  );
}

/** A `wandSlot`'s wand: the nearest named host's, claimed while drawn here. */
export function SlotWand(props: { ctx: Ctx; from: WandHost | undefined }) {
  const target = createMemo(() => namedHost(props.from));
  // At once, not after paint: the host's own wand is then never drawn.
  createComputed(() => {
    const t = target();
    if (t !== undefined) onCleanup(t.claim());
  });
  return (
    <Show when={target()} keyed>
      {(t) => <NodeWand ctx={props.ctx} menu={t.menu()} menuContext={t.menuContext()} inRow={t.inRow()} />}
    </Show>
  );
}
