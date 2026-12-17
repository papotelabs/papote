// The edges of the notification sounds (state/sounds.ts) and of whether the window is in front
// (state/appFront.ts): volumes out of range or not a number, a context that refuses to resume,
// calls repeated or made before there is a window, a missing or broken AudioContext, untrusted
// events, and the listeners each adds exactly once.

import { afterEach, describe, expect, it, vi } from "vitest";
import { createAppFront, type FrontDeps } from "../src/state/appFront";
import { SOUND_GAP_MS, SOUND_TONES, createSoundPlayer, type AudioLike } from "../src/state/sounds";

type Listener = (e: unknown) => void;

/** An event target that records its listeners, as a window or a document. */
function fakeTarget() {
  const added: { type: string; fn: Listener; capture: unknown }[] = [];
  return {
    added,
    addEventListener: (type: string, fn: Listener, capture?: unknown) => { added.push({ type, fn, capture }); },
    removeEventListener: (type: string, fn: Listener, capture?: unknown) => {
      const i = added.findIndex((a) => a.type === type && a.fn === fn && a.capture === capture);
      if (i >= 0) added.splice(i, 1);
    },
    count: (type: string) => added.filter((a) => a.type === type).length,
    fire: (type: string, e: unknown = { isTrusted: true }) => { for (const a of added.filter((x) => x.type === type)) a.fn(e); },
  };
}

/** A context whose tones' gains are recorded, and whose `resume` answers as told. */
function recordingAudio(state: string, resume: () => Promise<void> = () => Promise.resolve()) {
  const gains: number[] = [];
  let started = 0;
  const ctx: AudioLike = {
    state,
    currentTime: 0,
    destination: {} as AudioNode,
    resume,
    createOscillator: () => {
      const frequency = { setValueAtTime: () => frequency, exponentialRampToValueAtTime: () => frequency };
      return { type: "sine", frequency, connect: () => undefined, start: () => { started += 1; }, stop: () => undefined } as unknown as OscillatorNode;
    },
    createGain: () => {
      const gain = { setValueAtTime: () => gain, exponentialRampToValueAtTime: (v: number) => { gains.push(v); return gain; } };
      return { gain, connect: () => undefined } as unknown as GainNode;
    },
  };
  return { ctx, gains, started: () => started };
}

const flush = async () => { for (let i = 0; i < 5; i++) await Promise.resolve(); };

afterEach(() => {
  vi.unstubAllGlobals();
  vi.resetModules();
});

describe("createSoundPlayer, on the edges", () => {
  it("clamps a volume over 100 to the tones' own level, never louder", () => {
    const audio = recordingAudio("running");
    createSoundPlayer({ makeContext: () => audio.ctx, now: () => 0 }).play("chime", 250);
    const peaks = audio.gains.filter((_, i) => i % 2 === 0);
    expect(peaks).toEqual(SOUND_TONES.chime.map((t) => t.gain));
    expect(audio.gains.every((g) => Number.isFinite(g) && g > 0)).toBe(true);
  });

  it("plays no tone at a negative volume, nor at one that is not a number (Web Audio throws on NaN)", () => {
    const audio = recordingAudio("running");
    let now = 0;
    const player = createSoundPlayer({ makeContext: () => audio.ctx, now: () => now });
    for (const volume of [-1, -500, Number.NaN, Number.POSITIVE_INFINITY, Number.NEGATIVE_INFINITY]) {
      player.play("pop", volume);
      now += SOUND_GAP_MS;
      player.preview("pop", volume);
    }
    expect(audio.started()).toBe(0);
    expect(audio.gains).toEqual([]);
  });

  it("a context that refuses to resume plays nothing, throws nothing, and uses up nothing of the gap", async () => {
    let now = 0;
    const refused = recordingAudio("suspended", () => Promise.reject(new Error("not allowed")));
    const player = createSoundPlayer({ makeContext: () => refused.ctx, now: () => now });
    expect(player.play("knock", 80)).toBe(false);
    expect(() => { player.preview("knock", 80); }).not.toThrow();
    expect(player.unlock()).toBe(false);
    await flush();
    expect(refused.started()).toBe(0);
    // Nothing was heard, so a sound asked a moment later is not held back by the gap.
    now = 10;
    (refused.ctx as { state: string }).state = "running";
    expect(player.play("knock", 80)).toBe(true);
  });

  it("a late resume does not play over a sound heard meanwhile", async () => {
    let now = 0;
    let resolve: () => void = () => undefined;
    const audio = recordingAudio("suspended", () => new Promise<void>((r) => { resolve = r; }));
    const player = createSoundPlayer({ makeContext: () => audio.ctx, now: () => now });
    expect(player.play("pop", 70)).toBe(false);
    // The context starts running by itself and a second sound plays at once.
    (audio.ctx as { state: string }).state = "running";
    now = 100;
    expect(player.play("tick", 70)).toBe(true);
    const heard = audio.started();
    expect(heard).toBe(SOUND_TONES.tick.length);
    // The first sound's resume answers now: in time, but within the gap of the one just heard.
    resolve();
    await flush();
    expect(audio.started()).toBe(heard);
  });

  it("asks for a context only once while it cannot be made, and again on each call", () => {
    let made = 0;
    const player = createSoundPlayer({ makeContext: () => { made += 1; return null; }, now: () => 0 });
    player.play("bell", 50);
    player.preview("bell", 50);
    player.unlock();
    expect(made).toBe(3);
    expect(player.unlock(false)).toBe(false);
    expect(made).toBe(3);
  });
});

