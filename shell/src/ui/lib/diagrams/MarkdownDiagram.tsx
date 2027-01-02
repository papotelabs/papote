// A fenced block of a Markdown document drawn as a picture by a plugin's render frame
// (`shell.fence`, wiki: Diagrams plugin): the SVG text the frame answers is cleaned before it meets
// the page, then shown with zoom, pan and maximise (DiagramViewer.tsx). Drawn again for a new
// source, drawer or theme; the last drawing stays up meanwhile. When it cannot be drawn, the block
// says why, named as what it is (`fenceNoun`), above its source, folded: a syntax error in the
// drawer's own words, a frame's own trouble plainly (`fenceFailure`). The shell draws no diagram
// of its own: with no plugin for a language, or where there are no frames (a browser tab), the
// block is plain code (`PlainCode`).

import { Match, Show, Switch, createResource, untrack, type JSX } from "solid-js";
import type { WireNode } from "@papote/plugin";
import { FrameError, type FrameFailure } from "../../../plugins/frameHost";
import { drawSafely, drawingError, type Drawn } from "../../../state/diagram";
import { drawInFrame, framesAvailable } from "../../../state/frames";
import { themeMode } from "../../../state/theme";
import { DOC_LOOK, MD_DETAILS } from "../markdownLook";
import { SCROLL_FOCUS } from "../scrollFocus";
import { readOpen, type KeptAt } from "../markdownKept";
import { useKept } from "../useKept";
import { DiagramViewer } from "./DiagramViewer";
import { diagramTheme } from "./diagramTheme";
import { diagramWords, fenceNoun } from "./diagramStrings";
import { readFrameAnswer } from "./frameAnswer";
import { svgOf } from "./svgClean";
import { UiPicture } from "./UiPicture";

const FIGURE = "md-diagram relative m-0 grid place-items-center rounded-sm border border-border bg-surface px-3 pbs-5 pbe-3";
const LANG = "absolute inset-bs-[0.3rem] inset-e-[0.45rem] font-mono text-xs font-semibold uppercase tracking-[0.04em] text-muted";
const BUSY = "py-3 text-sm text-muted";
/** A block that was not drawn: why, then its source folded. */
const UNDRAWN = {
  box: "flex min-inline-0 flex-col gap-2",
  note: "m-0 text-sm text-muted [overflow-wrap:anywhere]",
  summary: "cursor-pointer text-sm text-muted hover:text-text",
  detail: "m-0 text-xs text-muted [overflow-wrap:anywhere]",
} as const;

/** Why a block was not drawn: `reason` for the person; `detail`, what the frame reported when the reason does not say it. */
export interface FenceFailure {
  reason: string;
  detail: string | null;
}

const PLAIN: Record<FrameFailure, "fence.notStarted" | "fence.stopped" | "fence.slow"> = {
  start: "fence.notStarted",
  stopped: "fence.stopped",
  slow: "fence.slow",
};

/** A failure in the person's words: a frame's own trouble said plainly, any other error (a syntax error, a limit) as its message. */
export function fenceFailure(error: unknown): FenceFailure {
  if (!(error instanceof FrameError)) return { reason: drawingError(error), detail: null };
  return { reason: diagramWords.t(PLAIN[error.kind]), detail: error.kind === "start" ? drawingError(error) : null };
}

/**
 * The block as plain code, nothing drawn and nothing said, its box named by what the block is: where
 * there are no frames (a browser tab), where no plugin draws its language any more (fenceDiagrams.tsx),
 * and the source of a block that was not drawn.
 */
export function PlainCode(props: { lang: string; source: string }) {
  return <pre class={DOC_LOOK.pre} role="group" aria-label={diagramWords.t(`fence.source.${fenceNoun(props.lang)}`)} {...SCROLL_FOCUS} data-lang={props.lang}><code class={DOC_LOOK.preCode}>{props.source}</code></pre>;
}

/**
 * Why the block was not drawn, then its source as code, folded: the reason is what the person came
 * for. Where the document is kept, the fold opened is kept.
 */
