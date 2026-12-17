// The six built-in sounds of Settings › Notifications (Chime, Knock, Pop, Tick, Bell, Marimba),
// each under a second, synthesised with Web Audio rather than shipped as files: a few tones with a
// fast attack and an exponential decay. Browsers start an AudioContext suspended until the person
// interacts with the page, so the context is made (or resumed) on a press or key; the desktop app
// may let it start with no press, so there it is made at once. A sound asked for while the context
// does not run plays only if the context starts within 1.5 s: never minutes later, at the next
// press. Two sounds heard within 2 s play once.

import { isTauri } from "./external";
import type { SoundName } from "./notificationPrefs";

/** One tone: when it starts, its pitch (gliding to `to` when given), its wave and level, how long it rings. */
export interface Tone {
  at: number;
  freq: number;
  to?: number;
  wave: OscillatorType;
  gain: number;
  /** Seconds until it has died away. */
  decay: number;
}

/** Each sound as tones; seconds from its start. Every sound ends within a second (test/sounds.test.ts). */
export const SOUND_TONES: Record<SoundName, readonly Tone[]> = {
  // Two bright partials, a soft ring.
  chime: [
    { at: 0, freq: 1046.5, wave: "sine", gain: 0.5, decay: 0.7 },
    { at: 0, freq: 1568, wave: "sine", gain: 0.25, decay: 0.5 },
    { at: 0.09, freq: 1318.5, wave: "sine", gain: 0.35, decay: 0.6 },
  ],
  // Two short low knocks, as on a door.
  knock: [
    { at: 0, freq: 190, to: 120, wave: "triangle", gain: 0.9, decay: 0.12 },
    { at: 0.15, freq: 190, to: 120, wave: "triangle", gain: 0.9, decay: 0.12 },
  ],
  // A drop in pitch, short.
  pop: [{ at: 0, freq: 720, to: 180, wave: "sine", gain: 0.8, decay: 0.14 }],
  // A dry click.
  tick: [{ at: 0, freq: 2400, wave: "square", gain: 0.12, decay: 0.035 }],
  // A struck bell: inharmonic partials, the longest ring.
  bell: [
    { at: 0, freq: 660, wave: "sine", gain: 0.45, decay: 0.9 },
    { at: 0, freq: 660 * 2.76, wave: "sine", gain: 0.18, decay: 0.55 },
    { at: 0, freq: 660 * 5.4, wave: "sine", gain: 0.08, decay: 0.3 },
  ],
  // Two wooden notes, a fifth apart.
  marimba: [
    { at: 0, freq: 523.25, wave: "sine", gain: 0.6, decay: 0.32 },
    { at: 0, freq: 523.25 * 4, wave: "sine", gain: 0.12, decay: 0.06 },
    { at: 0.12, freq: 783.99, wave: "sine", gain: 0.6, decay: 0.32 },
    { at: 0.12, freq: 783.99 * 4, wave: "sine", gain: 0.12, decay: 0.06 },
  ],
};

/** How long a sound lasts, in seconds. */
export function soundLength(name: SoundName): number {
  return Math.max(...SOUND_TONES[name].map((t) => t.at + t.decay));
}

/** Two sounds within this many ms play once. */
export const SOUND_GAP_MS = 2_000;

/** A sound whose context took longer than this to start is dropped, not played late. */
export const SOUND_LATE_MS = 1_500;

/** What the player needs of Web Audio; the browser's AudioContext fits. */
export interface AudioLike {
  readonly state: string;
  readonly currentTime: number;
  readonly destination: AudioNode;
  resume(): Promise<void>;
  createOscillator(): OscillatorNode;
  createGain(): GainNode;
}

export interface SoundDeps {
  makeContext: () => AudioLike | null;
  now: () => number;
}

function browserContext(): AudioLike | null {
  const Ctor = typeof window === "undefined" ? undefined : window.AudioContext;
  if (Ctor === undefined) return null;
  try {
    return new Ctor();
  } catch {
    return null;
  }
}

