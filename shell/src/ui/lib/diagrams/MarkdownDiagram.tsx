// A fenced block of a Markdown document drawn as a picture by a plugin's render frame
// (`shell.fence`, wiki: Diagrams plugin): the SVG text the frame answers is cleaned before it meets
// the page, then shown with zoom, pan and maximise (DiagramViewer.tsx). Drawn again for a new
// source, drawer or theme; the last drawing stays up meanwhile. When it cannot be drawn, the block
// stays its source, as any code block, with the reason under it. The shell draws no diagram of its
// own: with no plugin for a language, the block is plain code.

import { Match, Switch, createResource, type JSX } from "solid-js";
import { drawSafely, type Drawn } from "../../../state/diagram";
import { drawInFrame } from "../../../state/frames";
import { themeMode } from "../../../state/theme";
import { DOC_LOOK } from "../markdownLook";
import { DiagramViewer } from "./DiagramViewer";
import { diagramTheme } from "./diagramTheme";
import { svgOf } from "./svgClean";

const FIGURE = "md-diagram relative m-0 grid place-items-center rounded-sm border border-border bg-surface px-3 pbs-5 pbe-3";
const LANG = "absolute inset-bs-[0.3rem] inset-e-[0.45rem] font-mono text-[0.6rem] font-semibold uppercase tracking-[0.04em] text-muted";
const NOTE = "m-0 -mbs-1 text-sm text-muted";
const BUSY = "py-3 text-sm text-muted";

/** The block as code, as it is when not drawn, and why it was not. */
function Undrawn(props: { lang: string; source: string; reason: string }) {
  return (
    <div class="flex flex-col gap-2" data-diagram-failed={props.lang}>
      <pre class={DOC_LOOK.pre} tabindex="0" data-lang={props.lang}><code class={DOC_LOOK.preCode}>{props.source}</code></pre>
      <p class={NOTE}>This {props.lang === "salt" ? "wireframe" : "diagram"} could not be drawn: {props.reason}</p>
    </div>
  );
}

/** The frame while drawing: the language in the corner and a busy line. */
function Busy(props: { lang: string; children: JSX.Element }) {
  return (
    <figure class={FIGURE} data-diagram={props.lang} aria-label="Diagram">
      <span class={LANG} aria-hidden="true">{props.lang}</span>
      {props.children}
    </figure>
  );
}

/** Who draws a fenced block through `shell.fence`: the plugin's render frame in this workspace. */
export interface FenceDrawer {
  workspace: string;
  plugin: string;
  frame: string;
}

export function FrameDiagram(props: { lang: string; source: string; drawer: FenceDrawer }) {
  const [drawing] = createResource(
    () => ({ lang: props.lang, source: props.source, drawer: props.drawer, theme: themeMode() }),
    (key): Promise<Drawn<SVGSVGElement>> =>
      drawSafely(async () => svgOf(await drawInFrame(key.drawer, { lang: key.lang, source: key.source, theme: diagramTheme() }))),
  );
  const svg = () => { const d = drawing.latest; return d?.ok === true ? d.value : null; };
  const reason = () => { const d = drawing.latest; return d?.ok === false ? d.message : null; };
  const label = (el: SVGSVGElement) => el.getAttribute("aria-label") || el.querySelector("title")?.textContent || "Diagram";
  return (
    <Switch fallback={<Busy lang={props.lang}><p class={BUSY} aria-busy="true">Drawing the diagram…</p></Busy>}>
      <Match when={reason()}>{(r) => <Undrawn lang={props.lang} source={props.source} reason={r()} />}</Match>
      <Match when={svg()}>{(el) => <DiagramViewer svg={el()} lang={props.lang} label={label(el())} />}</Match>
    </Switch>
  );
}
