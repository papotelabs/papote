// The tab list when the backend answers out of order (review round 2, A): the tab family may be
// answered outside the component's queue, so a read served before an action still pending is
// dropped, and the list is read again once the actions end; of two overlapping actions, only a
// later read says where the list is; a refused activation never undoes a later choice.

import { afterEach, describe, expect, it, vi } from "vitest";
import { backend, calls, lifecycle, list, note, page, person, shell, start, strip, tabByLabel, tabNodes, turns, type World } from "./harness.ts";

lifecycle();

/** Calls a test answers itself, each with the list it computed when called; all are answered after each test. */
type Held = { args: Record<string, unknown>; resolve: () => void; reject: (e: Error) => void };
const held: Held[] = [];
afterEach(() => { for (const h of held.splice(0)) h.resolve(); });

/** A handler whose effect on `w` and answer are made by `act` when it is called, delivered when the test says. */
function heldHandler(w: World, act: (args: Record<string, unknown>) => void = () => undefined) {
  return (args: Record<string, unknown>) => new Promise((resolve, reject) => {
    held.push({ args, resolve: () => { act(args); resolve(list(w)); }, reject });
  });
}

const reads = () => calls("page.tabs").length;
const current = () => tabNodes().find((t) => t.props.current === true)?.props.key;

/** Shows the tab again: the poller reads the list at once. */
function poll(): void {
  shell.shown(false);
  shell.shown(true);
}

describe("a read served before the action it overlaps", () => {
  it("is dropped, and the list is read again once the action ends", async () => {
    const w: World = { tabs: [person(1), person(2)], active: "t1" };
    await start(backend(w, { "page.tab_activate": heldHandler(w, (a) => { w.active = String(a.tab); }) }));
    shell.event(strip(), "select", { key: "t2" });
    await vi.waitFor(() => { expect(held).toHaveLength(1); });
    // Started after the click, served before it: the list still says t1.
    const before = reads();
    poll();
    await vi.waitFor(() => { expect(reads()).toBe(before + 1); });
    await turns();
    expect(current()).toBe("t2");
    expect(page().props.page).toEqual({ tab: 2 });
    held.shift()?.resolve();
    await vi.waitFor(() => { expect(reads()).toBe(before + 2); });
    await turns();
    expect(current()).toBe("t2");
  });
});

describe("two overlapping actions", () => {
  it("apply no answer that may be older than the other's, and read the list once both ended", async () => {
    const w: World = { tabs: [person(1), person(2), person(3)], active: "t1" };
    const closeNow = (a: Record<string, unknown>) => { w.tabs = w.tabs.filter((t) => t.id !== a.tab); return list(w); };
    // t2's close computes its list at once (t3 still there) but answers last.
    const late: { answer: unknown; resolve: (v: unknown) => void }[] = [];
    await start(backend(w, {
      "page.tab_close": (a) => {
        if (a.tab !== "t2") return closeNow(a);
        const answer = JSON.parse(JSON.stringify(closeNow(a))) as unknown;
        return new Promise((resolve) => { late.push({ answer, resolve }); held.push({ args: a, resolve: () => { resolve(answer); }, reject: () => undefined }); });
      },
    }));
    shell.event(strip(), "close", { key: "t2" });
    await vi.waitFor(() => { expect(late).toHaveLength(1); });
    shell.event(strip(), "close", { key: "t3" });
    await vi.waitFor(() => { expect(calls("page.tab_close")).toHaveLength(2); });
    await turns();
    const before = reads();
    late[0]?.resolve(late[0].answer);
    await vi.waitFor(() => { expect(reads()).toBeGreaterThan(before); });
    await turns();
    expect(tabNodes().map((t) => t.props.key)).toEqual(["t1"]);
    // The late answer, older than the other's, never drew t3 again (a poll would only hide it a second later).
    const t3Drawn = shell.records.filter((r) => r.op === "insert" && r.node.tag === "ui-tab" && r.node.props?.key === "t3");
    expect(t3Drawn).toHaveLength(1);
  });
});

describe("a refused activation", () => {
  it("does not undo a later choice of the person's", async () => {
    const w: World = { tabs: [person(1), person(2), person(3)], active: "t1" };
    await start(backend(w, { "page.tab_activate": heldHandler(w, (a) => { w.active = String(a.tab); }) }));
    shell.event(strip(), "select", { key: "t2" });
    await vi.waitFor(() => { expect(held).toHaveLength(1); });
    shell.event(strip(), "select", { key: "t1" });
    await vi.waitFor(() => { expect(held).toHaveLength(2); });
    shell.event(strip(), "select", { key: "t2" });
    await vi.waitFor(() => { expect(held).toHaveLength(3); });
    held[1]?.resolve();
    held[2]?.resolve();
    held.shift()?.reject(new Error("t2 is busy"));
    held.splice(0);
    await vi.waitFor(() => { expect(note()).toContain("t2 is busy"); });
    await turns();
    expect(current()).toBe("t2");
    expect(tabByLabel("Page 2").props.current).toBe(true);
    expect(page().props.page).toEqual({ tab: 2 });
  });
});