/** Plays tones on `ctx`, `volume` 0 to 100; one that is not a number plays nothing (Web Audio throws on NaN). */
function playTones(ctx: AudioLike, tones: readonly Tone[], volume: number): void {
  const level = Number.isFinite(volume) ? Math.max(0, Math.min(1, volume / 100)) ** 2 : 0;
  if (level === 0) return;
  const start = ctx.currentTime + 0.01;
  for (const t of tones) {
    const osc = ctx.createOscillator();
    const amp = ctx.createGain();
    osc.type = t.wave;
    osc.frequency.setValueAtTime(t.freq, start + t.at);
    if (t.to !== undefined) osc.frequency.exponentialRampToValueAtTime(t.to, start + t.at + t.decay);
    amp.gain.setValueAtTime(0.0001, start + t.at);
    amp.gain.exponentialRampToValueAtTime(Math.max(0.0002, t.gain * level), start + t.at + 0.005);
    amp.gain.exponentialRampToValueAtTime(0.0001, start + t.at + t.decay);
    osc.connect(amp);
    amp.connect(ctx.destination);
    osc.start(start + t.at);
    osc.stop(start + t.at + t.decay + 0.02);
  }
}

/** The real audio context and clock, for a player made without others (tests pass their own). */
const REAL_DEPS: SoundDeps = { makeContext: browserContext, now: () => Date.now() };

export function createSoundPlayer(deps: SoundDeps = REAL_DEPS) {
  let ctx: AudioLike | null = null;
  let last = Number.NEGATIVE_INFINITY;

  /** The context, made when there is none yet or the last one was closed. */
  const context = (): AudioLike | null => {
    if (ctx === null || ctx.state === "closed") ctx = deps.makeContext();
    return ctx;
  };

  /**
   * Gets the context running: makes it (unless `make` is false and there is none) or resumes it.
   * Answers whether it runs now; a context just made or resumed runs a moment later, if allowed.
   */
  const unlock = (make = true): boolean => {
    const c = make ? context() : ctx;
    if (c === null) return false;
    if (c.state === "running") return true;
    void c.resume().catch(() => undefined);
    return false;
  };

  /**
   * A notification's sound: skipped within `SOUND_GAP_MS` of the last one heard. With the context
   * not running (never allowed to start, or suspended since), it is asked to resume and the sound
   * plays if it does within `SOUND_LATE_MS`; else it is dropped, and counts for nothing in the
   * gap. Answers whether it played at once.
   */
  const play = (name: SoundName, volume: number): boolean => {
    const asked = deps.now();
    if (asked - last < SOUND_GAP_MS) return false;
    const c = context();
    if (c === null) return false;
    const go = (at: number): void => {
      last = at;
      playTones(c, SOUND_TONES[name], volume);
    };
    if (c.state === "running") {
      go(asked);
      return true;
    }
    void c.resume().then(() => {
      const at = deps.now();
      if (at - asked <= SOUND_LATE_MS && at - last >= SOUND_GAP_MS) go(at);
    }, () => undefined);
    return false;
  };

  /** The settings' ▶: a press, so it unlocks audio, and it always plays. */
  const preview = (name: SoundName, volume: number): void => {
    const c = context();
    if (c === null) return;
    const go = () => { playTones(c, SOUND_TONES[name], volume); };
    if (c.state === "running") go();
    else void c.resume().then(go, () => undefined);
  };

  return { unlock, play, preview };
}

export const sounds = createSoundPlayer();

let listening = false;

/**
 * Gets audio running and keeps it so; once, from state/notifications.ts. In the desktop app the
 * context is made at once (audio may start there with no press). At each press or key until it
 * runs (browsers' autoplay rule). And when the window gets the focus or shows again: a context the
 * system suspended meanwhile is resumed, and in the app one that could not be made is tried again.
 */
export function keepSoundsReady(): void {
  if (listening || typeof window === "undefined") return;
  listening = true;
  const eager = isTauri();
  if (eager) sounds.unlock();
  const gesture = () => {
    if (!sounds.unlock()) return;
    window.removeEventListener("pointerdown", gesture, true);
    window.removeEventListener("keydown", gesture, true);
  };
  window.addEventListener("pointerdown", gesture, true);
  window.addEventListener("keydown", gesture, true);
  window.addEventListener("focus", () => { sounds.unlock(eager); });
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible") sounds.unlock(eager);
  });
}
