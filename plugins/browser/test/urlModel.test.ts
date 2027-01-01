// The URL check panel's model (views/panel/urlModel.ts): its settings read from an untrusted
// `config`, the address typed, the backend's answer and refusals, and the schedule on a fake clock.

import { describe, expect, it } from "vitest";
import {
  BUSY_RETRY_MS, DEFAULT_MINUTES, MAX_URL, Schedule, addressOf, asChecked, failureOf, healthOf, minutesOf, openHref, problemTotal, readConfig, samePage,
  type Clock, type Outcome,
} from "../views/panel/urlModel.ts";

describe("where a check ended", () => {
  it("is the page set when only the browser's way of writing it differs", () => {
    expect(samePage("http://localhost:60311", "http://localhost:60311/")).toBe(true);
    expect(samePage("https://Docs.RS:443/a", "https://docs.rs/a")).toBe(true);
    expect(samePage("http://localhost:60311/a", "http://localhost:60311/a")).toBe(true);
  });

  it("is another page for another path, host, scheme, port or query, or text that is no address", () => {
    for (const ended of ["http://localhost:60311/a", "http://127.0.0.1:60311/", "https://localhost:60311/", "http://localhost:60312/", "http://localhost:60311/?q=1"]) {
      expect(samePage("http://localhost:60311", ended)).toBe(false);
    }
    expect(samePage("http://localhost:60311/a", "http://localhost:60311/a/")).toBe(false);
    expect(samePage("not a url", "not a url")).toBe(true);
    expect(samePage("not a url", "http://x/")).toBe(false);
  });
});

describe("the settings", () => {
  it("bound the interval to whole minutes from 1 to a day, 5 otherwise", () => {
    expect([undefined, "5", Number.NaN, Infinity].map(minutesOf)).toEqual([DEFAULT_MINUTES, 5, 5, 5]);
    expect([0, -3, 2.6, 2000, 1].map(minutesOf)).toEqual([1, 1, 3, 1440, 1]);
  });

  it("read an address with a scheme added as the tab's bar does", () => {
    expect(addressOf(" localhost:5173 ")).toBe("http://localhost:5173");
    expect(addressOf("[::1]:8080/x")).toBe("http://[::1]:8080/x");
    expect(addressOf("127.0.0.1")).toBe("http://127.0.0.1");
    expect(addressOf("docs.rs")).toBe("https://docs.rs");
    expect(addressOf("HTTPS://staging.example.com:8443/a?b=1")).toBe("HTTPS://staging.example.com:8443/a?b=1");
  });

  it("refuse what is not a web address, holds a user or password, or is too long", () => {
    for (const typed of ["", "   ", "ftp://x.test", "file:///C:/x", "javascript:alert(1)", "a b.test", "http://", "https://user:pw@x.test", "x.test/\u0007", `https://x.test/${"a".repeat(MAX_URL)}`]) {
      expect(addressOf(typed), typed).toBeNull();
    }
  });

  it("come from an untrusted config: anything else is none or the default", () => {
    expect(readConfig({ url: "localhost:3000", minutes: 0 })).toEqual({ url: "http://localhost:3000", minutes: 1 });
    expect(readConfig({ url: "javascript:alert(1)", minutes: "x" })).toEqual({ url: "", minutes: DEFAULT_MINUTES });
    expect(readConfig(null)).toEqual({ url: "", minutes: DEFAULT_MINUTES });
    expect(readConfig([1])).toEqual({ url: "", minutes: DEFAULT_MINUTES });
    expect(readConfig({ url: 5, minutes: 15 })).toEqual({ url: "", minutes: 15 });
  });
});

const problems = { consoleErrors: 1, exceptions: 0, failedRequests: 2, blockedRequests: 3 };
const answer = (over: Record<string, unknown> = {}) => ({ url: "http://localhost:5173/", status: 200, elapsedMs: 412, title: "Home", problems, ...over });

