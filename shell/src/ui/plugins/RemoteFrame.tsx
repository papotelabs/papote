// `ui-frame` of a view: a page of another site, embedded only for an `http(s)` origin the plugin's
// grant has in `permissions.embed` (plugins/frameOrigin.ts; wiki: Plugin sandbox › ui-frame and frames). A `src`
// that is not granted shows a refusal line in its place, and the view is told with an `error` of
// code `bad-frame`. Nothing is drawn until the workspace's plugins are known.

import { createEffect, createMemo, on } from "solid-js";
import { frameGrantOf, planFrame, type FramePlan } from "../../plugins/frameOrigin";
import { usePlugins } from "../../state/plugins";
import { frameElement } from "./frameElement";
import { bind, type Part } from "./remoteCtx";

/** Same plan, same element: a redraw of the node that changes nothing keeps the page loaded. */
const samePlan = (a: FramePlan | null, b: FramePlan | null) => JSON.stringify(a) === JSON.stringify(b);

export const RemoteFrame: Part = (props) => {
  const plugins = usePlugins(() => props.ctx.workspace);
  const plan = createMemo<FramePlan | null>(() => {
    const snapshot = plugins().data;
    if (!snapshot) return null;
    const plugin = Object.hasOwn(snapshot.plugins, props.ctx.plugin) ? (snapshot.plugins[props.ctx.plugin] ?? undefined) : undefined;
    const p = props.node.props;
    return planFrame({ src: p.src, title: p.title, height: p.height, allow: p.allow, sandbox: p.sandbox }, frameGrantOf(plugin), location.origin);
  }, null, { equals: samePlan });
  const element = createMemo(() => {
    const p = plan();
    return p ? frameElement(p) : null;
  });
  // Each new refusal is told to the view once.
  createEffect(on(plan, (p) => {
    if (p && !p.ok) props.ctx.rt.refuse(props.node.id, "bad-frame", p.message);
  }));
  return (
    <div ref={(el) => { bind(el, props.node.id, props.ctx); }} class="ui-frame-box flex min-block-0 flex-[1_1_auto] flex-col" data-node={props.node.id}>
      {element()}
    </div>
  );
};
