// The part of a `ui-slot` that runs another plugin's view in a `RemoteView` — the Dashboard's lent
// view (RemoteHostedSlot.tsx) and a `shell.widget` (RemoteWidgetSlot.tsx) — or says its `context`
// weighs too much to run it. Each slot says what differs: its `slot`, `context` and, for a lent
// view, the settings relay and the navigation.

import { Show, useContext } from "solid-js";
import type { NavigateMessage } from "../../plugins/protocol";
import type { ContextWeight } from "../../plugins/slotContext";
import { lentHeadingOffset } from "../../plugins/slotHeading";
import type { HostedLookup } from "../../plugins/slotViews";
import { hostedViewLabel, lentLabel } from "../../plugins/viewLabel";
import { SlotFallback, SlotTooLarge } from "./RemoteSlot";
import { RemoteView, type RemoteViewProps } from "./RemoteView";
import { FramedContext, type Part } from "./remoteCtx";

export type FoundView = Extract<HostedLookup, { kind: "found" }>;

type SlotPartProps = Parameters<Part>[0];

export interface LentViewProps extends SlotPartProps {
  /** The view the slot names, once found. */
  found: FoundView | null;
  /** Changes when another view, or another module for it, is to run: a new worker starts. */
  key: string | null;
  /** The weight of the `context` when it is over the cap: no view runs. */
  tooHeavy: Extract<ContextWeight, { ok: false }> | null;
  slot: RemoteViewProps["slot"];
  context: Record<string, unknown>;
  onConfig?: RemoteViewProps["onConfig"];
  onNavigate?: (message: NavigateMessage) => void;
}

export function LentView(props: LentViewProps) {
  // A labelled `ui-panel` of the host around the slot names the lent view already.
  const framed = useContext(FramedContext);
  return (
    <Show when={props.key} keyed fallback={<SlotFallback node={props.node} ctx={props.ctx} />}>
      {(k) => {
        const f = props.found;
        if (!f || props.key !== k) return null;
        const title = f.entry.title ?? f.entry.id;
        const lender = { id: f.plugin.id, name: f.plugin.name };
        return (
          <Show when={props.tooHeavy} fallback={<RemoteView
            workspace={props.ctx.workspace}
            plugin={f.plugin.id}
            pluginName={f.plugin.name}
            path={f.entry.view}
            viewId={f.entry.id}
            slot={props.slot}
            context={props.context}
            label={hostedViewLabel(title, lender, props.ctx.plugin, { framed: framed() })}
            headingOffset={lentHeadingOffset(props.ctx.headingOffset, props.node.props.headingOffset)}
            onConfig={props.onConfig}
            onNavigate={props.onNavigate}
          />}>
            {(w) => <SlotTooLarge title={lentLabel(title, lender, props.ctx.plugin)} weight={w()} />}
          </Show>
        );
      }}
    </Show>
  );
}
