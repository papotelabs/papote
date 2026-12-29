// `ui-slot`: another plugin's contribution drawn in place. `shell.viewer` is hosted (wiki: Plugin
// manifest, "shell.viewer"): the viewer the person chose (`context.viewer`, as `?viewer=` names
// it) when it matches, else the most specific match (a glob beats a mime), then `priority`; drawn
// in its own worker with `{ name, path?, mime, size?, source }`; no match: `fallback`. A view slot
// of the hosting view's own plugin (`dashboard.panel`) runs the one `contribution` it names
// (RemoteHostedSlot.tsx). `shell.widget` runs the widget of any added plugin the `contribution`
// names, the `context` being its props (RemoteWidgetSlot.tsx). Any other slot: `fallback`, marked `not-hosted`. A `context` over its cap
// (4 KiB here, 20 KiB in a slot of the view's own plugin; plugins/slotContext.ts) runs no view:
// the slot shows that it failed, marked `failed`.

import { slotState } from "./slotState";
import { Match, Show, Switch, createMemo } from "solid-js";
import { isRecord } from "../../api/patch";
import { textOf } from "../../plugins/components";
import { tooLargeText, weighContext } from "../../plugins/slotContext";
import { lentHeadingOffset } from "../../plugins/slotHeading";
import { ownsSlot } from "../../plugins/slotViews";
import { lentLabel } from "../../plugins/viewLabel";
import { Glyph } from "../lib";
import { HostedSlot } from "./RemoteHostedSlot";
import { WidgetSlot } from "./RemoteWidgetSlot";
import { currentLocale } from "../../state/locale";
import { pickViewer, usePlugins } from "../../state/plugins";
import { RemoteView } from "./RemoteView";
import type { Part } from "./remoteCtx";
import { VIEW_FAILED } from "./viewLook";

const SOURCES = ["file", "attachment", "data"] as const;
type Source = (typeof SOURCES)[number];

/** What a viewer is told, read from the slot's `context`; null when it lacks `name`, `mime` or `source`. */
export interface ViewerSlotContext {
  name: string;
  path?: string;
  mime: string;
  size?: number;
  source: Source;
}

/** Reads a `shell.viewer` slot's context and the person's choice in it. */
export function viewerContextOf(value: unknown): { context: ViewerSlotContext; choice: string | null } | null {
  if (!isRecord(value)) return null;
  const { name, path, mime, size, source, viewer } = value;
  if (typeof name !== "string" || name === "" || typeof mime !== "string") return null;
  if (typeof source !== "string" || !(SOURCES as readonly string[]).includes(source)) return null;
  const context: ViewerSlotContext = { name, mime, source: source as Source };
  if (typeof path === "string" && path !== "") context.path = path;
  if (typeof size === "number" && Number.isFinite(size) && size >= 0) context.size = size;
  return { context, choice: typeof viewer === "string" && viewer !== "" ? viewer : null };
}

/** The `fallback` text of a slot, when it has one. */
export const SlotFallback: Part = (props) => (
  <Show when={textOf(props.node.props.fallback)}>{(f) => <p class="ui-text" data-emphasis="low">{f()}</p>}</Show>
);

/** A slot whose `context` weighs too much: no view runs, and the slot says why in its place. */
export function SlotTooLarge(props: { title: string; weight: { bytes: number; max: number } }) {
  return (
    <div class={VIEW_FAILED} role="alert" data-slot-error="context-too-large">
      <span><Glyph name="triangle-alert" /> {tooLargeText(props.title, props.weight, currentLocale())}</span>
    </div>
  );
}

export const Slot: Part = (props) => {
  const slot = () => textOf(props.node.props.slot);
  return (
    <Switch
      fallback={
        <div class="ui-slot" data-slot={slot()} data-slot-state="not-hosted" data-node={props.node.id}>
          <SlotFallback node={props.node} ctx={props.ctx} />
        </div>
      }
    >
      <Match when={slot() === "shell.viewer"}>
        <ViewerSlot node={props.node} ctx={props.ctx} />
      </Match>
      <Match when={slot() === "shell.widget"}>
        <WidgetSlot node={props.node} ctx={props.ctx} />
      </Match>
      <Match when={ownsSlot(props.ctx.plugin, slot())}>
        <HostedSlot node={props.node} ctx={props.ctx} />
      </Match>
    </Switch>
  );
};

/** `shell.viewer`: the chosen or best viewer for the context. */
const ViewerSlot: Part = (props) => {
  const target = createMemo(() => viewerContextOf(props.node.props.context));
  const weight = createMemo(() => weighContext(props.node.props.context, false));
  const tooHeavy = () => { const w = weight(); return w.ok ? null : w; };
  const plugins = usePlugins(() => (target() ? props.ctx.workspace : null));
  const chosen = createMemo(() => {
    const t = target();
    return t ? pickViewer(plugins().data, t.context, t.choice) : null;
  });
  // A new viewer starts its own worker; the same one gets the new context.
  const key = createMemo(() => chosen()?.key ?? null);
  const fallback = () => <SlotFallback node={props.node} ctx={props.ctx} />;
  const viewerTitle = () => { const c = chosen(); return c ? lentLabel(c.viewer.title, c.plugin, props.ctx.plugin) : "The viewer"; };
  return (
    <div
      class="ui-slot"
      data-slot="shell.viewer"
      data-slot-state={slotState(Boolean(chosen()), !weight().ok, Boolean(target()) && plugins().status === "loading")}
      data-viewer={key() ?? undefined}
      data-layout={textOf(props.node.props.layout) === "row" ? "row" : "stack"}
      data-node={props.node.id}
    >
      <Show when={chosen() && tooHeavy()} fallback={
        <Show when={key()} keyed fallback={fallback()}>
          {(k) => {
            const c = chosen();
            if (!c || c.key !== k) return null;
            return (
              <RemoteView
                workspace={props.ctx.workspace}
                plugin={c.plugin.id}
                pluginName={c.plugin.name}
                path={c.viewer.view}
                viewId={c.viewer.id}
                slot="shell.viewer"
                context={{ ...target()?.context }}
                headingOffset={lentHeadingOffset(props.ctx.headingOffset, props.node.props.headingOffset)}
                label={lentLabel(c.viewer.title, c.plugin, props.ctx.plugin)}
              />
            );
          }}
        </Show>
      }>
        {(w) => <SlotTooLarge title={viewerTitle()} weight={w()} />}
      </Show>
    </div>
  );
};
