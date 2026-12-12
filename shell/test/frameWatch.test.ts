// @vitest-environment jsdom
// A granted frame whose page does not come (ui/plugins/frameWatch.ts): the window's policy
// refusing its origin, or no `load` within FRAME_LOAD_TIMEOUT_S of it coming in sight, draws the
// refusal line in its place; `load` and the stop end the listeners and the timer.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { planFrame } from "../src/plugins/frameOrigin";
import { frameElement } from "../src/ui/plugins/frameElement";
import { FRAME_LOAD_TIMEOUT_S, blocksFrame, watchFrame, type FrameWatchDeps } from "../src/ui/plugins/frameWatch";

const ORIGIN = "https://grafana.example.com";
const TIMEOUT_MS = FRAME_LOAD_TIMEOUT_S * 1000;

/** A `securitypolicyviolation` as the browser fires it at the document (jsdom has no such event class). */
function violation(over: Partial<Record<"effectiveDirective" | "violatedDirective" | "blockedURI", unknown>> = {}): Event {
  return Object.assign(new Event("securitypolicyviolation", { bubbles: true }), {
    effectiveDirective: "frame-src", violatedDirective: "frame-src", blockedURI: ORIGIN, ...over,
  });
}

/** A granted frame in a box of the document, watched. */
function watched(options: { deps?: FrameWatchDeps; onSettled?: () => void } = {}) {
  const plan = planFrame({ src: `${ORIGIN}/d/1`, title: "Dashboard" }, { power: false, embed: [ORIGIN], frames: {} }, "http://tauri.localhost");
  if (!plan.ok) throw new Error(plan.message);
  const frame = frameElement(plan) as HTMLIFrameElement;
  const stop = watchFrame(frame, plan.origin, options);
  const box = document.createElement("div");
  document.body.append(box);
  box.append(frame);
  const line = () => box.querySelector<HTMLElement>("[data-frame-refused]");
  return { box, frame, stop, line };
}

beforeEach(() => { vi.useFakeTimers(); });
afterEach(() => { vi.useRealTimers(); document.body.innerHTML = ""; });

describe("blocksFrame", () => {
  it("takes a frame-src violation whose blocked address has the frame's origin", () => {
    expect(blocksFrame(violation(), ORIGIN)).toBe(true);
    expect(blocksFrame(violation({ blockedURI: `${ORIGIN}/d/1?x=1` }), ORIGIN)).toBe(true);
    expect(blocksFrame(violation({ effectiveDirective: undefined, violatedDirective: "frame-src 'self'" }), ORIGIN)).toBe(true);
    expect(blocksFrame(violation({ effectiveDirective: "frame-src", violatedDirective: undefined }), ORIGIN)).toBe(true);
  });

  it("refuses another directive, another origin, or an event that is not a violation", () => {
    expect(blocksFrame(violation({ effectiveDirective: "img-src", violatedDirective: "img-src" }), ORIGIN)).toBe(false);
    expect(blocksFrame(violation({ effectiveDirective: "frame-src-elem", violatedDirective: "frame-ancestors" }), ORIGIN)).toBe(false);
    expect(blocksFrame(violation({ blockedURI: "https://grafana.example.com.evil.com" }), ORIGIN)).toBe(false);
    expect(blocksFrame(violation({ blockedURI: `${ORIGIN}:8443` }), ORIGIN)).toBe(false);
    expect(blocksFrame(violation({ blockedURI: "inline" }), ORIGIN)).toBe(false);
    expect(blocksFrame(violation({ blockedURI: 42 }), ORIGIN)).toBe(false);
    expect(blocksFrame(new Event("securitypolicyviolation"), ORIGIN)).toBe(false);
  });
});

describe("a frame the content security policy blocks", () => {
  it("is replaced by a line saying so, for a screen reader too", () => {
    const { frame, line } = watched();
    expect(line()).toBeNull();
    document.dispatchEvent(violation());
    expect(line()?.getAttribute("role")).toBe("alert");
    expect(line()?.dataset.frameFailed).toBe("csp");
    expect(line()?.textContent).toBe(`This frame was not shown. Blocked by the content security policy (frame-src): ${ORIGIN}`);
    expect(line()?.nextElementSibling).toBe(frame);
    expect(frame.style.display).toBe("none");
  });

  it("ends the watch: no timer is left, and the load of the browser's error page brings nothing back", () => {
    const onSettled = vi.fn();
    const { frame, line } = watched({ onSettled });
    expect(vi.getTimerCount()).toBe(1);
    document.dispatchEvent(violation());
    expect(vi.getTimerCount()).toBe(0);
    expect(onSettled).toHaveBeenCalledTimes(1);
    frame.dispatchEvent(new Event("load"));
    vi.advanceTimersByTime(TIMEOUT_MS * 2);
    expect(line()?.dataset.frameFailed).toBe("csp");
    expect(frame.style.display).toBe("none");
  });

  it("is left alone by a violation of another frame or another directive", () => {
    const { frame, line } = watched();
    document.dispatchEvent(violation({ blockedURI: "https://other.example.com" }));
    document.dispatchEvent(violation({ effectiveDirective: "img-src", violatedDirective: "img-src" }));
    expect(line()).toBeNull();
    expect(frame.style.display).toBe("");
  });
});

