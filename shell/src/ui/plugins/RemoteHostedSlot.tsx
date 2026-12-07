// `ui-slot` on a view slot the hosting view's own plugin offers (wiki: Dashboard plugin, "How a
// panel is drawn"): `contribution` (`runner.runs`) names the one lent view to run, found in that
// plugin's `slotViews`; it runs in its own worker with the slot's `context`, sent again when it
// changes, and a different contribution starts another worker. The lent view may write its
// settings back (`config`): relayed to the host as the slot's `config` event, answered by the
// host's `config-result` command (slotConfig.ts). Not found: `fallback`. A `context` over 20 KiB
// (plugins/slotContext.ts) runs no view: the slot says so, marked `failed`. The lent view is a
// region of its own only when no labelled `ui-panel` of the host frames it (plugins/viewLabel.ts).

import { slotState } from "./slotState";
import { Show, createEffect, createMemo, onCleanup, useContext } from "solid-js";
import { isRecord } from "../../api/patch";
import { textOf } from "../../plugins/components";
import { ConfigRelay } from "../../plugins/slotConfig";
import { weighContext } from "../../plugins/slotContext";
import { hostedViewOf } from "../../plugins/slotViews";
import { hostedViewLabel, lentLabel } from "../../plugins/viewLabel";
import { routeMove } from "../../plugins/navigate";
import type { NavigateMessage } from "../../plugins/protocol";
import { navigate } from "../../state/router";
import { usePlugins } from "../../state/plugins";
import { RemoteView } from "./RemoteView";
import { SlotFallback, SlotTooLarge } from "./RemoteSlot";
import { FramedContext, type Part } from "./remoteCtx";

/**
 * A lent view may go to a route, as a pane may (its `path` and `query` are a tab's alone): a
 * Dashboard panel's row opens its page. Checked already, at most 10 a second.
 */
function goToRoute(m: NavigateMessage): void {
  const move = routeMove(m);
  if (move) navigate(move.to, { replace: move.replace });
}

export const HostedSlot: Part = (props) => {
  const slot = () => textOf(props.node.props.slot);
  // A labelled `ui-panel` of the host around the slot names the lent view already.
  const framed = useContext(FramedContext);
  const plugins = usePlugins(() => props.ctx.workspace);
  const found = createMemo(() => {
    const f = hostedViewOf(plugins().data, props.ctx.plugin, slot(), textOf(props.node.props.contribution));
    return f.kind === "found" ? f : null;
  });
  // A new contribution (or a new module for it) starts its own worker; the same one gets the new context.
  const key = createMemo(() => {
    const f = found();
    return f ? `${f.plugin.id}.${f.entry.id}:${f.entry.view}` : null;
  });
  const context = createMemo(() => (isRecord(props.node.props.context) ? { ...props.node.props.context } : {}));
  // Weighed as the prop came, before any worker sees it; a change over the cap stops the running view.
  const weight = createMemo(() => weighContext(props.node.props.context, true));
  const tooHeavy = () => { const w = weight(); return w.ok ? null : w; };

  const relay = new ConfigRelay({
    listens: () => props.ctx.rt.tree.listens(props.node.id, "config"),
    send: (payload) => { props.ctx.rt.event(props.node.id, "config", payload); },
  });
  onCleanup(() => { relay.dispose(); });
  // The host answers with `config-result` on this node; one runtime per drawing of the host.
  createEffect(() => {
    const rt = props.ctx.rt;
    onCleanup(rt.registerTarget(props.node.id, (name, args) => name === "config-result" && relay.answer(args)));
  });

  const state = () => slotState(Boolean(found()), tooHeavy() !== null, plugins().status === "loading");
  return (
    <div class="ui-slot" data-slot={slot()} data-slot-state={state()} data-contribution={key() === null ? undefined : textOf(props.node.props.contribution)} data-node={props.node.id}>
      <Show when={key()} keyed fallback={<SlotFallback node={props.node} ctx={props.ctx} />}>
        {(k) => {
          const f = found();
          if (!f || key() !== k) return null;
          const title = f.entry.title ?? f.entry.id;
          const lender = { id: f.plugin.id, name: f.plugin.name };
          return (
            <Show when={tooHeavy()} fallback={<RemoteView
              workspace={props.ctx.workspace}
              plugin={f.plugin.id}
              pluginName={f.plugin.name}
              path={f.entry.view}
              viewId={f.entry.id}
              slot={f.entry.slot as `${string}.${string}`}
              context={context()}
              label={hostedViewLabel(title, lender, props.ctx.plugin, { framed: framed() })}
              onConfig={(config) => relay.request(config)}
              onNavigate={goToRoute}
            />}>
              {(w) => <SlotTooLarge title={lentLabel(title, lender, props.ctx.plugin)} weight={w()} />}
            </Show>
          );
        }}
      </Show>
    </div>
  );
};
