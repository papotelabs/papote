// A long `call` with `onProgress` (wiki: Plugin runtime, "Long handler calls"): the view asks with
// `progress: true`, hears each `call-progress` of that call in order before it settles, and
// nothing once it settled or the view went away. Without `onProgress`, the call is as before.

import { describe, expect, it, vi } from "vitest";
import type { CallProgress, ShellMessage } from "../src/protocol";
import { CallError, createView } from "../src/view/view";
import { fakePort } from "./fakePort";

describe("call with onProgress", () => {
  it("asks for progress, runs onProgress for each report in order, then resolves", async () => {
    const { port, posted, shell } = fakePort();
    const v = createView(port);
    const seen: CallProgress[] = [];
    const call = v.call<{ done: boolean }>("index", { root: "src" }, { onProgress: (p) => { seen.push(p); } });
    expect(posted).toEqual([{ t: "call", id: 1, handler: "index", args: { root: "src" }, progress: true }]);
    shell({ t: "call-progress", id: 1, progress: 1, total: 3 });
    shell({ t: "call-progress", id: 1, progress: 2, total: 3, message: "Reading b.rs" });
    shell({ t: "call-progress", id: 1, progress: 3 });
    expect(seen).toEqual([{ progress: 1, total: 3 }, { progress: 2, total: 3, message: "Reading b.rs" }, { progress: 3 }]);
    shell({ t: "result", id: 1, ok: true, value: { done: true } });
    await expect(call).resolves.toEqual({ done: true });
  });

  it("sends no progress flag without onProgress, and ignores reports for that call", async () => {
    const { port, posted, shell } = fakePort();
    const v = createView(port);
    const call = v.call("roll", {}, {});
    expect(posted).toEqual([{ t: "call", id: 1, handler: "roll", args: {} }]);
    expect(posted[0]).not.toHaveProperty("progress");
    shell({ t: "call-progress", id: 1, progress: 1 });
    shell({ t: "result", id: 1, ok: true, value: 4 });
    await expect(call).resolves.toBe(4);
  });

  it("forgets the route once answered or failed: a late report runs nothing", async () => {
    const { port, shell } = fakePort();
    const v = createView(port);
    const onProgress = vi.fn();
    const ok = v.call("a", {}, { onProgress });
    const failed = v.call("b", {}, { onProgress });
    shell({ t: "result", id: 1, ok: true, value: null });
    shell({ t: "result", id: 2, ok: false, error: { code: 1, message: "no" } });
    shell({ t: "call-progress", id: 1, progress: 1 });
    shell({ t: "call-progress", id: 2, progress: 1 });
    await ok;
    await expect(failed).rejects.toBeInstanceOf(CallError);
    expect(onProgress).not.toHaveBeenCalled();
  });

  it("runs nothing after dispose, and the call rejects as disposed", async () => {
    const { port, shell } = fakePort();
    const v = createView(port);
    const onProgress = vi.fn();
    const call = v.call("a", {}, { onProgress });
    shell({ t: "dispose" });
    shell({ t: "call-progress", id: 1, progress: 1 });
    await expect(call).rejects.toMatchObject({ code: "disposed" });
    expect(onProgress).not.toHaveBeenCalled();
  });

  it("drops a badly made report and keeps only the fields that read", () => {
    const { port, shell } = fakePort();
    const v = createView(port);
    const seen: CallProgress[] = [];
    void v.call("a", {}, { onProgress: (p) => { seen.push(p); } });
    const bad = (m: unknown) => { shell(m as ShellMessage); };
    bad({ t: "call-progress", id: 1, progress: -1 });
    bad({ t: "call-progress", id: 1, progress: "1" });
    bad({ t: "call-progress", id: 1, progress: Number.POSITIVE_INFINITY });
    bad({ t: "call-progress", id: 1, progress: 2, total: "3", message: 7, extra: true });
    expect(seen).toEqual([{ progress: 2 }]);
  });

  it("fails the view when onProgress throws, as a handler's throw does", () => {
    const { port, posted, shell } = fakePort();
    const v = createView(port);
    void v.call("a", {}, { onProgress: () => { throw new Error("bad draw"); } });
    shell({ t: "call-progress", id: 1, progress: 1 });
    expect(posted.at(-1)).toEqual({ t: "error", code: "exception", message: "bad draw" });
  });
});
