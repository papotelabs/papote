// A fenced block of a Markdown document drawn as a picture by a plugin's render frame
// (`shell.fence`, wiki: Diagrams plugin): the SVG text the frame answers is cleaned before it meets
// the page, then shown with zoom, pan and maximise (DiagramViewer.tsx). Drawn again for a new
// source, drawer or theme; the last drawing stays up meanwhile. When it cannot be drawn, the block
// stays its source, as any code block, with the reason under it. The shell draws no diagram of its
// own: with no plugin for a language, the block is plain code.

import { Match, Show, Switch, createResource, type JSX } from "solid-js";
import type { WireNode } from "@papote/plugin";
import { drawSafely, type Drawn } from "../../../state/diagram";
import { drawInFrame, framesAvailable } from "../../../state/frames";
import { themeMode } from "../../../state/theme";
import { DOC_LOOK } from "../markdownLook";
import { DiagramViewer } from "./DiagramViewer";
import { diagramTheme } from "./diagramTheme";
import { diagramWords } from "./diagramStrings";
import { readFrameAnswer } from "./frameAnswer";
import { svgOf } from "./svgClean";
import { UiPicture } from "./UiPicture";

const FIGURE = "md-diagram relative m-0 grid place-items-center rounded-sm border border-border bg-surface px-3 pbs-5 pbe-3";
const LANG = "absolute inset-bs-[0.3rem] inset-e-[0.45rem] font-mono text-xs font-semibold uppercase tracking-[0.04em] text-muted";
const NOTE = "m-0 -mbs-1 text-sm text-muted";
const BUSY = "py-3 text-sm text-muted";

/** The block as code, as it is when not drawn, and why it was not. */
function Undrawn(props: { lang: string; source: string; reason: string }) {
  return (
    <div class="flex flex-col gap-2" data-diagram-failed={props.lang}>
      <PlainCode lang={props.lang} source={props.source} />
      <p class={NOTE}>{diagramWords.t(props.lang === "salt" ? "fence.failedWireframe" : "fence.failed", { reason: props.reason })}</p>
    </div>
  );
}

/** The frame while drawing: the language in the corner and a busy line. */
function Busy(props: { lang: string; children: JSX.Element }) {
  return (
    <figure class={FIGURE} data-diagram={props.lang} aria-label={diagramWords.t("fence.label")}>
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

/** What a block came to: a cleaned SVG, or a tree of components the shell draws itself (frameAnswer.ts). */
export type Picture = { kind: "svg"; svg: SVGSVGElement } | { kind: "ui"; width: number; node: WireNode };

/**
 * Draws `source` in `drawer`'s frame and reads its answer. A frame may hand the block over, once, to the
 * plugin of this workspace that draws another language (`others`): the Mockups plugin's wireframes go to
 * the Diagrams plugin's `salt`, so Mockups carries none of its code.
 */
async function pictureOf(drawer: FenceDrawer, lang: string, source: string, others: (lang: string) => FenceDrawer | undefined, handedOver = false): Promise<Picture> {
  const answer = readFrameAnswer(await drawInFrame(drawer, { lang, source, theme: diagramTheme() }));
  if (answer.kind === "svg") return { kind: "svg", svg: svgOf(answer.text) };
  if (answer.kind === "ui") return answer;
  if (handedOver) throw new Error(diagramWords.t("fence.handedTwice"));
  const to = others(answer.lang);
  if (to === undefined) throw new Error(diagramWords.t("fence.noDrawer", { lang: answer.lang }));
  return pictureOf(to, answer.lang, answer.source, others, true);
}

/** A scrollable box the keyboard reaches: a named group, as a document's code blocks are. */
const SCROLL_FOCUS = { tabindex: 0 } as const;

/** The block as plain code, nothing drawn and nothing said: where there are no frames (a browser tab). */
function PlainCode(props: { lang: string; source: string }) {
  return <pre class={DOC_LOOK.pre} role="group" aria-label={diagramWords.t("fence.source")} {...SCROLL_FOCUS} data-lang={props.lang}><code class={DOC_LOOK.preCode}>{props.source}</code></pre>;
}

export function FrameDiagram(props: { lang: string; source: string; drawer: FenceDrawer; others?: (lang: string) => FenceDrawer | undefined }) {
  // Decided once per block: the mode of the page never changes.
  return (
    <Show when={framesAvailable()} fallback={<PlainCode lang={props.lang} source={props.source} />}>
      <DrawnDiagram {...props} />
    </Show>
  );
}

function DrawnDiagram(props: { lang: string; source: string; drawer: FenceDrawer; others?: (lang: string) => FenceDrawer | undefined }) {
  const [drawing] = createResource(
    () => ({ lang: props.lang, source: props.source, drawer: props.drawer, theme: themeMode() }),
    (key): Promise<Drawn<Picture>> => drawSafely(() => pictureOf(key.drawer, key.lang, key.source, props.others ?? (() => undefined))),
  );
  const picture = () => { const d = drawing.latest; return d?.ok === true ? d.value : null; };
  const reason = () => { const d = drawing.latest; return d?.ok === false ? d.message : null; };
  const label = (el: SVGSVGElement) => el.getAttribute("aria-label") || el.querySelector("title")?.textContent || diagramWords.t("fence.label");
  const svg = () => { const p = picture(); return p?.kind === "svg" ? p.svg : null; };
  const tree = () => { const p = picture(); return p?.kind === "ui" ? p : null; };
  return (
    <Switch fallback={<Busy lang={props.lang}><p class={BUSY} aria-busy="true">{diagramWords.t("fence.busy")}</p></Busy>}>
      <Match when={reason()}>{(r) => <Undrawn lang={props.lang} source={props.source} reason={r()} />}</Match>
      {/* Keyed: a viewer reads its drawing once, so a new drawing (a theme switch, a new source or
          drawer) must make a new viewer. Not keyed, Switch keeps the child while `svg()` stays truthy. */}
      <Match when={svg()} keyed>{(el) => <DiagramViewer svg={el} lang={props.lang} label={label(el)} />}</Match>
      <Match when={tree()}>
        {(t) => <UiPicture workspace={props.drawer.workspace} plugin={props.drawer.plugin} lang={props.lang} width={t().width} node={t().node} label={diagramWords.t("fence.picture")} />}
      </Match>
    </Switch>
  );
}
