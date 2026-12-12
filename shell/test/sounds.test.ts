// The six built-in sounds: each under a second; two within 2 s play once; nothing before audio is
// unlocked by a press; ▶ always plays.

import { describe, expect, it } from "vitest";
import { SOUND_NAMES } from "../src/state/notificationPrefs";
import { SOUND_TONES, createSoundPlayer, soundLength, type AudioLike } from "../src/state/sounds";

function fakeAudio() {
  let started = 0;
  const param = { setValueAtTime: () => param, exponentialRampToValueAtTime: () => param };
  const node = () => ({ connect: () => undefined });
  const ctx = {
    state: "running",
    currentTime: 0,
    destination: {} as AudioNode,
    resume: () => Promise.resolve(),
    createOscillator: () => ({ ...node(), type: "sine", frequency: param, start: () => { started += 1; }, stop: () => undefined }) as unknown as OscillatorNode,
    createGain: () => ({ ...node(), gain: param }) as unknown as GainNode,
  } satisfies AudioLike;
  return { ctx, started: () => started };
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
  it("plays nothing until a press unlocked audio, then two within 2 s once", () => {
    let now = 0;
    const audio = fakeAudio();
    const player = createSoundPlayer({ makeContext: () => audio.ctx, now: () => now });
    expect(player.play("pop", 70)).toBe(false);
    player.unlock();
    expect(player.play("pop", 70)).toBe(true);
    now = 1500;
    expect(player.play("chime", 70)).toBe(false);
    now = 2000;
    expect(player.play("chime", 70)).toBe(true);
    expect(audio.started()).toBe(SOUND_TONES.pop.length + SOUND_TONES.chime.length);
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
    player.unlock();
    expect(player.play("tick", 70)).toBe(false);
    expect(() => { player.preview("tick", 70); }).not.toThrow();
  });
});
