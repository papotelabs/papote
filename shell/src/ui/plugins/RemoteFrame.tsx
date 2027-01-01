// `ui-frame` of a view: a page of another site, embedded only for an `http(s)` origin the plugin's
// grant has in `permissions.embed` (plugins/frameOrigin.ts; wiki: Plugin sandbox › ui-frame and frames). A `src`
// that is not granted shows a refusal line in its place, and the view is told with an `error` of
// code `bad-frame`. A granted page that does not come (the window's policy refuses it, or it does
// not load in time) shows the same line (frameWatch.ts). Nothing is drawn until the workspace's
// plugins are known.

import { Show, createEffect, createMemo, on, onCleanup } from "solid-js";
import { frameGrantOf, planFrame, type FramePlan } from "../../plugins/frameOrigin";
import { framesAvailable } from "../../state/frames";
import { usePlugins } from "../../state/plugins";
import { BrowserUnavailable } from "./BrowserUnavailable";
import { frameElement } from "./frameElement";
import { watchFrame } from "./frameWatch";
import { bind, type Part } from "./remoteCtx";

/** Same plan, same element: a redraw of the node that changes nothing keeps the page loaded. */
const samePlan = (a: FramePlan | null, b: FramePlan | null) => JSON.stringify(a) === JSON.stringify(b);

/** The frame, or in a browser tab (no app, a server policy with no frame) a short "not available" line and no iframe. */
export const RemoteFrame: Part = (props) => (
  <Show when={framesAvailable()} fallback={<BrowserUnavailable what="frame" />}>
    <DrawnFrame {...props} />
  </Show>
);

const DrawnFrame: Part = (props) => {
  const plugins = usePlugins(() => props.ctx.workspace);
  const plan = createMemo<FramePlan | null>(() => {
    const snapshot = plugins().data;
    if (!snapshot) return null;
    const plugin = Object.hasOwn(snapshot.plugins, props.ctx.plugin) ? (snapshot.plugins[props.ctx.plugin] ?? undefined) : undefined;
    const p = props.node.props;
    return planFrame({ src: p.src, title: p.title, height: p.height, allow: p.allow, sandbox: p.sandbox }, frameGrantOf(plugin), location.origin);
  }, null, { equals: samePlan });
  // The watch ends, and its line goes, before the next plan's element takes the box.
  const element = createMemo(() => {
    const p = plan();
    if (!p) return null;
    const el = frameElement(p);
    if (p.ok && el instanceof HTMLIFrameElement) onCleanup(watchFrame(el, p.origin));
    return el;
  });
  // Each new refusal is told to the view once.
  createEffect(on(plan, (p) => {
    if (p && !p.ok) props.ctx.rt.refuse(props.node.id, "bad-frame", p.message);
  }));
  // A shown frame with no `height` of its own: `ui-frame-fill` lets a tab page that holds it near
  // its root give it the room left (tailwind.css's `framed`, viewLook.ts's FRAME_PAGE).
  const fills = () => {
    const p = plan();
    return p !== null && p.ok && p.height === null;
  };
  return (
    <div ref={(el) => { bind(el, props.node.id, props.ctx); }} class="ui-frame-box flex min-block-0 flex-[1_1_auto] flex-col" classList={{ "ui-frame-fill": fills() }} data-node={props.node.id}>
      {element()}
    </div>
  );
};
