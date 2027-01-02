// What the Docker tab (views/tab.ts, frame.ts, kept.ts) keeps of what the person left: the page
// and the open log in the address, Show every container, the project, Graph or Table and the focus
// kept, and a poll that never draws the splitter, the scroll boxes or the graph anew. Each restore
// test leaves the tab (its worker is stopped) and starts a new one on the same kept values.

import { afterEach, describe, expect, it, vi } from "vitest";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";
import { backend } from "./backend.ts";
// After loadTab, which makes the test a view's worker: kept.ts declares its values as it loads.
import "./loadTab.ts";
import { readName } from "../views/kept.ts";

let shell: FakeShell;

async function open(path: string[] = [], query: Record<string, string> = {}, kept = new Map<string, unknown>(), handlers: Record<string, Handler> = backend()): Promise<void> {
  shell = new FakeShell(handlers);
  for (const [k, v] of kept) shell.kept.set(k, v);
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init("wide", path, query);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** Leaves the tab and opens it again on what it kept, at the address `path` and `query`. */
async function reopen(path: string[], query: Record<string, string> = {}, handlers: Record<string, Handler> = backend()): Promise<void> {
  shell.post({ t: "dispose" });
  await shell.settle();
  await open(path, query, new Map(shell.kept), handlers);
}

async function press(n: Node, name = "press", payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const goTab = (key: string) => press(shell.one("ui-tabs"), "select", { key });
const currentTab = (): unknown => shell.all("ui-tab").find((t) => t.props.current === true)?.props.label;
const lastMove = (): Record<string, unknown> | undefined => shell.sent("navigate").at(-1) as Record<string, unknown> | undefined;
/** Read again, as the poll reads. */
const readAgain = () => press(shell.one("ui-page-toolbar", { label: "Docker actions" }), "press", { key: "refresh" });

afterEach(async () => {
  shell.post({ t: "dispose" });
  await shell.settle();
});

describe("the address", () => {
  it("says the page shown, and the tab opens on it", async () => {
    await open();
    await goTab("connections");
    expect(lastMove()).toMatchObject({ path: ["connections"], query: {} });
    await reopen(["connections"]);
    expect(currentTab()).toBe("Connections");
    shell.one("ui-graph");
  });

  it("says the container whose log is open, which comes back open; Close drops it", async () => {
    await open();
    await press(shell.byText("ui-button", "Logs"));
    expect(lastMove()).toMatchObject({ path: ["containers"], query: { logs: "c1" } });
    await reopen(["containers"], { logs: "c1" });
    expect(shell.calls.filter((c) => c.handler === "logs").map((c) => c.args)).toEqual([{ id: "c1" }]);
    shell.one("ui-page-header", { title: "Log of shop-web-1" });
    await press(shell.one("ui-page-toolbar", { label: "Log" }), "press", { key: "close" });
    expect(lastMove()).toMatchObject({ path: ["containers"], query: {} });
    expect(shell.all("ui-splitter")).toEqual([]);
  });

  it("drops a container no longer listed from the address, silently", async () => {
    await open(["containers"], { logs: "gone" });
    expect(shell.all("ui-splitter")).toEqual([]);
    expect(shell.calls.some((c) => c.handler === "logs")).toBe(false);
    expect(lastMove()).toMatchObject({ path: ["containers"], query: {}, replace: true });
    expect(shell.sent("toast")).toEqual([]);
  });

  it("follows Back and links: another page, a log opened or closed", async () => {
    await open();
    shell.address(["containers"], { logs: "c1" });
    await shell.settle();
    shell.one("ui-page-header", { title: "Log of shop-web-1" });
    shell.address(["containers"]);
    await shell.settle();
    expect(shell.all("ui-splitter")).toEqual([]);
    shell.address(["files"]);
    await shell.settle();
    expect(currentTab()).toBe("Files");
  });
});

describe("the choices kept", () => {
  it("brings back Show every container, Table, the project and the focus", async () => {
    await open();
    const every = () => shell.one("ui-checkbox", { label: "Show every container on this machine" });
    await press(every(), "change", { checked: true });
    await goTab("connections");
    await press(shell.one("ui-graph"), "select", { id: "web" });
    await press(shell.one("ui-segmented", { label: "Show as" }), "change", { value: "table" });
    expect([shell.kept.get("containers.all"), shell.kept.get("conn.shape"), shell.kept.get("conn.focus")]).toEqual([true, "table", "web"]);
    await reopen([]);
    expect(every().props.checked).toBe(true);
    expect(shell.calls.find((c) => c.handler === "containers")?.args).toEqual({ all: true });
    await goTab("connections");
    expect(shell.all("ui-graph")).toEqual([]);
    expect(shell.one("ui-segmented", { label: "Show as" }).props.value).toBe("table");
    shell.one("ui-chip", { label: "Focus: web ✕" });
  });

  it("asks for the project kept, and falls back from a project or a service no longer there", async () => {
    const kept = new Map<string, unknown>([["conn.project", "old"], ["conn.focus", "cache"]]);
    await open(["connections"], {}, kept);
    expect(shell.calls.find((c) => c.handler === "connections")?.args).toEqual({ project: "old" });
    expect(shell.one("ui-graph").props.selected).toBeNull();
    expect([shell.kept.has("conn.project"), shell.kept.has("conn.focus")]).toEqual([false, false]);
  });

  it("never brings back Up's confirmation", async () => {
    await open(["files"]);
    await press(shell.byText("ui-button", "Up"));
    shell.one("ui-confirm", { open: true });
    await reopen(["files"]);
    expect(shell.all("ui-confirm", { open: true })).toEqual([]);
  });

  it("reads back only a name", () => {
    expect([readName("shop"), readName(""), readName(3), readName("x".repeat(201))]).toEqual(["shop", undefined, undefined, undefined]);
  });
});

describe("a poll", () => {
  it("never draws the splitter, the scroll boxes or the graph anew when what they show is the same", async () => {
    await open();
    await press(shell.byText("ui-button", "Logs"));
    const splitter = shell.one("ui-splitter");
    const boxes = shell.all("ui-scroll").map((s) => s.id);
    expect(splitter.props.keep).toBe("logs");
    expect(shell.all("ui-scroll").map((s) => s.props.keep)).toEqual(["scroll:containers", "log:c1"]);
    const sent = shell.records.length;
    await readAgain();
    expect(shell.one("ui-splitter").id).toBe(splitter.id);
    expect(shell.all("ui-scroll").map((s) => s.id)).toEqual(boxes);
    expect(shell.records.slice(sent).some((r) => r.op === "remove" && r.parent === "~")).toBe(false);
    await goTab("connections");
    const graph = shell.one("ui-graph");
    expect(graph.props.keep).toBe("graph:shop");
    await readAgain();
    expect(shell.one("ui-graph").id).toBe(graph.id);
  });
});
