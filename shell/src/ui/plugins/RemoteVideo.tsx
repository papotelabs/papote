// `ui-video` of a view (packages/plugin/src/video.ts): a short clip drawn inline as a `<video>`,
// looping and muted like a GIF by default. As `ui-image`, the shell fetches the bytes itself through
// the view's own plugin's handler `source` with `args` (`rt.callBackend`), again when `rev` changes,
// checks them (plugins/videoData.ts) and draws a `data:` URL. It does not start by itself when the
// person prefers reduced motion. A short line in its place while it comes or when it cannot be
// shown (the view gets `error`); `load` carries the natural size of each clip fetched.

import { VIDEO_MAX_HEIGHT, videoPropsProblem } from "@papote/plugin";
import { Match, Show, Switch, batch, createEffect, createMemo, createSignal, on, onCleanup } from "solid-js";
import { textOf } from "../../plugins/components";
import { callError } from "../../plugins/runtimeErrors";
import { videoUrlOf } from "../../plugins/videoData";
import { bind, type Part } from "./remoteCtx";
import { VIDEO_BOX, VIDEO_NOTE, vt } from "./videoLook";

type Failure = { code: string; message: string };

/** Marks a request key that is a props problem rather than a fetch. */
const PROBLEM = "!";

/** A flag that is on unless it is `false` (or "false"). */
const on_ = (value: unknown): boolean => value !== false && value !== "false";

/** `maxHeight` in CSS pixels, within its bounds. */
export function heightOf(value: unknown): number {
  if (typeof value !== "number" || !Number.isFinite(value)) return VIDEO_MAX_HEIGHT.default;
  return Math.min(VIDEO_MAX_HEIGHT.max, Math.max(VIDEO_MAX_HEIGHT.min, Math.round(value)));
}

const reducedMotion = (): boolean => typeof window.matchMedia === "function" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;

export const RemoteVideo: Part = (props) => {
  const id = () => props.node.id;
  const emit = (name: string, payload: unknown) => { props.ctx.rt.event(id(), name, payload); };
  const label = () => textOf(props.node.props.label);

  const request = createMemo(() => {
    const p = props.node.props;
    const problem = videoPropsProblem(p);
    if (problem !== null) return PROBLEM + problem;
    return JSON.stringify([p.source, p.args ?? {}, p.rev ?? null]);
  });

  const [url, setUrl] = createSignal<string | null>(null);
  const [failure, setFailure] = createSignal<Failure | null>(null);
  const [ready, setReady] = createSignal(false);
  const phase = () => {
    if (failure()) return "failed";
    return ready() ? "ready" : "loading";
  };

  const fail = (code: string, message: string) => {
    batch(() => { setUrl(null); setReady(false); setFailure({ code, message }); });
    emit("error", { code, message });
  };

  createEffect(on(request, (key) => {
    if (key.startsWith(PROBLEM)) {
      fail("bad-props", key.slice(PROBLEM.length));
      return;
    }
    const [source, args] = JSON.parse(key) as [string, Record<string, unknown>, unknown];
    batch(() => { setFailure(null); setUrl(null); setReady(false); });
    let live = true;
    onCleanup(() => { live = false; });
    props.ctx.rt.callBackend(source, args).then(
      (answer) => {
        if (!live) return;
        const video = videoUrlOf(answer);
        if (video.ok) setUrl(video.url);
        else fail(video.code, video.message);
      },
      (error: unknown) => {
        if (!live) return;
        const f = callError(error);
        fail(String(f.code), f.message);
      },
    );
  }));

  /** The flags as properties: a `<video>` reads them as such (`muted` has no live attribute). */
  const setup = (video: HTMLVideoElement) => {
    const p = props.node.props;
    video.loop = on_(p.loop);
    video.muted = on_(p.muted);
    video.controls = on_(p.controls);
    video.autoplay = on_(p.autoplay) && !reducedMotion();
  };

  return (
    <div
      ref={(el) => { bind(el, id(), props.ctx); }}
      class={VIDEO_BOX}
      data-node={id()}
      data-phase={phase()}
    >
      <Switch>
        <Match when={failure()}>
          {(f) => <p class={VIDEO_NOTE} role="note">{vt("failed", { label: label() || "The video", message: f().message })}</p>}
        </Match>
        <Match when={!failure()}>
          <Show when={!ready()}>
            <output class={VIDEO_NOTE}>{vt("loading")}</output>
          </Show>
          <Show when={url()}>
            {(src) => (
              <video
                ref={(v) => { setup(v); }}
                class="block max-w-full rounded-sm"
                style={{ "max-height": `${heightOf(props.node.props.maxHeight)}px` }}
                src={src()}
                aria-label={label()}
                playsinline
                preload="auto"
                hidden={!ready()}
                onLoadedData={(e) => {
                  setReady(true);
                  emit("load", { width: e.currentTarget.videoWidth, height: e.currentTarget.videoHeight });
                }}
                onError={() => { fail("decode", "The video could not be decoded."); }}
              />
            )}
          </Show>
        </Match>
      </Switch>
    </div>
  );
};
