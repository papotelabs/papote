import { describe, expect, it } from "vitest";
import { CallError, createView } from "../src/view/view";
import { fakePort } from "./fakePort";

describe("what a view may build", () => {
  it("lists only the events that have a handler", () => {
    const { port } = fakePort();
    const v = createView(port);
    const button = v.el("ui-button", {}, ["Go"], { press: undefined, focus: () => undefined });
    expect(button.events).toEqual(["focus"]);
    expect(v.el("ui-button", {}, [], { press: undefined }).events).toEqual([]);
  });

  it("refuses a node inserted twice, or inserted after it was given to el", () => {
    const { port } = fakePort();
    const v = createView(port);
    const row = v.el("ui-row");
    const child = v.el("ui-text");
    v.insert(row, 0, child);
    expect(() => v.insert(row, 1, child)).toThrow(/already in the view/);
    const kept = v.el("ui-text");
    v.el("ui-stack", {}, [kept]);
    expect(() => v.insert(row, 1, kept)).toThrow(/already in the view/);
    expect(() => v.el("ui-stack", {}, [kept])).toThrow(/already in the view/);
  });
});

describe("calls at dispose", () => {
  it("rejects a call still waiting when the view goes away, and any made after", async () => {
    const { port, posted, shell } = fakePort();
    const v = createView(port);
    const waiting = v.call("history");
    shell({ t: "dispose" });
    const error: unknown = await waiting.catch((e: unknown) => e);
    expect(error).toBeInstanceOf(CallError);
    expect(error).toMatchObject({ code: "disposed" });
    await expect(v.call("history")).rejects.toMatchObject({ code: "disposed" });
    expect(posted.filter((m) => m.t === "call")).toHaveLength(1);
    // An answer that comes late settles nothing.
    shell({ t: "result", id: 1, ok: true, value: 1 });
  });
});