describe("a frame that does not load", () => {
  it("is replaced by a line after the timeout, not before", () => {
    const { frame, line } = watched();
    vi.advanceTimersByTime(TIMEOUT_MS - 1);
    expect(line()).toBeNull();
    vi.advanceTimersByTime(1);
    expect(line()?.getAttribute("role")).toBe("alert");
    expect(line()?.dataset.frameFailed).toBe("timeout");
    expect(line()?.textContent).toBe(`This frame was not shown. ${ORIGIN} did not load within ${String(FRAME_LOAD_TIMEOUT_S)} s.`);
    expect(frame.style.display).toBe("none");
    expect(frame.isConnected).toBe(true);
  });

  it("takes the line's place again when its page loads late", () => {
    const onSettled = vi.fn();
    const { frame, line } = watched({ onSettled });
    vi.advanceTimersByTime(TIMEOUT_MS);
    expect(line()).not.toBeNull();
    expect(onSettled).not.toHaveBeenCalled();
    frame.dispatchEvent(new Event("load"));
    expect(line()).toBeNull();
    expect(frame.style.display).toBe("");
    expect(onSettled).toHaveBeenCalledTimes(1);
  });

  it("says the policy blocked it when that is told after the timeout", () => {
    const { line, box } = watched();
    vi.advanceTimersByTime(TIMEOUT_MS);
    document.dispatchEvent(violation());
    expect(box.querySelectorAll("[data-frame-refused]")).toHaveLength(1);
    expect(line()?.dataset.frameFailed).toBe("csp");
  });

  it("is timed only from when it comes in sight", () => {
    const sight: { seen: (() => void) | null } = { seen: null };
    const stopSight = vi.fn();
    const deps: FrameWatchDeps = {
      later: (fn, ms) => setTimeout(fn, ms),
      cancel: (handle) => { clearTimeout(handle as ReturnType<typeof setTimeout>); },
      whenInSight: (_el, fn) => { sight.seen = fn; return stopSight; },
    };
    const { line, stop } = watched({ deps });
    vi.advanceTimersByTime(TIMEOUT_MS * 3);
    expect(line()).toBeNull();
    sight.seen?.();
    vi.advanceTimersByTime(TIMEOUT_MS - 1);
    expect(line()).toBeNull();
    vi.advanceTimersByTime(1);
    expect(line()?.dataset.frameFailed).toBe("timeout");
    stop();
    expect(stopSight).toHaveBeenCalled();
  });
});

describe("a frame that loads", () => {
  it("clears the timer and stops listening to the document", () => {
    const remove = vi.spyOn(document, "removeEventListener");
    const onSettled = vi.fn();
    const { frame, line } = watched({ onSettled });
    frame.dispatchEvent(new Event("load"));
    expect(vi.getTimerCount()).toBe(0);
    expect(remove).toHaveBeenCalledWith("securitypolicyviolation", expect.any(Function));
    expect(onSettled).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(TIMEOUT_MS * 2);
    document.dispatchEvent(violation());
    expect(line()).toBeNull();
    expect(frame.style.display).toBe("");
    remove.mockRestore();
  });
});

describe("stopping the watch", () => {
  it("clears the timer and the listeners before anything failed", () => {
    const { frame, line, stop } = watched();
    stop();
    expect(vi.getTimerCount()).toBe(0);
    vi.advanceTimersByTime(TIMEOUT_MS * 2);
    document.dispatchEvent(violation());
    expect(line()).toBeNull();
    expect(frame.style.display).toBe("");
    stop();
  });

  it("puts the frame back in place of the line, and listens to nothing more", () => {
    const { frame, line, stop } = watched();
    vi.advanceTimersByTime(TIMEOUT_MS);
    expect(line()).not.toBeNull();
    stop();
    expect(line()).toBeNull();
    expect(frame.style.display).toBe("");
    document.dispatchEvent(violation());
    expect(line()).toBeNull();
  });
});
