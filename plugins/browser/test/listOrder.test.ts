// Which tab-list answers apply when the backend answers out of order (views/listOrder.ts).

import { describe, expect, it } from "vitest";
import { FRESH_TRIES, freshRead, listOrder } from "../views/listOrder.ts";

const made = () => {
  let rereads = 0;
  const order = listOrder(() => { rereads += 1; });
  return { order, rereads: () => rereads };
};

describe("a read that must be fresh", () => {
  it("waits for the action pending, reads again when dropped, and gives up after a few tries", async () => {
    const { order } = made();
    const a = order.begin();
    const answers: ("applied" | "failed" | "dropped")[] = ["dropped", "applied"];
    let reads = 0;
    const read = () => { reads += 1; return Promise.resolve(answers.shift() ?? "dropped"); };
    const got = freshRead(order, read);
    await Promise.resolve();
    expect(reads).toBe(0); // not before the action ends
    order.end(a, true);
    expect(await got).toBe(true);
    expect(reads).toBe(2);
    expect(await freshRead(order, () => Promise.resolve("failed"))).toBe(false);
    reads = 0;
    expect(await freshRead(order, read)).toBe(false);
    expect(reads).toBe(FRESH_TRIES);
  });
});

describe("a read of the list", () => {
  it("applies when no action was pending nor started since", () => {
    const { order, rereads } = made();
    expect(order.fresh(order.read())).toBe(true);
    expect(rereads()).toBe(0);
  });

  it("is dropped when it overlapped an action, and the list is read again once the action ended", () => {
    const { order, rereads } = made();
    const n = order.begin();
    const during = order.read();
    expect(order.fresh(during)).toBe(false);
    expect(rereads()).toBe(0);
    expect(order.end(n, true)).toBe(true);
    expect(rereads()).toBe(1);
  });

  it("is dropped when an action started after it, and read again at once if that action already ended", () => {
    const { order, rereads } = made();
    const before = order.read();
    order.end(order.begin(), true);
    expect(order.fresh(before)).toBe(false);
    expect(rereads()).toBe(1);
  });
});

describe("overlapping actions", () => {
  it("apply neither answer, whatever their order, and read the list once, when both ended", () => {
    const { order, rereads } = made();
    const a = order.begin();
    const b = order.begin();
    expect(order.end(b, true)).toBe(false);
    expect(rereads()).toBe(0);
    expect(order.end(a, true)).toBe(false);
    expect(rereads()).toBe(1);
  });

  it("read nothing again after failures alone", () => {
    const { order, rereads } = made();
    const a = order.begin();
    const b = order.begin();
    order.end(a, false);
    order.end(b, false);
    expect(rereads()).toBe(0);
    // A lone action's answer applies.
    expect(order.end(order.begin(), true)).toBe(true);
  });
});
