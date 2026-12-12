// Whether a checked frame's page came (frameElement.ts made the iframe): a frame the window's
// content security policy refuses, or whose page never answers, would stay a blank box. Either
// draws the refusal line in the frame's place, with why:
//
// - a `securitypolicyviolation` of `frame-src` on the document whose blocked address has the
//   frame's origin: the frame is hidden for good;
// - no `load` within `FRAME_LOAD_TIMEOUT_S` of the frame coming in sight (it is `loading="lazy"`,
//   so it asks for nothing before): the frame is hidden but kept, and a page that loads late is
//   shown again in place of the line.
//
// The listeners and the timer end at `load`, at the policy's refusal and at the stop.

import { frameRefusal } from "./frameElement";

/** How long a frame in sight may take to load before the line says it did not, in seconds (chosen). */
export const FRAME_LOAD_TIMEOUT_S = 5;

/** Why a frame's page did not come. */
export type FrameFailure = "csp" | "timeout";

/** The line's reason, after "This frame was not shown." */
export function frameFailureMessage(failure: FrameFailure, origin: string): string {
  return failure === "csp"
    ? `Blocked by the content security policy (frame-src): ${origin}`
    : `${origin} did not load within ${String(FRAME_LOAD_TIMEOUT_S)} s.`;
}

/** What the watch takes from the browser, so tests drive it with fakes. */
export interface FrameWatchDeps {
  later: (fn: () => void, ms: number) => unknown;
  cancel: (handle: unknown) => void;
  /** Calls `fn` once, when `el` first comes in the window's sight; returns the stop. */
  whenInSight: (el: Element, fn: () => void) => () => void;
}

const browserDeps: FrameWatchDeps = {
  later: (fn, ms) => setTimeout(fn, ms),
  cancel: (handle) => { clearTimeout(handle as ReturnType<typeof setTimeout>); },
  // Without IntersectionObserver (tests), the frame counts as in sight at once.
  whenInSight: (el, fn) => {
    if (typeof IntersectionObserver !== "function") {
      fn();
      return () => undefined;
    }
    const observer = new IntersectionObserver((entries) => {
      if (!entries.some((entry) => entry.isIntersecting)) return;
      observer.disconnect();
      fn();
    });
    observer.observe(el);
    return () => { observer.disconnect(); };
  },
};

/** The origin of an address, or the text itself when it is not one (a bare scheme, "inline"). */
function originOf(address: string): string {
  try {
    return new URL(address).origin;
  } catch {
    return address;
  }
}

/**
 * Whether `event` (a `securitypolicyviolation`) says the window's `frame-src` refused a page of
 * `origin`. A blocked address of another site is cut to its origin by the browser; an older one
 * writes the whole directive in `violatedDirective`.
 */
export function blocksFrame(event: Event, origin: string): boolean {
  const e = event as Partial<Pick<SecurityPolicyViolationEvent, "effectiveDirective" | "violatedDirective" | "blockedURI">>;
  const names = (directive: unknown) => typeof directive === "string" && directive.trim().split(/\s+/)[0] === "frame-src";
  if (!names(e.effectiveDirective) && !names(e.violatedDirective)) return false;
  return typeof e.blockedURI === "string" && originOf(e.blockedURI) === origin;
}

export interface FrameWatchOptions {
  /** Told once nothing is left to wait for: the page loaded, or the policy refused it. */
  onSettled?: () => void;
  deps?: FrameWatchDeps;
}

/**
 * Watches `frame`, an iframe of `origin` not yet in the document, until its page loads, and draws
 * the refusal line in its place when it does not (above). Returns the stop, to call when the frame
 * goes: it ends the listeners and the timer and puts the frame back in place of the line.
 */
export function watchFrame(frame: HTMLIFrameElement, origin: string, options: FrameWatchOptions = {}): () => void {
  const deps = options.deps ?? browserDeps;
  const doc = frame.ownerDocument;
  let line: HTMLElement | null = null;
  let timer: unknown = null;
  let listening = true;
  let stopSight: () => void = () => undefined;

  const unlisten = () => {
    if (!listening) return;
    listening = false;
    stopSight();
    if (timer !== null) deps.cancel(timer);
    timer = null;
    doc.removeEventListener("securitypolicyviolation", onViolation);
    frame.removeEventListener("load", onLoad);
  };
  const fail = (failure: FrameFailure) => {
    line?.remove();
    line = frameRefusal(frameFailureMessage(failure, origin), doc);
    line.dataset.frameFailed = failure;
    // Hidden by its own style: a page view's shadow root has none of the shell's sheets.
    frame.style.display = "none";
    frame.before(line);
  };
  function onViolation(event: Event): void {
    if (!blocksFrame(event, origin)) return;
    unlisten();
    fail("csp");
    options.onSettled?.();
  }
  function onLoad(): void {
    unlisten();
    if (line) {
      line.remove();
      line = null;
      frame.style.display = "";
    }
    options.onSettled?.();
  }
  // Still listening for `load` afterwards: a slow page takes the line's place when it comes.
  const onTimeout = () => {
    timer = null;
    fail("timeout");
  };

  doc.addEventListener("securitypolicyviolation", onViolation);
  frame.addEventListener("load", onLoad);
  stopSight = deps.whenInSight(frame, () => {
    if (listening && timer === null && line === null) timer = deps.later(onTimeout, FRAME_LOAD_TIMEOUT_S * 1000);
  });

  return () => {
    unlisten();
    if (!line) return;
    line.remove();
    line = null;
    frame.style.display = "";
  };
}
