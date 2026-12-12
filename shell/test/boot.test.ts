// The boot screen (src/state/boot.ts, src/state/bootController.ts, src/api/boot.ts): the newest
// status wins, the 15 s timer, the log's lines, Retry and Open logs, the hand-over once ready, and
// index.html's wordmark kept equal to Logo.tsx's.

import type { BootStatus } from "@bindings/BootStatus";
import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { isBootStatus, type BootTransport } from "../src/api/boot";
import { SLOW_MS, clockTime, formatLogLine, isSlow, keepNewest, stepStart, stepText, waitingLine } from "../src/state/boot";
import { createBoot, errorSentence, type BootClocks } from "../src/state/bootController";
import indexHtml from "../index.html?raw";
import logoSource from "../src/ui/brand/Logo.tsx?raw";

function status(over: Partial<BootStatus> = {}): BootStatus {
  return {
    seq: 1,
    attempt: 1,
    phase: { kind: "starting" },
    step: "server",
    stepElapsedMs: 0,
    progress: null,
    waiting: null,
    log: [],
    logFile: "C:/data/papote.log",
    ...over,
  };
}

describe("keepNewest", () => {
  it("keeps the status with the highest seq, whatever the order they come in", () => {
    const a = status({ seq: 3, step: "plugins" });
    const b = status({ seq: 2, step: "server" });
    expect(keepNewest(null, b)).toBe(b);
    expect(keepNewest(b, a)).toBe(a);
    expect(keepNewest(a, b)).toBe(a);
    expect(keepNewest(a, status({ seq: 3 }))).toBe(a);
  });
});

describe("stepStart and isSlow", () => {
  it("counts the step from the app's elapsed time", () => {
    expect(stepStart(null, status({ stepElapsedMs: 4000 }), 10_000)).toBe(6000);
  });

  it("before the first step, counts from when the shell first saw it, within one attempt", () => {
    const first = status({ step: null, stepElapsedMs: null });
    expect(stepStart(null, first, 1000)).toBe(1000);
    expect(stepStart({ status: first, start: 1000 }, status({ seq: 2, step: null, stepElapsedMs: null }), 9000)).toBe(1000);
    expect(stepStart({ status: first, start: 1000 }, status({ seq: 2, attempt: 2, step: null, stepElapsedMs: null }), 9000)).toBe(9000);
  });

  it("is slow after 15 s on one step, and only while starting", () => {
    const s = status();
    expect(isSlow(s, 0, SLOW_MS - 1)).toBe(false);
    expect(isSlow(s, 0, SLOW_MS)).toBe(true);
    expect(isSlow(status({ phase: { kind: "failed", failure: { kind: "crashed", reason: "x." } } }), 0, SLOW_MS * 2)).toBe(false);
    expect(isSlow(null, 0, SLOW_MS * 2)).toBe(false);
  });
});

describe("stepText", () => {
  it("names each step, with the plugins counted", () => {
    expect(stepText(null)).toBe("Starting the server…");
    expect(stepText(status({ step: null }))).toBe("Starting the server…");
    expect(stepText(status({ step: "plugins" }))).toBe("Loading plugins…");
    expect(stepText(status({ step: "plugins", progress: { done: 14, total: 17 } }))).toBe("Loading plugins… 14 of 17");
    expect(stepText(status({ step: "workspace" }))).toBe("Opening your workspace…");
  });
});

describe("the details log", () => {
  it("formats local time, the source padded, then the text", () => {
    const at = new Date(2026, 10, 17, 9, 41, 2, 114).getTime();
    expect(clockTime(at)).toBe("09:41:02.114");
    expect(formatLogLine({ atMs: at, source: "server", text: "listening on 127.0.0.1:4317" }))
      .toBe("09:41:02.114  server     listening on 127.0.0.1:4317");
    expect(formatLogLine({ atMs: at, source: "workspace", text: "open" })).toBe("09:41:02.114  workspace  open");
  });

  it("ends with what the step waits on, in whole seconds", () => {
    const at = new Date(2026, 10, 17, 9, 41, 4, 102).getTime();
    expect(waitingLine("plugins", "calendar 1.2.0", at, 18_900)).toBe("09:41:04.102  plugins    calendar 1.2.0 waiting… 18 s");
  });
});

describe("isBootStatus", () => {
  it("takes a status and refuses anything else", () => {
    expect(isBootStatus(status())).toBe(true);
    expect(isBootStatus({ ...status(), step: "elsewhere" })).toBe(false);
    expect(isBootStatus({ ...status(), phase: { kind: "failed" } })).toBe(false);
    expect(isBootStatus(null)).toBe(false);
  });
});

describe("errorSentence", () => {
  it("reads a Tauri string or an Error as one sentence", () => {
    expect(errorSentence("no program opens .log files", "x")).toBe("no program opens .log files.");
    expect(errorSentence(new Error("Gone.\nReally"), "x")).toBe("Gone. Really.");
    expect(errorSentence({}, "Fallback.")).toBe("Fallback.");
  });
});

