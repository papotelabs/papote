// A plugin view's background activities, the shell's side (plugins/viewBackground.ts, through
// HostCalls): declared for the view's own plugin and workspace whatever the worker sent, named by
// ids of this view alone, capped per view, and ended with the view.

import { VIEW_BACKGROUND_MAX } from "@papote/plugin";
import { describe, expect, it } from "vitest";
import { BackgroundTracker } from "../src/api/backgroundTracker";
import { HostCalls, type HostPorts } from "../src/plugins/hostCalls";
import { ViewBackground } from "../src/plugins/viewBackground";
import { fakeClock, fakePorts } from "./backgroundFakes";
import { settle } from "./fakes";

const HOST: HostPorts = {
  watch: () => Promise.resolve({}),
  unwatch: () => Promise.resolve({}),
  reveal: () => Promise.resolve({ opened: "/" }),
};

function view(workspace = "dev", plugin = "wiki") {
  const p = fakePorts();
  const tracker = new BackgroundTracker(p.ports, fakeClock().deps);
  return { ...p, tracker, calls: new HostCalls(HOST, workspace, plugin, tracker) };
}

const idOf = (answer: unknown) => (answer as { id: string }).id;

describe("a view's background activities", () => {
  it("are declared for the view's own plugin and workspace, with the checked fields alone", async () => {
    const v = view();
    const answer = await v.calls.call("papote:background.begin", {
      label: "Indexing the wiki",
      detail: "pages/",
      estimate: { remainingMs: 4000.4 },
      progress: 3,
      // What a worker may not choose.
      plugin: "git",
      workspace: "diet",
      part: "app",
      id: "bg_other",
    });
    expect(answer).toEqual({ id: "b1" });
    expect(v.of("begin").map((s) => s.params)).toEqual([
      { workspace: "dev", plugin: "wiki", label: "Indexing the wiki", detail: "pages/", estimate: { remainingMs: 4000 }, progress: 1 },
    ]);
  });

  it("change and end by the view's own id, never the server's", async () => {
    const v = view();
    const id = idOf(await v.calls.call("papote:background.begin", { label: "Syncing" }));
    v.sent[0]?.resolve({ id: "bg_77" });
    await settle();
    await v.calls.call("papote:background.update", { id, progress: 0.5, detail: null, plugin: "git" });
    expect(v.of("update").map((s) => s.params)).toEqual([{ id: "bg_77", progress: 0.5, detail: null }]);
    await expect(v.calls.call("papote:background.update", { id: "bg_77", progress: 1 })).rejects.toThrow("no such background activity");
    await v.calls.call("papote:background.end", { id });
    // Ending it twice, or one that never was, is no error.
    await v.calls.call("papote:background.end", { id });
    await v.calls.call("papote:background.end", { id: "b99" });
    expect(v.of("end").map((s) => s.params)).toEqual([{ id: "bg_77" }]);
    await expect(v.calls.call("papote:background.update", { id, progress: 1 })).rejects.toThrow("no such background activity");
  });

  it("refuses arguments that do not read, before anything is sent", async () => {
    const v = view();
    await expect(v.calls.call("papote:background.begin", {})).rejects.toThrow("label");
    await expect(v.calls.call("papote:background.begin", { label: "  " })).rejects.toThrow("label");
    await expect(v.calls.call("papote:background.begin", { label: "x", progress: "half" })).rejects.toThrow("progress");
    await expect(v.calls.call("papote:background.begin", { label: "x", detail: null })).rejects.toThrow("detail");
    await expect(v.calls.call("papote:background.begin", { label: "x", estimate: { remainingMs: 1, endAt: 2 } })).rejects.toThrow("estimate");
    await expect(v.calls.call("papote:background.end", {})).rejects.toThrow("id");
    await expect(v.calls.call("papote:background.pause", { id: "b1" })).rejects.toThrow("unknown host call");
    expect(v.sent).toEqual([]);
    const id = idOf(await v.calls.call("papote:background.begin", { label: "x" }));
    await expect(v.calls.call("papote:background.update", { id, estimate: 5 })).rejects.toThrow("estimate");
    await expect(v.calls.call("papote:background.update", { id, label: "" })).rejects.toThrow("label");
  });

  it("caps what one view runs at once; ending one makes room", async () => {
    const v = view();
    const ids: string[] = [];
    for (let i = 0; i < VIEW_BACKGROUND_MAX; i++) ids.push(idOf(await v.calls.call("papote:background.begin", { label: `job ${String(i)}` })));
    await expect(v.calls.call("papote:background.begin", { label: "one more" })).rejects.toThrow(`at most ${String(VIEW_BACKGROUND_MAX)}`);
    expect(v.of("begin")).toHaveLength(VIEW_BACKGROUND_MAX);
    await v.calls.call("papote:background.end", { id: ids[0] });
    await v.calls.call("papote:background.begin", { label: "one more" });
    expect(v.of("begin")).toHaveLength(VIEW_BACKGROUND_MAX + 1);
    // Another view of the same plugin has its own count and its own ids.
    const other = new HostCalls(HOST, "dev", "wiki", v.tracker);
    expect(await other.call("papote:background.begin", { label: "elsewhere" })).toEqual({ id: "b1" });
    await expect(other.call("papote:background.update", { id: ids[1], progress: 1 })).rejects.toThrow("no such background activity");
  });

  it("end with the view: what ran, and the answer of a begin still on its way", async () => {
    const v = view();
    await v.calls.call("papote:background.begin", { label: "answered" });
    await v.calls.call("papote:background.begin", { label: "on its way" });
    v.sent[0]?.resolve({ id: "bg_1" });
    await settle();
    v.calls.end();
    expect(v.of("end").map((s) => s.params)).toEqual([{ id: "bg_1" }]);
    v.sent[1]?.resolve({ id: "bg_2" });
    await settle();
    expect(v.of("end").map((s) => s.params)).toEqual([{ id: "bg_1" }, { id: "bg_2" }]);
    expect(v.tracker.running).toBe(0);
    await expect(v.calls.call("papote:background.begin", { label: "too late" })).rejects.toThrow("ended");
    expect(v.of("begin")).toHaveLength(2);
  });

  it("are refused where the shell gave the view no tracker", async () => {
    const bare = new HostCalls(HOST, "dev", "wiki");
    await expect(bare.call("papote:background.begin", { label: "x" })).rejects.toThrow("unknown host call");
    bare.end();
    expect(ViewBackground.handles("papote:background.begin")).toBe(true);
    expect(ViewBackground.handles("papote:watch")).toBe(false);
  });
});
