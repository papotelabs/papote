// A write of the Review screen's address the shell dropped (views/reviewAddress.ts): the shell says
// nothing of a navigation above its limit, so the write is given up when it was not told back in
// `LOST_MS`, by a timer and not by the next thing that happens to the screen. The file that waited
// is then written; when none waited, the file of the write dropped is written again, once.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { FakeShell } from "./fakeShell.ts";
import type { FollowedAddress } from "../views/reviewAddress.ts";
import type { ReviewTarget } from "../views/reviewModel.ts";

const TARGET: ReviewTarget = { source: { kind: "branches", base: "main", head: "feature/x" }, folder: null };

let shell: FakeShell;
let address: FollowedAddress;
let lost = 0;

/** The files written into the address, in order. */
const written = (): string[] => shell.sent("navigate").map((m) => ((m as { path?: string[] }).path ?? []).join("/"));

beforeEach(async () => {
  vi.useFakeTimers();
  shell = new FakeShell();
  shell.install();
  vi.resetModules();
  const module = await import("../views/reviewAddress.ts");
  address = new module.FollowedAddress();
  lost = module.LOST_MS;
});

afterEach(() => {
  vi.useRealTimers();
});

describe("a write of the Review screen's address the shell dropped", () => {
  it("is given up after a time, and the file that waited is written then", () => {
    address.want(TARGET, "b.ts");
    address.want(TARGET, "c.ts");
    vi.advanceTimersByTime(lost - 1);
    expect(written()).toEqual(["b.ts"]);
    vi.advanceTimersByTime(1);
    expect(written()).toEqual(["b.ts", "c.ts"]);
    // That one is told back: nothing more is written.
    address.told(true, "c.ts", "c.ts");
    vi.advanceTimersByTime(lost * 5);
    expect(written()).toEqual(["b.ts", "c.ts"]);
  });

  it("is written again when nothing waited, once and no more", () => {
    address.want(TARGET, "b.ts");
    vi.advanceTimersByTime(lost);
    expect(written()).toEqual(["b.ts", "b.ts"]);
    // The second is dropped too: the screen does not go on writing.
    vi.advanceTimersByTime(lost * 10);
    expect(written()).toEqual(["b.ts", "b.ts"]);
    expect(vi.getTimerCount()).toBe(0);
    // The next file shown is written as any other.
    address.want(TARGET, "c.ts");
    expect(written()).toEqual(["b.ts", "b.ts", "c.ts"]);
  });

  it("is not given up once it was told back, nor once the screen was left", () => {
    address.want(TARGET, "b.ts");
    address.told(true, "b.ts", "b.ts");
    expect(vi.getTimerCount()).toBe(0);
    vi.advanceTimersByTime(lost * 3);
    expect(written()).toEqual(["b.ts"]);
    address.want(TARGET, "c.ts");
    address.forget();
    expect(vi.getTimerCount()).toBe(0);
    vi.advanceTimersByTime(lost * 3);
    expect(written()).toEqual(["b.ts", "c.ts"]);
  });

  it("is not written again over the address of a link that came meanwhile", () => {
    address.want(TARGET, "b.ts");
    // A link to d.ts while the screen shows b.ts: it is being read, and the address is the link's.
    address.told(true, "d.ts", "b.ts");
    vi.advanceTimersByTime(lost * 3);
    expect(written()).toEqual(["b.ts"]);
    // The screen then shows the link's file, which the address names already.
    address.want(TARGET, "d.ts");
    expect(written()).toEqual(["b.ts"]);
  });
});