describe("keepSoundsReady", () => {
  function stubPage(options: { audio?: unknown; tauri?: boolean; visibility?: string } = {}) {
    const win = { ...fakeTarget(), AudioContext: options.audio };
    const doc = { ...fakeTarget(), visibilityState: options.visibility ?? "visible" };
    vi.stubGlobal("window", win);
    vi.stubGlobal("document", doc);
    if (options.tauri) vi.stubGlobal("isTauri", true);
    return { win, doc };
  }

  /** An AudioContext class that counts what it makes; each starts in `state`. */
  function audioClass(state: string) {
    const made: { state: string }[] = [];
    class Fake {
      state = state;
      currentTime = 0;
      destination = {};
      constructor() { made.push(this); }
      resume() { return Promise.resolve(); }
    }
    return { Fake, made };
  }

  it("does nothing with no window, and still starts once one exists", async () => {
    const before = await import("../src/state/sounds");
    expect(() => { before.keepSoundsReady(); }).not.toThrow();
    const { Fake } = audioClass("running");
    const { win } = stubPage({ audio: Fake });
    before.keepSoundsReady();
    expect(win.count("pointerdown")).toBe(1);
  });

  it("adds its listeners once however often it is called, in the capture phase", async () => {
    const { Fake } = audioClass("suspended");
    const { win, doc } = stubPage({ audio: Fake });
    const { keepSoundsReady } = await import("../src/state/sounds");
    keepSoundsReady();
    keepSoundsReady();
    expect([win.count("pointerdown"), win.count("keydown"), win.count("focus"), doc.count("visibilitychange")]).toEqual([1, 1, 1, 1]);
    expect(win.added.filter((a) => a.type === "pointerdown" || a.type === "keydown").every((a) => a.capture === true)).toBe(true);
  });

  it("in a browser, makes no context before a press, keeps listening while it does not run, then stops", async () => {
    const { Fake, made } = audioClass("suspended");
    const { win, doc } = stubPage({ audio: Fake });
    const { keepSoundsReady } = await import("../src/state/sounds");
    keepSoundsReady();
    expect(made).toHaveLength(0);
    // Focus and visibility only resume a context that exists: none is made here.
    win.fire("focus");
    doc.fire("visibilitychange");
    expect(made).toHaveLength(0);
    win.fire("pointerdown");
    expect(made).toHaveLength(1);
    expect(win.count("pointerdown")).toBe(1);
    (made[0] as { state: string }).state = "running";
    win.fire("keydown");
    expect([win.count("pointerdown"), win.count("keydown")]).toEqual([0, 0]);
    expect(made).toHaveLength(1);
  });

  it("in the app, makes the context at once, and again on focus when it could not", async () => {
    let attempts = 0;
    // A constructor that always throws, as an AudioContext with no device does.
    const Broken = function (): never {
      attempts += 1;
      throw new Error("no audio device");
    };
    const { win, doc } = stubPage({ audio: Broken, tauri: true, visibility: "hidden" });
    const { keepSoundsReady } = await import("../src/state/sounds");
    expect(() => { keepSoundsReady(); }).not.toThrow();
    expect(attempts).toBe(1);
    win.fire("focus");
    expect(attempts).toBe(2);
    // Hidden: a visibility change asks for nothing.
    doc.fire("visibilitychange");
    expect(attempts).toBe(2);
    doc.visibilityState = "visible";
    doc.fire("visibilitychange");
    expect(attempts).toBe(3);
    // A press while no context can be made keeps the listeners for the next one.
    expect(() => { win.fire("pointerdown"); }).not.toThrow();
    expect(win.count("pointerdown")).toBe(1);
  });

  it("survives a window with no AudioContext at all", async () => {
    const { win } = stubPage({ audio: undefined });
    const { keepSoundsReady, sounds } = await import("../src/state/sounds");
    keepSoundsReady();
    expect(() => { win.fire("pointerdown"); }).not.toThrow();
    expect(sounds.play("tick", 70)).toBe(false);
  });
});

