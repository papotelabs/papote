// `ui-svg` of a view (wiki: Diagrams plugin › The widget: `ui-svg`): the view's SVG text, cleaned
// (svgClean.ts) and drawn with zoom, pan and maximise (DiagramViewer.tsx). Text over the cap, or
// that is not an SVG, shows why in its place.

import { Match, Switch, createMemo } from "solid-js";
import { MAX_FRAME_SVG } from "../../plugins/frameHost";
import { textOf } from "../../plugins/components";
import { DiagramViewer } from "../lib/diagrams/DiagramViewer";
import { svgOf } from "../lib/diagrams/svgClean";
import { bind, keepOf, type Part } from "./remoteCtx";

type Read = { ok: true; svg: SVGSVGElement } | { ok: false; why: string };

/** The `svg` prop as a cleaned element of the page, or why not. */
function read(value: unknown): Read {
  if (typeof value !== "string" || value.trim() === "") return { ok: false, why: "No picture was given." };
  if (value.length > MAX_FRAME_SVG) return { ok: false, why: "The picture is over 2 MB." };
  try {
    return { ok: true, svg: svgOf(value, "The picture") };
  } catch (e) {
    return { ok: false, why: e instanceof Error ? e.message : String(e) };
  }
}

export const RemoteSvg: Part = (props) => {
  const drawn = createMemo(() => read(props.node.props.svg));
  const label = () => textOf(props.node.props.label) || "Picture";
  const drawnSvg = () => { const d = drawn(); return d.ok ? d.svg : null; };
  const whyNot = () => { const d = drawn(); return d.ok ? null : d.why; };
  const fit = () => (props.node.props.fit === "none" ? "none" : "width");
  return (
    <div ref={(el) => { bind(el, props.node.id, props.ctx); }} class="ui-svg" data-node={props.node.id}>
      <Switch>
        {/* Keyed: the viewer reads its drawing once, so a new picture must make a new viewer. Not
            keyed, Switch keeps the child while `drawnSvg()` stays truthy and the old picture stays. */}
        <Match when={drawnSvg()} keyed>
          {(svg) => <DiagramViewer svg={svg} label={label()} fit={fit()} zoom={props.node.props.zoom !== false} keep={keepOf(props.node)} />}
        </Match>
        <Match when={whyNot()}>
          {(why) => <p class="ui-text" data-emphasis="low" role="note">{why()}</p>}
        </Match>
      </Switch>
    </div>
  );
};