describe("an answer", () => {
  it("is checked field by field, its picture's size and rev kept", () => {
    expect(asChecked(answer({ thumbnail: { width: 320, height: 200, rev: 3 } }))).toEqual({ ...answer(), thumbnail: { width: 320, height: 200, rev: 3 } });
    expect(asChecked(answer({ status: null }))?.status).toBeNull();
    expect(asChecked(answer({ thumbnail: { width: 0, height: 200, rev: 3 } }))?.thumbnail).toBeNull();
    expect(asChecked(answer({ thumbnail: "x" }))?.thumbnail).toBeNull();
  });

  it("is refused when a field is missing or wrong", () => {
    for (const bad of [null, "x", answer({ url: 1 }), answer({ title: null }), answer({ status: "200" }), answer({ status: -1 }), answer({ elapsedMs: 1.5 }), answer({ problems: null }), answer({ problems: { ...problems, exceptions: -1 } })]) {
      expect(asChecked(bad)).toBeNull();
    }
  });

  it("is up below 400, down from 400, unknown without a status", () => {
    const health = (status: number | null) => healthOf(asChecked(answer({ status })) ?? (() => { throw new Error("bad"); })());
    expect([200, 302, 399, 400, 503, null].map(health)).toEqual(["up", "up", "up", "down", "down", "unknown"]);
  });

  it("counts its problems together", () => {
    expect(problemTotal(problems)).toBe(6);
  });
});

describe("a refusal", () => {
  it("takes the kind and words the backend gave in its data", () => {
    const e = Object.assign(new Error("plugin error -32002"), { data: { kind: "host", message: "example.com is not checked" } });
    expect(failureOf(e)).toEqual({ kind: "host", message: "example.com is not checked" });
    expect(failureOf({ data: { kind: "busy" } })).toEqual({ kind: "busy", message: "" });
  });

  it("is a plain failure otherwise, with the error's own words", () => {
    expect(failureOf(new Error("call timed out"))).toEqual({ kind: "failed", message: "call timed out" });
    expect(failureOf(Object.assign(new Error("x"), { data: { kind: "nope", message: "y" } }))).toEqual({ kind: "failed", message: "y" });
    expect(failureOf("gone")).toEqual({ kind: "failed", message: "gone" });
    expect(failureOf(42)).toEqual({ kind: "failed", message: "" });
  });

  it("drops the core method's name its words start with, and only that", () => {
    const e = Object.assign(new Error("x"), { data: { kind: "failed", message: "browser.check: could not open http://127.0.0.1:9/: net::ERR_UNSAFE_PORT" } });
    expect(failureOf(e).message).toBe("could not open http://127.0.0.1:9/: net::ERR_UNSAFE_PORT");
    expect(failureOf(new Error("browser.check: http://localhost:9/ did not answer within 10000 ms")).message).toBe("http://localhost:9/ did not answer within 10000 ms");
    expect(failureOf("example.com: is down").message).toBe("example.com: is down");
    expect(failureOf("the browser.check: x").message).toBe("the browser.check: x");
  });
});

it("opens the address in the Browser tab's bar, as a browser: link does", () => {
  expect(openHref("http://localhost:5173/a?b=1")).toBe("papote:browser?open=http%3A%2F%2Flocalhost%3A5173%2Fa%3Fb%3D1");
});

/** A clock whose time moves only when told. */
class FakeClock implements Clock {
  t = 0;
  private timers: { id: number; at: number; fn: () => void }[] = [];
  private seq = 0;
  set(fn: () => void, ms: number): unknown {
    this.seq += 1;
    this.timers.push({ id: this.seq, at: this.t + ms, fn });
    return this.seq;
  }
  clear(handle: unknown): void {
    this.timers = this.timers.filter((x) => x.id !== handle);
  }
  now(): number {
    return this.t;
  }
  get pending(): number[] {
    return this.timers.map((x) => x.at - this.t);
  }
  /** Moves time on by `ms`, running each timer due, and what it started. */
  async advance(ms: number): Promise<void> {
    const end = this.t + ms;
    for (;;) {
      const next = this.timers.filter((x) => x.at <= end).sort((a, b) => a.at - b.at)[0];
      if (!next) break;
      this.timers = this.timers.filter((x) => x !== next);
      this.t = next.at;
      next.fn();
      await flush();
    }
    this.t = end;
  }
}