describe("createAppFront, on the edges", () => {
  function deps(visible: boolean, focused: boolean) {
    const now = { visible, focused };
    const listened: string[] = [];
    const heard = new Map<string, () => void>();
    let watches = 0;
    let stops = 0;
    const d: FrontDeps = {
      visible: () => now.visible,
      focused: () => now.focused,
      listen: (event, fn) => { listened.push(event); heard.set(event, fn); },
      every: () => { watches += 1; return () => { stops += 1; }; },
    };
    return { d, now, listened, fire: (e: string) => heard.get(e)?.(), watches: () => watches, stops: () => stops };
  }

  it("listens once however often follow is called", () => {
    const p = deps(true, true);
    const app = createAppFront(p.d);
    app.follow();
    app.follow();
    expect(p.listened.sort()).toEqual(["blur", "focus", "visibilitychange"]);
  });

  it("starts one watch for many blurs, and a focus with no watch stops nothing", () => {
    const p = deps(true, true);
    const app = createAppFront(p.d);
    app.follow();
    p.fire("focus");
    expect(p.stops()).toBe(0);
    p.fire("blur");
    p.fire("blur");
    p.fire("blur");
    expect(p.watches()).toBe(1);
    p.fire("focus");
    expect(p.stops()).toBe(1);
    p.fire("blur");
    expect(p.watches()).toBe(2);
  });

  it("is never in front while hidden, focused or not", () => {
    const p = deps(false, true);
    const app = createAppFront(p.d);
    expect([app.visible(), app.front()]).toEqual([false, false]);
    expect(app.check()).toBe(false);
    p.now.visible = true;
    expect(app.check()).toBe(true);
  });

  it("answers before follow, from what it read when made", () => {
    const p = deps(true, false);
    const app = createAppFront(p.d);
    p.now.focused = true;
    expect(app.front()).toBe(false);
    expect(p.watches()).toBe(0);
    expect(app.check()).toBe(true);
  });
});

describe("followAppFront and onPersonInput", () => {
  it("do nothing with no window", async () => {
    const m = await import("../src/state/appFront");
    expect(() => { m.followAppFront(); }).not.toThrow();
    const heard = vi.fn();
    expect(() => { m.onPersonInput(heard); }).not.toThrow();
    expect(heard).not.toHaveBeenCalled();
  });

  it("follow the real window and document once, and read them", async () => {
    const win = fakeTarget();
    const doc = { ...fakeTarget(), visibilityState: "visible", hasFocus: () => true };
    vi.stubGlobal("window", win);
    vi.stubGlobal("document", doc);
    vi.useFakeTimers();
    try {
      const m = await import("../src/state/appFront");
      m.followAppFront();
      m.followAppFront();
      expect([win.count("focus"), win.count("blur"), doc.count("visibilitychange")]).toEqual([1, 1, 1]);
      expect(m.appInFront()).toBe(true);
      doc.hasFocus = () => false;
      win.fire("blur");
      expect(m.appInFront()).toBe(false);
      // The focus comes back into a frame: only the timer can tell.
      doc.hasFocus = () => true;
      vi.advanceTimersByTime(1_000);
      expect(m.appInFront()).toBe(true);
      win.fire("focus");
      doc.visibilityState = "hidden";
      expect(m.checkAppFront()).toBe(false);
      expect(m.appVisible()).toBe(false);
    } finally {
      vi.useRealTimers();
    }
  });

  it("hears only trusted presses and keys, in the capture phase", async () => {
    const win = fakeTarget();
    vi.stubGlobal("window", win);
    const m = await import("../src/state/appFront");
    const heard = vi.fn();
    m.onPersonInput(heard);
    expect(win.added.every((a) => a.capture === true)).toBe(true);
    win.fire("pointerdown", { isTrusted: false });
    win.fire("keydown", { isTrusted: false });
    expect(heard).not.toHaveBeenCalled();
    win.fire("pointerdown", { isTrusted: true });
    win.fire("keydown", { isTrusted: true });
    expect(heard).toHaveBeenCalledTimes(2);
  });
});
