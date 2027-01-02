// A figure with zoom, pan and maximise, for a drawing (DiagramViewer.tsx) or a raster image
// (ImageViewer.tsx): the content in the document, fitted to the column, with a toolbar on hover and
// keyboard focus; maximised, the same content in a modal `<dialog>` filling the window, where the
// plain wheel zooms, with 100% and Close. Escape or Close puts it back and focus returns to Maximise.
// Keys on the focused figure: `+` `-` zoom, `0` fits, arrows pan, Enter maximises. With `keep`, the
// zoom and pan set in the document are kept (ZoomPane.tsx); being maximised is an overlay, never kept.

import { Show, createSignal, type JSX } from "solid-js";
import { Portal } from "solid-js/web";
import { IconButton } from "../Button";
import { scrollFocus } from "../scrollFocus";
import { diagramWords } from "./diagramStrings";
import { BAR_HIDDEN, Bar, Pane, onKey, type PaneApi } from "./ZoomPane";
import type { Size } from "./zoom";

const FRAME = "group relative m-0 rounded-sm border border-border bg-surface outline-none focus-visible:ring-2 focus-visible:ring-focus";
const FRAME_BARE = "m-0 outline-none";
const DIALOG = "m-0 block-full inline-full max-block-none max-inline-none border-0 bg-surface p-0 text-inherit backdrop:bg-backdrop";
const LANG = "pointer-events-none absolute inset-bs-[0.3rem] inset-s-[0.45rem] font-mono text-xs font-semibold uppercase tracking-[0.04em] text-muted";

export interface ZoomFigureProps {
  label: string;
  /** The content's natural size. */
  size: Size;
  /** Draws the content; called once for the document, once for the maximised view. */
  draw: () => JSX.Element;
  /** The document box's height for its width. */
  height: (width: number) => number;
  /** Without zoom: the content alone, no toolbar nor gestures. */
  zoom?: boolean;
  /** No frame: a small picture without zoom. */
  bare?: boolean;
  /** Shown in the corner (`mermaid`). */
  lang?: string;
  /** Extra attributes of the `<figure>` (`data-*`). */
  attrs?: Record<string, string>;
  /** Replaces the frame's look. */
  frameClass?: string;
  /** false: no Maximise (the figure is already in a dialog). */
  maximise?: boolean;
  /** The toolbar always shown, not only on hover and focus. */
  alwaysBar?: boolean;
  /** The owner's name (useKept.ts): the zoom and pan set in the document are kept under it; maximised is not. */
  keep?: string;
  /** Where in the owner the figure is (ZoomPane's `keepAt`). */
  keepAt?: string;
}

export function ZoomFigure(props: ZoomFigureProps) {
  const [maximised, setMaximised] = createSignal(false);
  let docApi: PaneApi | undefined;
  let maxApi: PaneApi | undefined;
  let maximiseButton: HTMLButtonElement | undefined;
  const zoomable = () => props.zoom !== false;
  const canMaximise = () => zoomable() && props.maximise !== false;
  const open = () => { if (canMaximise()) setMaximised(true); };
  const close = () => {
    setMaximised(false);
    queueMicrotask(() => maximiseButton?.focus());
  };
  return (
    <figure
      {...props.attrs}
      class={props.bare ? FRAME_BARE : (props.frameClass ?? FRAME)}
      role="group"
      aria-label={props.label}
      {...scrollFocus(zoomable())}
      onKeyDown={(e) => { if (e.target === e.currentTarget && onKey(e, docApi, open)) e.preventDefault(); }}
    >
      <Show when={props.lang}>{(l) => <span class={LANG} aria-hidden="true">{l()}</span>}</Show>
      <Show
        when={!maximised()}
        fallback={<div style={{ "block-size": "6rem" }} class="grid place-items-center text-sm text-muted">{diagramWords.t("viewer.maximised")}</div>}
      >
        <Pane draw={props.draw} size={props.size} height={props.height} cap={1} plainWheel={false} gestures={zoomable()} api={(a) => { docApi = a; }} keep={zoomable() ? props.keep : undefined} keepAt={props.keepAt} />
      </Show>
      <Show when={zoomable()}>
        <Bar api={() => docApi} class={props.alwaysBar === true ? undefined : BAR_HIDDEN}>
          <Show when={canMaximise()}>
            <IconButton ref={(el: HTMLButtonElement) => { maximiseButton = el; }} size="small" icon="maximize-2" label={diagramWords.t("viewer.maximise")} onPress={open} />
          </Show>
        </Bar>
      </Show>
      <Show when={maximised()}>
        <Portal>
          <ZoomDialog label={props.label} size={props.size} draw={props.draw} onClose={close} onKeys={(e) => onKey(e, maxApi, null)} setApi={(a) => { maxApi = a; }} />
        </Portal>
      </Show>
    </figure>
  );
}

/** The modal `<dialog>` of a maximised figure; `onKeys` answers true for a key it used. */
function ZoomDialog(props: { label: string; size: Size; draw: () => JSX.Element; onClose: () => void; onKeys: (e: KeyboardEvent) => boolean; setApi: (api: PaneApi) => void }) {
  let api: PaneApi | undefined;
  return (
    <dialog
      class={DIALOG}
      aria-label={props.label}
      ref={(el) => { queueMicrotask(() => { if (el.isConnected && !el.open) el.showModal(); }); }}
      onCancel={(e) => { e.preventDefault(); props.onClose(); }}
      onKeyDown={(e) => { if (e.key !== "Escape" && props.onKeys(e)) e.preventDefault(); }}
    >
      <div class="relative block-full inline-full" tabindex="-1">
        <Pane draw={props.draw} size={props.size} height={() => null} cap={4} plainWheel gestures api={(a) => { api = a; props.setApi(a); }} class="block-full inline-full" />
        <Bar api={() => api}>
          <IconButton size="small" icon="minimize-2" label={diagramWords.t("viewer.actual")} onPress={() => api?.actual()} />
          <IconButton size="small" icon="x" label={diagramWords.t("viewer.close")} onPress={props.onClose} />
        </Bar>
      </div>
    </dialog>
  );
}
