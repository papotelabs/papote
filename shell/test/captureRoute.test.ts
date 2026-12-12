// Where `ui-capture`'s picture comes from (wiki: Screenshot plugin, "3. ui-capture", "4. Host
// capabilities in the app", decision 3): the desktop app's screen (`capture_screen`, then the PNG
// by `take_capture`), the fallback to the window on `unsupported`, a key press's held picture by
// its handle, and the window in a browser. `invoke` is faked; the window and the decoder too.

import type { CaptureInfo } from "@bindings/CaptureInfo";
import { describe, expect, it, vi } from "vitest";
import { GESTURE_MS, captureRefusal } from "../src/capture/grant";
import { HELD_MS, createHeldCaptures } from "../src/capture/held";
import { acquire, captureRoute, routeNeeds, type RouteSteps } from "../src/capture/route";
import { captureErrorOf, cappedSize } from "../src/capture/screen";
import { captureText } from "../src/capture/strings";
import type { TauriBridge } from "../src/state/tauriBridge";

const ALL = ["capture.window", "capture.screen", "clipboard.write", "globalKey"];
const INFO: CaptureInfo = { handle: "cap_00000000000000000000000000000001", width: 1920, height: 1080, scale: 1.25 };
const PNG = new Uint8Array([0x89, 0x50, 0x4e, 0x47]).buffer;

describe("the route", () => {
  it("takes the screen in the desktop app, with source auto and the grant capture.screen", () => {
    expect(captureRoute({ handle: undefined, source: undefined, desktop: true, host: ALL })).toBe("screen");
    expect(captureRoute({ handle: undefined, source: "auto", desktop: true, host: ALL })).toBe("screen");
  });

  it("takes the window in a browser, with source window, or without capture.screen", () => {
    expect(captureRoute({ handle: undefined, source: "auto", desktop: false, host: ALL })).toBe("window");
    expect(captureRoute({ handle: undefined, source: "window", desktop: true, host: ALL })).toBe("window");
    expect(captureRoute({ handle: undefined, source: "auto", desktop: true, host: ["capture.window", "clipboard.write"] })).toBe("window");
  });

  it("uses a handle when the view gives one", () => {
    expect(captureRoute({ handle: INFO.handle, source: "auto", desktop: true, host: ALL })).toBe("held");
    expect(captureRoute({ handle: "", source: "auto", desktop: false, host: ALL })).toBe("window");
  });

  it("asks the grant for what the route needs", () => {
    const screenOnly = ["capture.screen", "clipboard.write"];
    expect(captureRefusal(screenOnly, 0, 1, routeNeeds("screen"))).toBeNull();
    expect(captureRefusal(screenOnly, 0, 1, routeNeeds("held"))).toBeNull();
    expect(captureRefusal(["capture.window", "clipboard.write"], 0, 1, routeNeeds("held"))).toEqual({ code: "no-permission", missing: "capture.screen" });
    expect(captureRefusal(ALL, 0, GESTURE_MS + 1, routeNeeds("screen"))?.code).toBe("no-gesture");
  });
});

/** Fake steps: the app answers by `answers`; the window and the decoder are stand-ins. */
function steps(answers: Record<string, (args?: Record<string, unknown>) => unknown>, held: CaptureInfo | null = null) {
  const calls: { command: string; args?: Record<string, unknown> }[] = [];
  const bridge: TauriBridge = {
    invoke: <T,>(command: string, args?: Record<string, unknown>) => {
      calls.push(args === undefined ? { command } : { command, args });
      const answer = answers[command];
      if (answer === undefined) return Promise.reject(new Error(`unexpected ${command}`));
      const a = answer(args);
      // Tauri rejects with a command's `Err` as it is: an object, not an Error.
      // eslint-disable-next-line @typescript-eslint/prefer-promise-reject-errors
      return a instanceof Refusal ? Promise.reject(a.error) : Promise.resolve(a as T);
    },
    listen: () => Promise.resolve(() => undefined),
  };
  const windowCanvas = { kind: "window" } as unknown as HTMLCanvasElement;
  const screenCanvas = { kind: "screen" } as unknown as HTMLCanvasElement;
  const s: RouteSteps = {
    bridge: () => Promise.resolve(bridge),
    window: vi.fn(() => Promise.resolve({ picture: windowCanvas, density: 2 })),
    decode: vi.fn((_png: Blob, scale: number) => Promise.resolve({ picture: screenCanvas, density: scale })),
    claim: vi.fn(() => held),
  };
  return { calls, s, windowCanvas, screenCanvas };
}

/** The app's error, as Tauri rejects with a command's `Err`. */
class Refusal {
  constructor(readonly error: { code: string; message: string }) {}
}
const refuse = (code: string, message: string) => () => new Refusal({ code, message });

