// Whether a view's `ui-capture` may open (wiki: Screenshot plugin, "3. ui-capture", 6 and 7): the
// plugin's grant must hold what the route needs (`capture.window` for the window, `capture.screen`
// for the desktop app's screen, `clipboard.write` for both; `PluginView.host`, the grant as
// recorded when it was added), and the person must have pressed or typed something just before
// (the desktop app's system-wide key counts: `noteInput`), so a plugin cannot read the screen
// silently, whatever its code does. Pure; the page's inputs are watched by `watchInputs`.

import type { CaptureErrorCode } from "@papote/plugin";

/** How recent the person's input must be, in milliseconds ("about a second before"). */
export const GESTURE_MS = 1000;

/** What the browser route needs of the grant. */
export const WINDOW_ROUTE_NEEDS = ["capture.window", "clipboard.write"] as const;

/** What the desktop route needs: the screen, a key press's picture included. */
export const SCREEN_ROUTE_NEEDS = ["capture.screen", "clipboard.write"] as const;

export interface CaptureRefusal {
  code: Extract<CaptureErrorCode, "no-permission" | "no-gesture">;
  /** Which capability is missing, for `no-permission`. */
  missing?: string;
}

/**
 * Why a capture may not open, or null when it may. `host`: the plugin's granted capabilities
 * (none when the plugin is not found). `lastInput`: when the person last pressed or typed, on the
 * clock of `now` (`performance.now()`), null when never.
 */
export function captureRefusal(
  host: readonly string[] | undefined,
  lastInput: number | null,
  now: number,
  needs: readonly string[] = WINDOW_ROUTE_NEEDS,
): CaptureRefusal | null {
  for (const need of needs) {
    if (!host?.includes(need)) return { code: "no-permission", missing: need };
  }
  if (lastInput === null || now - lastInput > GESTURE_MS || now < lastInput) return { code: "no-gesture" };
  return null;
}

/** The root of a plugin's view in the page (RemoteView.tsx, PageView.tsx). */
export const VIEW_ROOT = "[data-view]";

/** The desktop app's system-wide key, which no view hears. */
let last: number | null = null;
/** When the person last pressed or typed inside each view's root. */
let inViews = new WeakMap<Element, number>();
let watching = false;

/**
 * Starts noting the person's inputs: a press or a key, made by the person (`isTrusted`), never by
 * a script, and inside a view (`VIEW_ROOT`): a press elsewhere in the window is not an input of the
 * view that asks to capture, as viewActs.ts counts only the presses that reach the view. Once per
 * page; seen in the capture phase, before any handler can stop it.
 */
export function watchInputs(target: Pick<Document, "addEventListener"> = document, clock: () => number = () => performance.now()): void {
  if (watching) return;
  watching = true;
  const note = (e: Event) => {
    if (!e.isTrusted) return;
    const where = e.target;
    const view = typeof Element !== "undefined" && where instanceof Element ? where.closest(VIEW_ROOT) : null;
    if (view !== null) inViews.set(view, clock());
  };
  target.addEventListener("pointerdown", note, true);
  target.addEventListener("keydown", note, true);
}

/**
 * Notes an input the page did not see: the desktop app's system-wide key, which Windows takes
 * from every program, Papote included. Only the shell calls it, on the app's `global-key` event.
 */
export function noteInput(clock: () => number = () => performance.now()): void {
  last = clock();
}

/** When the shell last ran a plugin's command for the person (the palette, a shortcut, a menu), by plugin id. */
let byCommand = new Map<string, number>();

/**
 * Notes that the shell ran `plugin`'s command for the person's own press, which no view of the
 * plugin heard (the palette's row, a shortcut pressed elsewhere): it counts as an input of that
 * plugin's views, of no other's. Only the shell calls it, when it runs a command (state/shellMenu.ts)
 * after a press its recorder saw (api/trustedInput.ts).
 */
export function noteCommandInput(plugin: string, clock: () => number = () => performance.now()): void {
  byCommand.set(plugin, clock());
}

/** The latest of the times given, null when none. */
function latest(...times: (number | null | undefined)[]): number | null {
  let out: number | null = null;
  for (const t of times) if (typeof t === "number" && (out === null || t > out)) out = t;
  return out;
}

/**
 * When the person last pressed or typed inside `view` (`performance.now()`), ran a command of its
 * plugin (`noteCommandInput`, by the view's `data-plugin`), or pressed the system-wide key; null
 * when never. Without a view, only the key counts.
 */
export function lastInput(view: Element | null = null): number | null {
  if (view === null) return last;
  const plugin = view.getAttribute("data-plugin");
  return latest(last, inViews.get(view), plugin === null ? undefined : byCommand.get(plugin));
}

/** Forgets what was watched (tests). */
export function resetInputs(): void {
  last = null;
  inViews = new WeakMap();
  byCommand = new Map();
  watching = false;
}