function Undrawn(props: { lang: string; source: string; failure: FenceFailure; kept?: KeptAt }) {
  const [open, setOpen] = useKept(() => props.kept?.keep, `${untrack(() => props.kept?.at) ?? ""}source`, false, readOpen);
  return (
    <div class={UNDRAWN.box} data-diagram-failed={props.lang}>
      <p class={UNDRAWN.note}>{diagramWords.t(`fence.failed.${fenceNoun(props.lang)}`, { reason: props.failure.reason })}</p>
      <details class={MD_DETAILS.box} open={open()} onToggle={(e) => { setOpen(e.currentTarget.open); }}>
        <summary class={UNDRAWN.summary}>{diagramWords.t("fence.showSource")}</summary>
        <div class={MD_DETAILS.body}>
          <PlainCode lang={props.lang} source={props.source} />
          <Show when={props.failure.detail}>
            {(detail) => <p class={UNDRAWN.detail}>{diagramWords.t("fence.detail", { detail: detail() })}</p>}
          </Show>
        </div>
      </details>
    </div>
  );
}

/** The frame while drawing: the language in the corner and a busy line. */
function Busy(props: { lang: string; children: JSX.Element }) {
  return (
    <figure class={FIGURE} data-diagram={props.lang} aria-label={diagramWords.t(`fence.label.${fenceNoun(props.lang)}`)}>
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

/** `kept`: where the block keeps its zoom and its source's fold, in a kept document (markdownKept.ts). */
export function FrameDiagram(props: { lang: string; source: string; drawer: FenceDrawer; others?: (lang: string) => FenceDrawer | undefined; kept?: KeptAt }) {
  // Decided once per block: the mode of the page never changes.
  return (
    <Show when={framesAvailable()} fallback={<PlainCode lang={props.lang} source={props.source} />}>
      <DrawnDiagram {...props} />
    </Show>
  );
}

function DrawnDiagram(props: { lang: string; source: string; drawer: FenceDrawer; others?: (lang: string) => FenceDrawer | undefined; kept?: KeptAt }) {
  const [drawing] = createResource(
    () => ({ lang: props.lang, source: props.source, drawer: props.drawer, theme: themeMode() }),
    (key): Promise<Drawn<Picture, FenceFailure>> => drawSafely(() => pictureOf(key.drawer, key.lang, key.source, props.others ?? (() => undefined)), fenceFailure),
  );
  const picture = () => { const d = drawing.latest; return d?.ok === true ? d.value : null; };
  const failure = () => { const d = drawing.latest; return d?.ok === false ? d : null; };
  const noun = () => fenceNoun(props.lang);
  const label = (el: SVGSVGElement) => el.getAttribute("aria-label") || el.querySelector("title")?.textContent || diagramWords.t(`fence.label.${noun()}`);
  const svg = () => { const p = picture(); return p?.kind === "svg" ? p.svg : null; };
  const tree = () => { const p = picture(); return p?.kind === "ui" ? p : null; };
  return (
    <Switch fallback={<Busy lang={props.lang}><p class={BUSY} aria-busy="true">{diagramWords.t(`fence.busy.${noun()}`)}</p></Busy>}>
      <Match when={failure()}>{(f) => <Undrawn lang={props.lang} source={props.source} failure={f()} kept={props.kept} />}</Match>
      {/* Keyed: a viewer reads its drawing once, so a new drawing (a theme switch, a new source or
          drawer) must make a new viewer. Not keyed, Switch keeps the child while `svg()` stays truthy. */}
      <Match when={svg()} keyed>{(el) => <DiagramViewer svg={el} lang={props.lang} label={label(el)} keep={props.kept?.keep} keepAt={props.kept?.at} />}</Match>
      <Match when={tree()}>
        {(t) => <UiPicture workspace={props.drawer.workspace} plugin={props.drawer.plugin} lang={props.lang} width={t().width} node={t().node} label={diagramWords.t(`fence.label.${noun()}`)} />}
      </Match>
    </Switch>
  );
}
