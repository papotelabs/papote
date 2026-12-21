// The `secret` card's 30-second rules: Show's countdown hides the value at 30 s or when stopped;
// Copy clears the clipboard after 30 s only if it still holds the value, keeping a digest of it,
// never the value.

import { createRoot } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import { REVEAL_MS, createClipboardGuard, createCountdown, secondsLeft, sha256, type Timers } from "../src/state/secretReveal";

/** A clock moved by hand. */
function fakeTimers() {
  let now = 0;
  let next = 1;
  const due = new Map<number, { at: number; fn: () => void }>();
  const timers: Timers = {
    set: (fn, ms) => { const id = next++; due.set(id, { at: now + ms, fn }); return id; },
    clear: (h) => { due.delete(h as number); },
    now: () => now,
  };
  const advance = (ms: number) => {
    const until = now + ms;
    for (;;) {
      const first = [...due.entries()].filter(([, d]) => d.at <= until).sort((a, b) => a[1].at - b[1].at)[0];
      if (!first) break;
      due.delete(first[0]);
      now = first[1].at;
      first[1].fn();
    }
    now = until;
  };
  return { timers, advance };
}

describe("secondsLeft", () => {
  it("counts down in whole seconds and stops at 0", () => {
    expect(secondsLeft(0, 0)).toBe(30);
    expect(secondsLeft(0, 500)).toBe(30);
    expect(secondsLeft(0, 29_001)).toBe(1);
    expect(secondsLeft(0, 31_000)).toBe(0);
  });
});

describe("createCountdown (Show)", () => {
  it("ends at 30 s, ticking the seconds left", () => {
    createRoot((dispose) => {
      const t = fakeTimers();
      let ended = 0;
      const c = createCountdown(() => { ended += 1; }, t.timers);
      c.start();
      expect(c.left()).toBe(30);
      t.advance(10_000);
      expect(c.left()).toBe(20);
      t.advance(REVEAL_MS);
      expect(ended).toBe(1);
      expect(c.left()).toBe(0);
      expect(c.running()).toBe(false);
      dispose();
    });
  });

  it("ends once when stopped (Hide, focus lost), and not again", () => {
    createRoot((dispose) => {
      const t = fakeTimers();
      let ended = 0;
      const c = createCountdown(() => { ended += 1; }, t.timers);
      c.start();
      c.stop();
      c.stop();
      t.advance(REVEAL_MS * 2);
      expect(ended).toBe(1);
      dispose();
    });
  });
});

describe("createClipboardGuard (Copy)", () => {
  function clipboard() {
    const box = { text: "", reads: 0, failRead: false };
    return {
      box,
      like: {
        write: (text: string) => { box.text = text; return Promise.resolve(); },
        read: () => { box.reads += 1; return box.failRead ? Promise.reject(new Error("denied")) : Promise.resolve(box.text); },
      },
    };
  }

  // The guard reads the clipboard and digests it with crypto.subtle, which settles off the main
  // thread: each test waits for the outcome itself, never for a set number of ticks.
  it("clears the clipboard after 30 s when it still holds the value", async () => {
    await createRoot(async (dispose) => {
      const t = fakeTimers();
      const c = clipboard();
      const guard = createClipboardGuard(c.like, sha256, t.timers);
      await guard.copy("card1", "s3cr3t");
      expect(c.box.text).toBe("s3cr3t");
      expect(guard.left("card1")).toBe(30);
      t.advance(5_000);
      expect(guard.left("card1")).toBe(25);
      t.advance(25_000);
      await vi.waitFor(() => { expect(guard.ended("card1")).toBe("cleared"); });
      expect(c.box.text).toBe("");
      expect(guard.left("card1")).toBe(0);
      dispose();
    });
  });

  it("leaves the clipboard alone when the person copied something else", async () => {
    await createRoot(async (dispose) => {
      const t = fakeTimers();
      const c = clipboard();
      const guard = createClipboardGuard(c.like, sha256, t.timers);
      await guard.copy("card1", "s3cr3t");
      c.box.text = "my own text";
      t.advance(REVEAL_MS);
      await vi.waitFor(() => { expect(guard.ended("card1")).toBe("kept"); });
      expect(c.box.text).toBe("my own text");
      dispose();
    });
  });

  it("clears when the clipboard cannot be read, and keeps only a digest", async () => {
    await createRoot(async (dispose) => {
      const t = fakeTimers();
      const c = clipboard();
      const seen: string[] = [];
      const digest = async (text: string) => { const d = await sha256(text); seen.push(d); return d; };
      const guard = createClipboardGuard(c.like, digest, t.timers);
      await guard.copy("card1", "s3cr3t");
      expect(seen[0]).toMatch(/^[0-9a-f]{64}$/);
      c.box.failRead = true;
      t.advance(REVEAL_MS);
      await vi.waitFor(() => { expect(guard.ended("card1")).toBe("cleared"); });
      expect(c.box.text).toBe("");
      dispose();
    });
  });

  it("does not say cleared when the clearing write fails", async () => {
    await createRoot(async (dispose) => {
      const t = fakeTimers();
      const c = clipboard();
      const like = { read: c.like.read, write: vi.fn().mockImplementationOnce((text: string) => c.like.write(text)).mockRejectedValue(new Error("not focused")) };
      const guard = createClipboardGuard(like, sha256, t.timers);
      await guard.copy("card1", "s3cr3t");
      t.advance(REVEAL_MS);
      await vi.waitFor(() => { expect(guard.ended("card1")).toBe("failed"); });
      expect(like.write).toHaveBeenCalledTimes(2);
      dispose();
    });
  });

  it("a second Copy restarts the 30 s", async () => {
    await createRoot(async (dispose) => {
      const t = fakeTimers();
      const c = clipboard();
      const guard = createClipboardGuard(c.like, sha256, t.timers);
      await guard.copy("card1", "s3cr3t");
      t.advance(20_000);
      await guard.copy("card1", "s3cr3t");
      t.advance(20_000);
      expect(c.box.text).toBe("s3cr3t");
      expect(guard.ended("card1")).toBeNull();
      expect(guard.left("card1")).toBe(10);
      t.advance(10_000);
      await vi.waitFor(() => { expect(c.box.text).toBe(""); });
      dispose();
    });
  });
});
