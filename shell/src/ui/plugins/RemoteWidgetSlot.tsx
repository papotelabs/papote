// `ui-slot` on the core slot `shell.widget` (wiki: Plugin manifest, "shell.widget"): `contribution`
// (`<plugin>.<id>`) names a widget of an added plugin, run in its own worker as a Dashboard panel
// is: `init` carries `slot: "shell.widget"` and the slot's `context` as its props, sent again when
// they change; another `contribution` starts another worker. The props are checked against the
// widget's declaration first (plugins/widgetProps.ts): an unknown key or a value of the wrong
// type is dropped, with a console warning naming the plugin and widget. The `context` is capped
// as for any slot (4 KiB; 20 KiB when the widget is the hosting view's own plugin's). Not found,
// not added: `fallback`, marked `empty` (`loading` while the plugins are read).
// The widget's `when` is not in the plugins topic's `slotViews`, so it is not evaluated here.

import { slotState } from "./slotState";
import { Show, createEffect, createMemo, useContext } from "solid-js";
import { textOf } from "../../plugins/components";
import { weighContext } from "../../plugins/slotContext";
import { lentHeadingOffset } from "../../plugins/slotHeading";
import { widgetOf } from "../../plugins/slotViews";
import { hostedViewLabel, lentLabel } from "../../plugins/viewLabel";
import { checkWidgetProps, droppedPropWarning } from "../../plugins/widgetProps";
import { usePlugins } from "../../state/plugins";
import { RemoteView } from "./RemoteView";
import { SlotFallback, SlotTooLarge } from "./RemoteSlot";
import { FramedContext, type Part } from "./remoteCtx";

export const WidgetSlot: Part = (props) => {
  const framed = useContext(FramedContext);
  const plugins = usePlugins(() => props.ctx.workspace);
  const found = createMemo(() => {
    const f = widgetOf(plugins().data, textOf(props.node.props.contribution));
    return f.kind === "found" ? f : null;
  });
  // A new widget (or a new module for it) starts its own worker; the same one gets the new props.
  const key = createMemo(() => {
    const f = found();
    return f ? `${f.plugin.id}.${f.entry.id}:${f.entry.view}` : null;
  });
  const checked = createMemo(() => checkWidgetProps(found()?.entry.props, props.node.props.context));
  const weight = createMemo(() => weighContext(props.node.props.context, found()?.plugin.id === props.ctx.plugin));
  const tooHeavy = () => { const w = weight(); return w.ok ? null : w; };

  // Warn once for each drop in a given context: the same props drawn again say nothing more.
  let warned = "";
  createEffect(() => {
    const f = found();
    if (!f) return;
    const { dropped } = checked();
    const droppedKeys = dropped.map((d) => `${d.why}:${d.key}`).join(",");
    const signature = `${f.plugin.id}.${f.entry.id}|${droppedKeys}`;
    if (signature === warned) return;
    warned = signature;
    for (const d of dropped) console.warn(droppedPropWarning(f.plugin.id, f.entry.id, d));
  });

  const state = () => slotState(Boolean(found()), tooHeavy() !== null, plugins().status === "loading");
  return (
    <div class="ui-slot" data-slot="shell.widget" data-slot-state={state()} data-contribution={key() === null ? undefined : textOf(props.node.props.contribution)} data-node={props.node.id}>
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
              slot="shell.widget"
              context={checked().props}
              headingOffset={lentHeadingOffset(props.ctx.headingOffset, props.node.props.headingOffset)}
              label={hostedViewLabel(title, lender, props.ctx.plugin, { framed: framed() })}
            />}>
              {(w) => <SlotTooLarge title={lentLabel(title, lender, props.ctx.plugin)} weight={w()} />}
            </Show>
          );
        }}
      </Show>
    </div>
  );
};