describe("the desktop route", () => {
  it("captures the screen, then takes its PNG by handle, and reveals the veil only after the capture", async () => {
    const order: string[] = [];
    const f = steps({
      capture_screen: () => { order.push("capture"); return INFO; },
      take_capture: () => { order.push("take"); return PNG; },
    });
    const got = await acquire("screen", undefined, f.s, (whole) => { order.push(`reveal:${whole}`); });
    expect(order).toEqual(["capture", "reveal:screen", "take"]);
    expect(f.calls).toEqual([{ command: "capture_screen" }, { command: "take_capture", args: { handle: INFO.handle } }]);
    expect(got).toEqual({ picture: f.screenCanvas, density: 1.25, whole: "screen", note: null });
    expect(f.s.window).not.toHaveBeenCalled();
  });

  it("falls back to the window on unsupported, with the line saying so", async () => {
    const f = steps({ capture_screen: refuse("unsupported", "The screen can be captured on Windows only.") });
    const reveal = vi.fn();
    const got = await acquire("screen", undefined, f.s, reveal);
    expect(got).toEqual({ picture: f.windowCanvas, density: 2, whole: "window", note: captureText("veil.windowOnly") });
    expect(reveal).toHaveBeenCalledWith("window");
    expect(f.calls.map((c) => c.command)).toEqual(["capture_screen"]);
  });

  it("fails with the app's sentence on another error, and does not fall back", async () => {
    const f = steps({ capture_screen: refuse("capture-failed", "The monitor could not be read.") });
    await expect(acquire("screen", undefined, f.s, () => undefined)).rejects.toThrow("The monitor could not be read.");
    expect(f.s.window).not.toHaveBeenCalled();
  });

  it("opens a key press's picture by its handle, without capturing again", async () => {
    const f = steps({ take_capture: () => new Uint8Array(PNG) }, INFO);
    const got = await acquire("held", INFO.handle, f.s, () => undefined);
    expect(f.s.claim).toHaveBeenCalledWith(INFO.handle);
    expect(f.calls).toEqual([{ command: "take_capture", args: { handle: INFO.handle } }]);
    expect(got.whole).toBe("screen");
  });

  it("refuses a handle the shell did not give this plugin, or one the app no longer holds", async () => {
    const f = steps({ take_capture: () => PNG }, null);
    await expect(acquire("held", INFO.handle, f.s, () => undefined)).rejects.toThrow(captureText("error.gone"));
    expect(f.calls).toEqual([]);
    const gone = steps({ take_capture: refuse("gone", "The capture is gone.") }, INFO);
    await expect(acquire("held", INFO.handle, gone.s, () => undefined)).rejects.toThrow("The capture is gone.");
  });

  it("takes the window at once in a browser", async () => {
    const f = steps({});
    const reveal = vi.fn();
    expect((await acquire("window", undefined, f.s, reveal)).whole).toBe("window");
    expect(reveal).toHaveBeenCalledWith("window");
    expect(f.calls).toEqual([]);
  });
});

describe("the held pictures", () => {
  it("hands a handle over once, to the plugin and workspace it was given to", () => {
    const held = createHeldCaptures(() => 0);
    held.hold("dev", "screenshot", INFO);
    expect(held.claim("dev", "other", INFO.handle)).toBeNull();
    expect(held.claim("ops", "screenshot", INFO.handle)).toBeNull();
    expect(held.claim("dev", "screenshot", INFO.handle)).toEqual(INFO);
    expect(held.claim("dev", "screenshot", INFO.handle)).toBeNull();
  });

  it("forgets one older than the app keeps it, and keeps two at most", () => {
    let now = 0;
    const held = createHeldCaptures(() => now);
    held.hold("dev", "screenshot", INFO);
    now = HELD_MS + 1;
    expect(held.claim("dev", "screenshot", INFO.handle)).toBeNull();
    const a = { ...INFO, handle: "cap_a" };
    const b = { ...INFO, handle: "cap_b" };
    const c = { ...INFO, handle: "cap_c" };
    for (const i of [a, b, c]) held.hold("dev", "screenshot", i);
    expect(held.claim("dev", "screenshot", "cap_a")).toBeNull();
    expect(held.claim("dev", "screenshot", "cap_c")).toEqual(c);
  });
});

describe("the app's answers, read as untrusted", () => {
  it("reads a capture error, and nothing else", () => {
    expect(captureErrorOf({ code: "unsupported", message: "No." })).toEqual({ code: "unsupported", message: "No." });
    expect(captureErrorOf({ code: "exploded", message: "No." })).toBeNull();
    expect(captureErrorOf("a sentence")).toBeNull();
  });

  it("caps a picture at 64 megapixels, its proportions kept", () => {
    expect(cappedSize({ width: 3840, height: 2160 })).toEqual({ width: 3840, height: 2160 });
    const big = cappedSize({ width: 16000, height: 8000 });
    expect(big.width * big.height).toBeLessThanOrEqual(64_000_000);
    expect(big.width / big.height).toBeCloseTo(2, 2);
  });
});
