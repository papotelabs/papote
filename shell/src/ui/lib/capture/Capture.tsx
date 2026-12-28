// `ui-capture` as the library draws it (wiki: Screenshot plugin, "3. ui-capture"): when `open`
// turns true, the window is captured first (the veil says so meanwhile, and is left out of the
// picture), then the veil shows the picture for the person to select an area, then the sketch
// modal opens on it, and Copy puts a PNG on the clipboard. Where the picture comes from (the window
// rebuilt from the page, or the desktop app's screen) is `acquire`'s (capture/route.ts); the
// window by default. The picture stays in this component's memory and goes with it. One capture
// in the window at a time.

import { Match, Switch, createSignal, on, createEffect, onCleanup } from "solid-js";
import type { CaptureErrorCode } from "@papote/plugin";
import { cut, captureWindow } from "../../../capture/domCapture";
import type { Acquired } from "../../../capture/route";
import { copyImage, toPng } from "../../../capture/clipboard";
import { captureText } from "../../../capture/strings";
import { CaptureVeil } from "./CaptureVeil";
import { SketchModal } from "./SketchModal";

export interface CaptureProps {
  open: boolean;
  /** Why it may not open now (no grant, no recent input), or null; asked each time `open` turns true. */
  refuse: () => { code: CaptureErrorCode; message: string } | null;
  onDone: () => void;
  onCancel: (reason: "escape" | "button") => void;
  /** `clipboard-failed` keeps the modal open; the other codes have closed it. */
  onError: (code: CaptureErrorCode, message: string) => void;
  /**
   * Takes the picture; calls `reveal` once the veil may be drawn (never before a screen is
   * captured, or the veil would be in it). Throws with a sentence. The window by default.
   */
  acquire?: (reveal: (whole: Acquired["whole"]) => void) => Promise<Acquired>;
}

/** The window, rebuilt from the page, a frame after the veil is drawn so the clone skips it. */
export async function acquireWindow(reveal: (whole: Acquired["whole"]) => void): Promise<Acquired> {
  reveal("window");
  return { ...(await windowPicture()), whole: "window", note: null };
}

/** The window's picture and its density, a frame after the veil is drawn so the clone skips it. */
export async function windowPicture(): Promise<{ picture: HTMLCanvasElement; density: number }> {
  await new Promise((resolve) => requestAnimationFrame(resolve));
  const picture = await captureWindow();
  return { picture, density: picture.width / Math.max(1, window.innerWidth) };
}

type Whole = Acquired["whole"];

type Stage =
  | { kind: "idle" }
  /** Asking the desktop app for the screen: nothing is drawn, so nothing of ours is in it. */
  | { kind: "waiting" }
  | { kind: "capturing"; whole: Whole }
  | { kind: "selecting"; picture: HTMLCanvasElement; density: number; whole: Whole; note: string | null }
  | { kind: "sketching"; picture: HTMLCanvasElement; density: number };

/** The painted sketch as a PNG on the clipboard. */
async function copyPng(painted: HTMLCanvasElement): Promise<void> {
  await copyImage(await toPng(painted));
}

/** Whether a capture runs anywhere in the window: a second one is refused. */
let running = false;

export function Capture(props: CaptureProps) {
  const [stage, setStage] = createSignal<Stage>({ kind: "idle" });
  // Each capture's number: a picture that arrives after its capture ended is dropped.
  let attempt = 0;
  let mine = false;

  const end = () => {
    attempt += 1;
    if (mine) running = false;
    mine = false;
    setStage({ kind: "idle" });
  };

  const start = async () => {
    const refusal = props.refuse();
    if (refusal !== null) {
      props.onError(refusal.code, refusal.message);
      return;
    }
    if (running) {
      props.onError("capture-failed", captureText("error.busy"));
      return;
    }
    running = true;
    mine = true;
    const me = ++attempt;
    setStage({ kind: "waiting" });
    // What the veil said it was taking, for the error's words.
    const seen: { whole: Whole } = { whole: "window" };
    try {
      const reveal = (w: Whole) => {
        seen.whole = w;
        if (me === attempt) setStage({ kind: "capturing", whole: w });
      };
      const got = await (props.acquire ?? acquireWindow)(reveal);
      if (me !== attempt) return;
      setStage({ kind: "selecting", picture: got.picture, density: got.density, whole: got.whole, note: got.note });
    } catch (error) {
      if (me !== attempt) return;
      end();
      const reason = error instanceof Error ? error.message : String(error);
      props.onError("capture-failed", captureText(seen.whole === "screen" ? "error.captureScreen" : "error.capture", { reason }));
    }
  };

  // `open` turning true starts one; true again while one runs does nothing; false (the view closed
  // it) ends the one running, without an event.
  createEffect(on(() => props.open, (open, was) => {
    if (open && was !== true && stage().kind === "idle") void start();
    else if (!open && was === true && stage().kind !== "idle") end();
  }));
  onCleanup(end);

  const cancel = (reason: "escape" | "button") => {
    end();
    props.onCancel(reason);
  };

  return (
    <Switch>
      <Match when={(() => { const s = stage(); return s.kind === "capturing" ? s : null; })()}>
        {(s) => <CaptureVeil picture={null} whole={s().whole} note={null} onSelect={() => undefined} onCancel={() => { cancel("escape"); }} />}
      </Match>
      <Match when={(() => { const s = stage(); return s.kind === "selecting" ? s : null; })()}>
        {(s) => (
          <CaptureVeil
            picture={s().picture}
            whole={s().whole}
            note={s().note}
            onSelect={(area) => { setStage({ kind: "sketching", picture: cut(s().picture, area), density: s().density }); }}
            onCancel={() => { cancel("escape"); }}
          />
        )}
      </Match>
      <Match when={(() => { const s = stage(); return s.kind === "sketching" ? s : null; })()}>
        {(s) => (
          <SketchModal
            picture={s().picture}
            density={s().density}
            copy={copyPng}
            onCopyFailed={(message) => { props.onError("clipboard-failed", message); }}
            onDone={() => { end(); props.onDone(); }}
            onCancel={cancel}
          />
        )}
      </Match>
    </Switch>
  );
}
