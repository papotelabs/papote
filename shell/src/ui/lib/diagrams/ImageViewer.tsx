// A raster image (or an SVG file drawn as `<img>`) with the zoom, pan, fit and maximise of a
// drawing (ZoomFigure.tsx). The image is read once for its natural size; until then nothing is
// drawn but the figure's place. `ImageLightbox` is the same, opened over the page for an image the
// page shows small (a Markdown picture, a thumbnail).

import { Show, createEffect, createSignal, onCleanup, type JSX } from "solid-js";
import { Portal } from "solid-js/web";
import { IconButton } from "../Button";
import { diagramWords } from "./diagramStrings";
import { ZoomFigure } from "./ZoomFigure";
import { Bar, Pane, onKey, type PaneApi } from "./ZoomPane";
import type { Size } from "./zoom";

type HTMLReferrerPolicy = Exclude<ReferrerPolicy, "">;

/** The natural size of the image at `src`, null while it loads, or when it cannot be decoded (then `onBroken` is called). */
export function useImageSize(src: () => string, known?: () => Size | null | undefined, onBroken?: () => void, referrerPolicy?: () => HTMLReferrerPolicy | undefined): () => Size | null {
  const [size, setSize] = createSignal<Size | null>(null);
  createEffect(() => {
    const url = src();
    const given = known?.();
    if (given) {
      setSize(given);
      return;
    }
    setSize(null);
    const probe = new Image();
    let live = true;
    probe.onload = () => { if (live) setSize({ w: Math.max(1, probe.naturalWidth), h: Math.max(1, probe.naturalHeight) }); };
    probe.onerror = () => { if (live) onBroken?.(); };
    // The policy is set before the address: the request starts when the address is set.
    const policy = referrerPolicy?.();
    if (policy) probe.referrerPolicy = policy;
    probe.src = url;
    onCleanup(() => { live = false; probe.onload = null; probe.onerror = null; });
  });
  return size;
}

/** The `<img>` the stage scales: its natural size set, never dragged as a file. */
function drawImage(src: string, label: string, size: Size, cls: string | undefined, referrerPolicy?: HTMLReferrerPolicy): JSX.Element {
  return <img class={cls} src={src} alt={label} width={size.w} height={size.h} draggable={false} decoding="async" referrerpolicy={referrerPolicy} />;
}

export interface ImageViewerProps {
  src: string;
  /** The alt text, and the figure's name. */
  label: string;
  /** The natural size when the owner already knows it (it skips the probe). */
  size?: Size | null;
  /** `contain` (the default): fitted to the column; `none`: drawn at its own size. */
  fit?: "contain" | "none";
  /** Classes of the `<img>` (a checkerboard behind). */
  imgClass?: string;
  /** The image could not be decoded. */
  onBroken?: () => void;
  /** The owner's name (useKept.ts): the zoom and pan are kept under it (ZoomFigure.tsx). */
  keep?: string;
}

/** An image in a document: fitted, toolbar on hover and focus, maximise. */
export function ImageViewer(props: ImageViewerProps) {
  const size = useImageSize(() => props.src, () => props.size, () => props.onBroken?.());
  return (
    <Show when={size()}>
      {(s) => (
        <ZoomFigure
          label={props.label}
          size={s()}
          draw={() => drawImage(props.src, props.label, s(), props.imgClass)}
          height={(width) => {
            const scale = props.fit === "none" ? 1 : Math.min(1, width / s().w);
            return Math.max(48, Math.min(s().h * scale, window.innerHeight * 0.7));
          }}
          attrs={{ "data-image-viewer": "" }}
          keep={props.keep}
        />
      )}
    </Show>
  );
}

/** An image inside a dialog that is already open: zoom, pan and fit, the toolbar always shown, no maximise. `keep`: as ImageViewer's. */
export function ImageInDialog(props: { src: string; label: string; keep?: string }) {
  const size = useImageSize(() => props.src);
  return (
    <Show when={size()} fallback={<p class="m-0 p-4 text-sm text-muted">{diagramWords.t("viewer.loading")}</p>}>
      {(s) => (
        <ZoomFigure
          label={props.label}
          size={s()}
          draw={() => drawImage(props.src, props.label, s(), undefined)}
          height={() => window.innerHeight * 0.7}
          maximise={false}
          alwaysBar
          attrs={{ "data-image-viewer": "dialog" }}
          keep={props.keep}
        />
      )}
    </Show>
  );
}

const LIGHTBOX = "m-0 block-full inline-full max-block-none max-inline-none border-0 bg-surface p-0 text-inherit backdrop:bg-backdrop";

/** A modal `<dialog>` filling the window with the image, zoomable (the plain wheel zooms); Escape or Close calls `onClose`. `referrerPolicy` is the small picture's, kept for the probe and the `<img>`. */
export function ImageLightbox(props: { src: string; label: string; onClose: () => void; referrerPolicy?: HTMLReferrerPolicy }) {
  const size = useImageSize(() => props.src, undefined, () => { props.onClose(); }, () => props.referrerPolicy);
  let api: PaneApi | undefined;
  return (
    <Show when={size()}>
      {(s) => (
        <Portal>
          <dialog
            class={LIGHTBOX}
            aria-label={props.label}
            data-image-lightbox=""
            ref={(el) => { queueMicrotask(() => { if (el.isConnected && !el.open) el.showModal(); }); }}
            onCancel={(e) => { e.preventDefault(); props.onClose(); }}
            onKeyDown={(e) => { if (e.key !== "Escape" && onKey(e, api, null)) e.preventDefault(); }}
          >
            <div class="relative block-full inline-full" tabindex="-1">
              <Pane draw={() => drawImage(props.src, props.label, s(), undefined, props.referrerPolicy)} size={s()} height={() => null} cap={4} plainWheel gestures api={(a) => { api = a; }} class="block-full inline-full" />
              <Bar api={() => api}>
                <IconButton size="small" icon="minimize-2" label={diagramWords.t("viewer.actual")} onPress={() => api?.actual()} />
                <IconButton size="small" icon="x" label={diagramWords.t("viewer.close")} onPress={props.onClose} />
              </Bar>
            </div>
          </dialog>
        </Portal>
      )}
    </Show>
  );
}