class FakeBoot implements BootTransport {
  onStatus: ((s: BootStatus) => void) | null = null;
  onUnavailable: (() => void) | null = null;
  stopped = false;
  retries = 0;
  retryAnswer: () => Promise<BootStatus> = () => Promise.resolve(status({ seq: 100, attempt: 2 }));
  openAnswer: () => Promise<void> = () => Promise.resolve();
  watch(onStatus: (s: BootStatus) => void, onUnavailable: () => void) {
    this.onStatus = onStatus;
    this.onUnavailable = onUnavailable;
    return Promise.resolve(() => { this.stopped = true; });
  }
  retry() { this.retries += 1; return this.retryAnswer(); }
  openLogs() { return this.openAnswer(); }
  send(s: BootStatus) { this.onStatus?.(s); }
}

const settle = () => new Promise<void>((resolve) => { setTimeout(resolve, 0); });

describe("createBoot", () => {
  let clock = 0;
  const clocks: BootClocks = { now: () => clock, wall: () => 1_000_000 + clock };
  beforeEach(() => { clock = 0; vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] }); });
  afterEach(() => { vi.useRealTimers(); });

  it("turns slow 15 s into one step, and back when the next step comes", async () => {
    const t = new FakeBoot();
    await createRoot(async (dispose) => {
      const boot = createBoot(t, () => {}, clocks);
      await settle();
      t.send(status({ seq: 1, stepElapsedMs: 2000 }));
      expect(boot.slow()).toBe(false);
      clock = 13_000;
      vi.advanceTimersByTime(1000);
      expect(boot.slow()).toBe(true);
      t.send(status({ seq: 2, step: "plugins", stepElapsedMs: 0 }));
      expect(boot.slow()).toBe(false);
      // An older status arriving late changes nothing.
      t.send(status({ seq: 1, stepElapsedMs: 60_000 }));
      expect(boot.status()?.step).toBe("plugins");
      dispose();
      expect(t.stopped).toBe(true);
    });
  });

  it("keeps the waiting line's start and counts its seconds live", async () => {
    const t = new FakeBoot();
    await createRoot(async (dispose) => {
      const boot = createBoot(t, () => {}, clocks);
      await settle();
      clock = 20_000;
      t.send(status({ seq: 1, step: "plugins", waiting: { text: "calendar 1.2.0", elapsedMs: 3000 } }));
      expect(boot.waiting()).toEqual({ text: "calendar 1.2.0", sinceMs: 1_017_000, elapsedMs: 3000 });
      clock = 25_000;
      vi.advanceTimersByTime(1000);
      expect(boot.waiting()?.elapsedMs).toBe(8000);
      dispose();
    });
  });

  it("hands over once, when ready", async () => {
    const t = new FakeBoot();
    const ready = vi.fn();
    await createRoot(async (dispose) => {
      createBoot(t, ready, clocks);
      await settle();
      t.send(status({ seq: 1 }));
      expect(ready).not.toHaveBeenCalled();
      t.send(status({ seq: 2, phase: { kind: "ready" }, step: null, stepElapsedMs: null }));
      t.send(status({ seq: 3, phase: { kind: "ready" }, step: null, stepElapsedMs: null }));
      expect(ready).toHaveBeenCalledTimes(1);
      dispose();
    });
  });

  it("hands over when nothing reports a start-up", async () => {
    const t = new FakeBoot();
    const ready = vi.fn();
    await createRoot(async (dispose) => {
      createBoot(t, ready, clocks);
      await settle();
      t.onUnavailable?.();
      expect(ready).toHaveBeenCalledTimes(1);
      dispose();
    });
  });

  it("retries and shows the new start; shows an action's error inline", async () => {
    const t = new FakeBoot();
    await createRoot(async (dispose) => {
      const boot = createBoot(t, () => {}, clocks);
      await settle();
      t.send(status({ seq: 5, phase: { kind: "failed", failure: { kind: "port-in-use", reason: "port 4317 is taken." } }, step: null, stepElapsedMs: null }));
      t.openAnswer = () => Promise.reject(new Error("no program opens .log files"));
      await boot.openLogs();
      expect(boot.actionError()).toBe("no program opens .log files.");
      await boot.retry();
      expect(t.retries).toBe(1);
      expect(boot.status()?.attempt).toBe(2);
      expect(boot.actionError()).toBeNull();
      t.retryAnswer = () => Promise.reject(new Error("not failed"));
      await boot.retry();
      expect(boot.actionError()).toBe("not failed.");
      dispose();
    });
  });
});

describe("index.html's boot screen", () => {
  it("draws the same wordmark as Logo.tsx", () => {
    const paths = [...logoSource.matchAll(/ d="([^"]+)"/g)].map((m) => m[1]);
    expect(paths.length).toBeGreaterThan(4);
    for (const d of paths) expect(indexHtml).toContain(`d="${d ?? ""}"`);
  });
});
