// The six built-in sounds: each under a second; two heard within 2 s play once; a context that
// runs plays with no press; one that does not run is asked to resume, and its sound is dropped
// (using up nothing of the 2 s) unless it starts soon; ▶ always plays.

import { describe, expect, it } from "vitest";
import { SOUND_NAMES } from "../src/state/notificationPrefs";
import { SOUND_LATE_MS, SOUND_TONES, createSoundPlayer, soundLength, type AudioLike } from "../src/state/sounds";

/** A context in `state`; `resume` stays pending until `allow()` (a browser before a press), which sets it running. */
function fakeAudio(first = "running") {
  let state = first;
  let started = 0;
  let resumes = 0;
  const waiting: (() => void)[] = [];
  const param = { setValueAtTime: () => param, exponentialRampToValueAtTime: () => param };
  const node = () => ({ connect: () => undefined });
  const ctx: AudioLike = {
    get state() { return state; },
    currentTime: 0,
    destination: {} as AudioNode,
    resume: () => {
      resumes += 1;
      if (state === "closed") return Promise.reject(new Error("closed"));
      if (state === "running") return Promise.resolve();
      return new Promise<void>((resolve) => { waiting.push(resolve); });
    },
    createOscillator: () => ({ ...node(), type: "sine", frequency: param, start: () => { started += 1; }, stop: () => undefined }) as unknown as OscillatorNode,
    createGain: () => ({ ...node(), gain: param }) as unknown as GainNode,
  };
  const set = (next: string) => { state = next; };
  const allow = async () => {
    state = "running";
    for (const resolve of waiting.splice(0)) resolve();
    // The player's `then` runs after the promises resolve.
    await Promise.resolve();
    await Promise.resolve();
  };
  return { ctx, set, started: () => started, resumes: () => resumes, allow };
}

describe("built-in sounds", () => {
  it("has six, each shorter than a second", () => {
    expect(Object.keys(SOUND_TONES).sort()).toEqual([...SOUND_NAMES].sort());
    for (const name of SOUND_NAMES) {
      expect(soundLength(name)).toBeGreaterThan(0);
      expect(soundLength(name)).toBeLessThan(1);
    }
  });
});

describe("createSoundPlayer", () => {
  it("plays with no press where the context runs (the desktop app), and two within 2 s once", () => {
    let now = 0;
    const audio = fakeAudio();
    const player = createSoundPlayer({ makeContext: () => audio.ctx, now: () => now });
    expect(player.play("pop", 70)).toBe(true);
    now = 1500;
    expect(player.play("chime", 70)).toBe(false);
    now = 2000;
    expect(player.play("chime", 70)).toBe(true);
    expect(audio.started()).toBe(SOUND_TONES.pop.length + SOUND_TONES.chime.length);
  });

  it("a sound the context could not play uses up nothing of the 2 s, and is not played late", async () => {
    let now = 0;
    const audio = fakeAudio("suspended");
    const player = createSoundPlayer({ makeContext: () => audio.ctx, now: () => now });
    // No press yet: the context is asked to resume, and nothing plays.
    expect(player.play("pop", 70)).toBe(false);
    expect(audio.resumes()).toBe(1);
    expect(audio.started()).toBe(0);
    // The press comes long after: the old sound is dropped, and the next one plays at once.
    now = 60_000;
    await audio.allow();
    expect(audio.started()).toBe(0);
    now = 60_500;
    expect(player.play("chime", 70)).toBe(true);
    expect(audio.started()).toBe(SOUND_TONES.chime.length);
  });

  it("plays once the context resumes soon, the later of two asked meanwhile dropped", async () => {
    let now = 0;
    const audio = fakeAudio("suspended");
    const player = createSoundPlayer({ makeContext: () => audio.ctx, now: () => now });
    expect(player.play("knock", 70)).toBe(false);
    now = 300;
    expect(player.play("pop", 70)).toBe(false);
    now = SOUND_LATE_MS;
    await audio.allow();
    expect(audio.started()).toBe(SOUND_TONES.knock.length);
    // Heard at 1.5 s: the 2 s count from there.
    now = SOUND_LATE_MS + 1_000;
    expect(player.play("pop", 70)).toBe(false);
    now = SOUND_LATE_MS + 2_000;
    expect(player.play("pop", 70)).toBe(true);
  });

  it("unlock makes or resumes the context, and says whether it runs; without `make` it makes none", () => {
    let made = 0;
    const audio = fakeAudio("suspended");
    const player = createSoundPlayer({ makeContext: () => { made += 1; return audio.ctx; }, now: () => 0 });
    expect(player.unlock(false)).toBe(false);
    expect(made).toBe(0);
    expect(player.unlock()).toBe(false);
    expect(made).toBe(1);
    expect(audio.resumes()).toBe(1);
    audio.set("running");
    expect(player.unlock(false)).toBe(true);
    expect(made).toBe(1);
  });

  it("makes a new context when the last one was closed", () => {
    const first = fakeAudio();
    const second = fakeAudio();
    const made = [first.ctx, second.ctx];
    let now = 0;
    const player = createSoundPlayer({ makeContext: () => made.shift() ?? null, now: () => now });
    expect(player.play("tick", 70)).toBe(true);
    first.set("closed");
    now = 5_000;
    expect(player.play("tick", 70)).toBe(true);
    expect(second.started()).toBe(SOUND_TONES.tick.length);
  });

  it("plays no tone at volume 0, and ▶ plays whatever came before", () => {
    const audio = fakeAudio();
    const player = createSoundPlayer({ makeContext: () => audio.ctx, now: () => 0 });
    player.unlock();
    player.play("knock", 0);
    expect(audio.started()).toBe(0);
    player.preview("bell", 50);
    player.preview("bell", 50);
    expect(audio.started()).toBe(SOUND_TONES.bell.length * 2);
  });

  it("does nothing where Web Audio is missing", () => {
    const player = createSoundPlayer({ makeContext: () => null, now: () => 0 });
    expect(player.unlock()).toBe(false);
    expect(player.play("tick", 70)).toBe(false);
    expect(() => { player.preview("tick", 70); }).not.toThrow();
  });
});
