// `ui-image` of a view (packages/plugin/src/image.ts): a raster image or an SVG that the shell
// fetches itself through the view's own plugin's handler `source` with `args` (`rt.callBackend`,
// the relay a view's `call` and `ui-diff`'s sides use, so only its own plugin is reached), again
// when `rev` changes. No bytes cross the worker. The answer is checked (plugins/imageData.ts) and
// drawn only as `<img src="data:…">`: an SVG is never inlined, so its scripts never run. A quiet
// line while it comes; a short one in its place when it cannot be shown, and the view gets `error`;
// `load` carries the natural size of each image fetched. A view that listens to `click`, `drag`,
// `dragend` or `wheel` gets the pointer on the image, in its own pixels (imagePointer.ts).

import { imagePropsProblem } from "@papote/plugin";
import { Match, Show, Switch, batch, createEffect, createMemo, createSignal, on, onCleanup, untrack } from "solid-js";
import { textOf } from "../../plugins/components";
import { imageUrlOf } from "../../plugins/imageData";
import { callError } from "../../plugins/runtimeErrors";
import { ImageViewer } from "../lib/diagrams/ImageViewer";
import { CHECKER, IMAGE_BOX, IMAGE_NOTE, imgClass, imt, stageClass } from "./imageLook";
import { ImagePointer, wirePointer } from "./imagePointer";
import { bind, keepOf, type Part } from "./remoteCtx";

type Failure = { code: string; message: string };
type Size = { width: number; height: number };

/** Marks a request key that is a props problem rather than a fetch. */
const PROBLEM = "!";

export const RemoteImage: Part = (props) => {
  const id = () => props.node.id;
  const emit = (name: string, payload: unknown) => { props.ctx.rt.event(id(), name, payload); };
  const label = () => textOf(props.node.props.label);
  const fit = () => (props.node.props.fit === "none" ? "none" : "contain");
  const backdrop = () => (props.node.props.backdrop === "checker" ? "checker" : "plain");

  // What to fetch, as one string: the handler, its args and `rev`, or why the props cannot. A view
  // that sets the same props again (or changes the label) fetches nothing new.
  const request = createMemo(() => {
    const p = props.node.props;
    const problem = imagePropsProblem(p);
    if (problem !== null) return PROBLEM + problem;
    return JSON.stringify([p.source, p.args ?? {}, p.rev ?? null]);
  });

  const [url, setUrl] = createSignal<string | null>(null);
  const [drawn, setDrawn] = createSignal(false);
  const [failure, setFailure] = createSignal<Failure | null>(null);
  const phase = () => {
    if (failure()) return "failed";
    return drawn() ? "ready" : "loading";
  };
  /** The handler and args the image shown came from: a new `rev` of them keeps it until the next one comes. */
  let shownPlace: string | null = null;
  let size: Size | null = null;

  const fail = (code: string, message: string) => {
    batch(() => {
      setUrl(null);
      setDrawn(false);
      setFailure({ code, message });
    });
    shownPlace = null;
    emit("error", { code, message });
  };

  createEffect(on(request, (key) => {
    if (key.startsWith(PROBLEM)) {
      fail("bad-props", key.slice(PROBLEM.length));
      return;
    }
    const [source, args] = JSON.parse(key) as [string, Record<string, unknown>, unknown];
    const place = JSON.stringify([source, args]);
    setFailure(null);
    if (place !== shownPlace) {
      batch(() => { setUrl(null); setDrawn(false); });
      shownPlace = place;
    }
    let live = true;
    onCleanup(() => { live = false; });
    props.ctx.rt.callBackend(source, args).then(
      (answer) => {
        if (!live) return;
        const image = imageUrlOf(answer);
        if (!image.ok) fail(image.code, image.message);
        // The same bytes again: the <img> does not load again, so the view is told here.
        else if (image.url === untrack(url) && untrack(drawn) && size) emit("load", size);
        else setUrl(image.url);
      },
      (error: unknown) => {
        if (!live) return;
        const f = callError(error);
        fail(String(f.code), f.message);
      },
    );
  }));

  // With `zoom`, once the image is drawn (so its size is known) the viewer shows it, and the plain
  // stage keeps only the <img> that loads it.
  const zoomed = () => props.node.props.zoom === true && drawn();
  const loaded = (img: HTMLImageElement) => {
    size = { width: img.naturalWidth, height: img.naturalHeight };
    setDrawn(true);
    emit("load", size);
  };

  // The pointer on the image, for a view that listens to it (a map): points in its own pixels.
  const [dragging, setDragging] = createSignal(false);
  let shown: HTMLImageElement | undefined;
  const pointer = new ImagePointer(
    { listens: (name) => props.node.events.includes(name), emit },
    () => (shown && size ? { box: shown.getBoundingClientRect(), natural: size } : null),
  );
  const pointerLook = () => {
    if (pointer.draggable()) return "drag";
    return pointer.active() ? "click" : undefined;
  };
  const wire = (img: HTMLImageElement) => {
    shown = img;
    // The <img> goes with its URL (other args, a failure): unhooking drops the press and sets
    // `dragging` back, so the image that comes next does not start with the grabbing cursor.
    onCleanup(wirePointer(img, pointer, setDragging));
  };

  return (
    <div
      ref={(el) => { bind(el, id(), props.ctx); }}
      class={IMAGE_BOX}
      data-node={id()}
      data-fit={fit()}
      data-backdrop={backdrop()}
      data-phase={phase()}
    >
      <Switch>
        <Match when={failure()}>
          {(f) => <p class={IMAGE_NOTE} role="note">{imt("failed", { label: label() || "The image", message: f().message })}</p>}
        </Match>
        <Match when={!failure()}>
          <Show when={!drawn()}>
            <output class={IMAGE_NOTE}>{imt("loading")}</output>
          </Show>
          <Show when={url()}>
            {(src) => (
              <>
              <Show when={zoomed()}>
                <ImageViewer
                  src={src()}
                  label={label()}
                  size={size && size.width > 0 && size.height > 0 ? { w: size.width, h: size.height } : null}
                  fit={fit()}
                  imgClass={backdrop() === "checker" ? CHECKER : undefined}
                  onBroken={() => { fail("decode", "The image could not be decoded."); }}
                  keep={keepOf(props.node)}
                />
              </Show>
              <div
                class={stageClass(fit(), backdrop())}
                hidden={!drawn() || zoomed()}
                // At its own size it may scroll: the keyboard reaches it, and it is named.
                tabIndex={fit() === "none" ? 0 : undefined}
                role={fit() === "none" ? "group" : undefined}
                aria-label={fit() === "none" ? label() : undefined}
              >
                <img
                  ref={wire}
                  class={imgClass(fit())}
                  src={src()}
                  alt={label()}
                  draggable={false}
                  data-pointer={pointerLook()}
                  data-dragging={dragging() ? "true" : undefined}
                  onLoad={(e) => { loaded(e.currentTarget); }}
                  onError={() => { fail("decode", "The image could not be decoded."); }}
                />
              </div>
              </>
            )}
          </Show>
        </Match>
      </Switch>
    </div>
  );
};
