// Where `ui-capture`'s picture comes from (wiki: Screenshot plugin, "3. ui-capture" and "4. Host
// capabilities in the app"):
//
// - `held`: a picture the desktop app took on a system-wide key press, named by the `handle` the
//   plugin's view gave back; the shell checks it was given to that plugin.
// - `screen`: in the desktop app, with `source` `auto` and the grant `capture.screen`: the screen
//   under the mouse, captured now. On `unsupported` (macOS, Linux) the window instead, with a line
//   saying so (decision 3).
// - `window`: Papote's window rebuilt from the page: in a browser, with `source: "window"`, or
//   when the grant holds no `capture.screen`.
//
// The steps are given (the bridge, the window capture, the decoder), so the choices are tested
// without Tauri or a page.

import type { CaptureInfo } from "@bindings/CaptureInfo";
import { SCREEN_ROUTE_NEEDS, WINDOW_ROUTE_NEEDS } from "./grant";
import { ScreenUnsupported, captureScreen, takeCapture, type ScreenPicture, type TauriBridge } from "./screen";
import { captureText } from "./strings";

export type CaptureRoute = "held" | "screen" | "window";

export interface RouteAsk {
  /** `ui-capture`'s `handle`, as the view set it. */
  handle: unknown;
  /** `ui-capture`'s `source`. */
  source: unknown;
  /** Whether the shell runs in the desktop app. */
  desktop: boolean;
  /** The plugin's granted capabilities. */
  host: readonly string[] | undefined;
}

export function captureRoute(ask: RouteAsk): CaptureRoute {
  if (typeof ask.handle === "string" && ask.handle !== "") return "held";
  if (ask.source === "window" || !ask.desktop || ask.host?.includes("capture.screen") !== true) return "window";
  return "screen";
}

/** What the grant must hold for a route. */
export function routeNeeds(route: CaptureRoute): readonly string[] {
  return route === "window" ? WINDOW_ROUTE_NEEDS : SCREEN_ROUTE_NEEDS;
}

/** A picture for the veil. */
export interface Acquired {
  picture: HTMLCanvasElement;
  /** The picture's pixels per CSS pixel of what it shows. */
  density: number;
  /** What Enter takes, as the veil's hint says it. */
  whole: "screen" | "window";
  /** A line for the veil (the window was taken on a system whose screen cannot be), or null. */
  note: string | null;
}

export interface RouteSteps {
  bridge: () => Promise<TauriBridge>;
  /** The window, rebuilt from the page. */
  window: () => Promise<{ picture: HTMLCanvasElement; density: number }>;
  decode: (png: Blob, scale: number) => Promise<ScreenPicture>;
  /** The held capture the handle names, if it was given to this view's plugin; once. */
  claim: (handle: string) => CaptureInfo | null;
}

/**
 * The picture by `route`. `reveal` is called once the veil may be drawn: at once for a held
 * picture or the window (the window's capture leaves the veil out), but only after the app took
 * the screen, so the veil is never in a screen's picture. Throws with a sentence when it fails.
 */
export async function acquire(
  route: CaptureRoute,
  handle: unknown,
  steps: RouteSteps,
  reveal: (whole: Acquired["whole"]) => void,
): Promise<Acquired> {
  if (route === "window") {
    reveal("window");
    return { ...(await steps.window()), whole: "window", note: null };
  }
  let info: CaptureInfo;
  if (route === "held") {
    const held = typeof handle === "string" ? steps.claim(handle) : null;
    if (held === null) throw new Error(captureText("error.gone"));
    info = held;
    reveal("screen");
  } else {
    try {
      info = await captureScreen(await steps.bridge());
    } catch (error) {
      if (!(error instanceof ScreenUnsupported)) throw error;
      reveal("window");
      return { ...(await steps.window()), whole: "window", note: captureText("veil.windowOnly") };
    }
    reveal("screen");
  }
  const png = await takeCapture(await steps.bridge(), info.handle);
  return { ...(await steps.decode(png, info.scale)), whole: "screen", note: null };
}