const flush = async () => { for (let i = 0; i < 5; i += 1) await Promise.resolve(); };

/** A schedule whose checks answer `outcomes` in turn ("done" after them), on a fake clock, every minute. */
function scheduled(outcomes: (Outcome | "throw")[] = []) {
  const clock = new FakeClock();
  let runs = 0;
  let release: (() => void) | null = null;
  let hold = false;
  const check = async (): Promise<Outcome> => {
    runs += 1;
    if (hold) await new Promise<void>((r) => { release = r; });
    const next = outcomes.shift() ?? "done";
    if (next === "throw") throw new Error("broke");
    return next;
  };
  const schedule = new Schedule(check, () => 60_000, clock);
  return {
    clock, schedule,
    runs: () => runs,
    hold: () => { hold = true; },
    release: async () => { hold = false; release?.(); await flush(); },
  };
}

describe("the schedule", () => {
  it("checks at once, then every interval from the end of the last", async () => {
    const s = scheduled();
    s.schedule.start();
    expect(s.clock.pending).toEqual([0]);
    await s.clock.advance(0);
    expect(s.runs()).toBe(1);
    expect(s.clock.pending).toEqual([60_000]);
    await s.clock.advance(60_000);
    expect(s.runs()).toBe(2);
  });

  it("does nothing while hidden, and when shown again waits the rest of the interval", async () => {
    const s = scheduled();
    s.schedule.setVisible(false);
    s.schedule.start();
    expect(s.clock.pending).toEqual([]);
    s.schedule.setVisible(true);
    await s.clock.advance(0);
    expect(s.runs()).toBe(1);
    await s.clock.advance(20_000);
    s.schedule.setVisible(false);
    expect(s.clock.pending).toEqual([]);
    await s.clock.advance(10_000);
    s.schedule.setVisible(true);
    expect(s.clock.pending).toEqual([30_000]);
    s.schedule.setVisible(false);
    await s.clock.advance(60_000);
    s.schedule.setVisible(true);
    expect(s.clock.pending).toEqual([0]);
  });

  it("tries again soon after another check ran, then keeps the interval", async () => {
    const s = scheduled(["busy"]);
    s.schedule.start();
    await s.clock.advance(0);
    expect(s.clock.pending).toEqual([BUSY_RETRY_MS]);
    await s.clock.advance(BUSY_RETRY_MS);
    expect(s.runs()).toBe(2);
    expect(s.clock.pending).toEqual([60_000]);
  });

  it("goes on after a check that threw", async () => {
    const s = scheduled(["throw"]);
    s.schedule.start();
    await s.clock.advance(0);
    expect(s.schedule.busy).toBe(false);
    expect(s.clock.pending).toEqual([60_000]);
  });

  it("checks now on demand, never twice at once, and not before start or after stop", async () => {
    const s = scheduled();
    await s.schedule.now();
    expect(s.runs()).toBe(0);
    s.schedule.start();
    await s.clock.advance(0);
    s.hold();
    const first = s.schedule.now();
    expect(s.schedule.busy).toBe(true);
    await s.schedule.now();
    expect(s.runs()).toBe(2);
    await s.release();
    await first;
    expect(s.clock.pending).toEqual([60_000]);
    s.schedule.stop();
    expect(s.clock.pending).toEqual([]);
    await s.schedule.now();
    expect(s.runs()).toBe(2);
  });

  it("checks a new address at once, after the check of the old one ends; a new interval counts from the last", async () => {
    const s = scheduled();
    s.schedule.start();
    await s.clock.advance(0);
    await s.clock.advance(10_000);
    s.schedule.reset(false);
    expect(s.clock.pending).toEqual([50_000]);
    s.schedule.reset(true);
    expect(s.clock.pending).toEqual([0]);
    s.hold();
    await s.clock.advance(0);
    s.schedule.reset(true);
    expect(s.clock.pending).toEqual([]);
    await s.release();
    expect(s.clock.pending).toEqual([0]);
    await s.clock.advance(0);
    expect(s.runs()).toBe(3);
  });
});
