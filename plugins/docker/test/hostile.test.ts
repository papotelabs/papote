// Hostile input to the Docker tab: names with control and bidirectional characters, answers of
// another shape or garbage, a docker that fails, huge lists, and the other branches of the tab
// (the engine, compose up, the scan, the table). No shell, no engine: a stand-in backend.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { asConnections, asContainers, asFiles, asAction, asActions, asLogLines, asSettings, asUps, plain } from "../views/answers.ts";
import { mermaid, type Link } from "../views/model.ts";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";
import "./loadTab.ts";

let shell: FakeShell;

const ESC = String.fromCharCode(27);
const RLO = String.fromCodePoint(0x202e);
const NASTY = `web${ESC}[2J${RLO}gnp.exe`;

const container = (over: Record<string, unknown> = {}) => ({
  id: "c1", name: "shop-web-1", image: "web:1", state: "running", status: "Up 2 minutes", ports: "8080->80",
  composeProject: "shop", service: "web", health: null, inProject: true, ...over,
});

function backend(overrides: Record<string, Handler> = {}): Record<string, Handler> {
  return {
    settings: () => ({ refreshSeconds: 300, scanSeconds: 20, sharedCallers: 2, logLines: 200 }),
    files: () => ({ dockerfiles: [], composeFiles: [], problems: [] }),
    containers: () => ({ state: "available", containers: [container()] }),
    upRuns: () => [],
    actions: () => [],
    scanState: () => [],
    logs: () => ({ lines: [] }),
    connections: () => ({ state: "available", projects: ["shop"], project: "shop", services: [], links: [], notes: [], scan: null }),
    ...overrides,
  };
}

async function start(handlers: Record<string, Handler> = backend()): Promise<void> {
  shell = new FakeShell(handlers);
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init();
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function press(n: Node, name = "press", payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** Opens a tab of the head. */
const goTab = (key: string) => press(shell.one("ui-tabs"), "select", { key });
/** The toasts the tab sent, in order. */
const toasts = () => shell.sent("toast") as { id?: string; text: string; tone?: string; cause?: string }[];
/** Chooses how the connections are shown. */
const showAs = (value: string) => press(shell.one("ui-segmented", { label: "Show as" }), "change", { value });

type Item = { key: string; label: string };
const itemsOf = (bar: Node): Item[] => (bar.props.items ?? []) as Item[];
/** The header and page actions shown, by label. */
const actionLabels = (): string[] => shell.all("ui-page-toolbar").flatMap(itemsOf).map((i) => i.label);
/** Presses the one header or page action labelled `label`. */
async function act(label: string): Promise<void> {
  const bars = shell.all("ui-page-toolbar").filter((b) => itemsOf(b).some((i) => i.label === label));
  if (bars.length !== 1) throw new Error(`${bars.length} actions "${label}"`);
  const bar = bars[0] as Node;
  await press(bar, "press", { key: itemsOf(bar).find((i) => i.label === label)?.key });
}

/** Opens the Connections view and waits until its first answer is drawn (a slow machine needs more than one turn). */
async function openConnections(): Promise<void> {
  await goTab("connections");
  for (let turn = 0; turn < 20 && shell.all("ui-spinner").length > 0; turn += 1) await shell.settle();
}

// The tab schedules its next read seconds ahead: a timer left from one test would draw into the next shell.
const realSetTimeout = globalThis.setTimeout;
let scheduled: ReturnType<typeof setTimeout>[] = [];

beforeEach(() => {
  vi.useRealTimers();
  globalThis.setTimeout = ((fn: () => void, ms?: number, ...rest: unknown[]) => {
    const timer = realSetTimeout(fn, ms, ...rest);
    if ((ms ?? 0) >= 1000) scheduled.push(timer);
    return timer;
  }) as typeof setTimeout;
});

afterEach(() => {
  for (const timer of scheduled) clearTimeout(timer);
  scheduled = [];
  globalThis.setTimeout = realSetTimeout;
});

describe("plain", () => {
  it("turns control, bidirectional and zero-width characters into a space and keeps tab and text", () => {
    expect(plain(NASTY)).toBe("web [2J gnp.exe");
    expect(plain("a\tb")).toBe("a\tb");
    expect(plain(`a${String.fromCodePoint(0x200b)}b${String.fromCodePoint(0xfeff)}c${String.fromCodePoint(0x2066)}`)).toBe("a b c ");
    expect(plain("naïve 名前")).toBe("naïve 名前");
  });
});

describe("the answers' checks", () => {
  it("refuses an answer of another shape instead of throwing", () => {
    for (const garbage of [null, undefined, 5, "x", [], [1], { state: 7 }, { state: "nope" }]) {
      expect(asContainers(garbage)).toBeNull();
      expect(asConnections(garbage)).toBeNull();
    }
    expect(asFiles(null)).toBeNull();
    expect(asUps({})).toBeNull();
    expect(asLogLines({ lines: "x" })).toBeNull();
    expect(asAction(7)).toBeNull();
    expect(asAction({ kind: "rm", state: "running" })).toBeNull();
    expect(asActions({})).toBeNull();
  });

  it("keeps what is well formed of a half-wrong answer", () => {
    const answer = asContainers({ state: "available", containers: [null, 3, { name: "no id" }, { id: "a", name: 4, ports: {} }, { id: "b", name: "ok", inProject: "yes" }] });
    expect(answer).toEqual({
      state: "available",
      containers: [
        { id: "a", name: "a", image: "", state: "", status: "", ports: "", composeProject: "", service: "", health: null, inProject: false },
        { id: "b", name: "ok", image: "", state: "", status: "", ports: "", composeProject: "", service: "", health: null, inProject: false },
      ],
    });
    expect(asContainers({ state: "missing" })).toEqual({ state: "missing", command: "", message: "" });
    expect(asContainers({ state: "unavailable", message: 3 })).toEqual({ state: "unavailable", message: "" });
  });

  it("reads the files, runs and links defensively", () => {
    const files = asFiles({
      dockerfiles: [{ path: "Dockerfile", stages: [{ image: "x", name: 1 }, null], exposes: [80, "81"] }, { path: 3 }],
      composeFiles: [{ path: "c.yml", services: [{ name: "__proto__", line: Number.NaN }, { line: 1 }] }, "x"],
      problems: ["p", 2],
    });
    expect(files).toEqual({
      dockerfiles: [{ path: "Dockerfile", stages: [{ image: "x", name: null }], exposes: ["81"] }],
      composeFiles: [{ path: "c.yml", services: [{ name: "__proto__", line: 0, image: null, build: null, dockerfile: null }] }],
      problems: ["p"],
    });
    // `noticed` is true only when the backend says so.
    expect(asUps([{ file: "a", endedAt: 5, noticed: "yes" }, { file: 2 }, null])).toEqual([{ file: "a", state: "", startedAt: 0, endedAt: 5, output: "", message: null, noticed: false }]);
    const connections = asConnections({
      state: "available", projects: ["a", 1], project: 3, services: [{ name: "web" }, {}],
      links: [{ from: "a", to: "b", source: "__proto__", port: 1.5, keys: ["K"] }, { from: "a" }], notes: [], scan: { state: "running", passes: Number.NaN },
    });
    expect(connections).toMatchObject({
      projects: ["a"], project: null, services: [{ name: "web", image: null, state: null, health: null }],
      links: [{ from: "a", to: "b", source: "env", port: null, keys: ["K"] }], scan: { state: "running", passes: 0 },
    });
    expect(asLogLines({ lines: [{ text: "a" }, { stream: "stderr", text: 2 }, 5] })).toEqual([{ stream: "stdout", text: "a" }, { stream: "stderr", text: "" }]);
  });

  it("clamps the settings, a refresh of zero would read the engine in a loop", () => {
    const defaults = { refreshSeconds: 10, scanSeconds: 20, sharedCallers: 6, logLines: 200 };
    expect(asSettings({ refreshSeconds: 0, scanSeconds: Number.NaN, sharedCallers: -4, logLines: 1e12 }, defaults)).toEqual({ refreshSeconds: 2, scanSeconds: 20, sharedCallers: 0, logLines: 5000 });
    expect(asSettings("x", defaults)).toBe(defaults);
    expect(asSettings({ refreshSeconds: "5", scanSeconds: Infinity }, defaults)).toEqual(defaults);
  });
});

describe("a container named by its author", () => {
  it("is drawn with its control and bidirectional characters made harmless", async () => {
    await start(backend({ containers: () => ({ state: "available", containers: [container({ name: NASTY, image: `img${RLO}`, status: `Up${ESC}[0m`, health: "starting" })] }) }));
    const text = shell.text();
    expect(text).toContain("web [2J gnp.exe");
    expect(text).not.toContain(ESC);
    expect(text).not.toContain(RLO);
    expect(shell.all("ui-status").some((b) => b.props.state === "pending")).toBe(true);
  });

  it("is sent as it is to start, stop and logs when it leads with a dash: the backend checks it against the workspace's list", async () => {
    const dashed = container({ id: "--all", name: "--all", state: "exited" });
    await start(backend({
      containers: () => ({ state: "available", containers: [dashed] }),
      start: () => ({ kind: "start", ids: ["--all"], state: "running", startedAt: 1, endedAt: null, message: "Starting 1 container…" }),
      logs: () => ({ lines: [{ stream: "stdout", text: `${ESC}[31mred${RLO}` }] }),
    }));
    await press(shell.byText("ui-button", "Start"));
    await press(shell.byText("ui-button", "Logs"));
    expect(shell.calls.filter((c) => c.handler !== "settings").map((c) => [c.handler, c.args])).toContainEqual(["start", { ids: ["--all"] }]);
    expect(shell.one("ui-page-header", { title: "Log of --all" })).toBeTruthy();
    expect(shell.text()).not.toContain(ESC);
  });

  it("shows 2000 containers without losing the way to act on them", async () => {
    const many = Array.from({ length: 2000 }, (_, n) => container({ id: `c${n}`, name: `c${n}`, state: n % 2 ? "exited" : "running" }));
    await start(backend({ containers: () => ({ state: "available", containers: many }), stop: () => ({ kind: "stop", ids: [], state: "running", startedAt: 1, endedAt: null, message: null }) }));
    expect(shell.all("ui-table-row")).toHaveLength(2000);
    await act("Stop the 1,000 running");
    expect(shell.calls.find((c) => c.handler === "stop")?.args.ids).toHaveLength(1000);
  });
});

describe("a docker that fails", () => {
  it("tells a call that throws in a toast, its words made harmless, never in the layout", async () => {
    await start(backend({ containers: () => { throw new Error(`boom${ESC}[2J${RLO}`); } }));
    expect(toasts().map((t) => [t.id, t.text, t.tone])).toEqual([["docker-read-containers", "Could not read the containers: boom [2J ", "danger"]]);
    expect(shell.text()).not.toContain("boom");
    expect(shell.all("ui-callout")).toEqual([]);
    expect(shell.one("ui-empty").props.title).toBe("Containers not loaded");
  });

  it.each([null, "garbage", 7, [], { state: "weird" }, { containers: 3 }])("treats the answer %j of another shape as a failure, not a throw", async (answer) => {
    await start(backend({ containers: () => answer }));
    expect(toasts().map((t) => t.text)).toEqual(["Could not read the containers: The backend's answer to containers was not what the tab expects."]);
  });

  it("treats a list of containers that is not an array as an empty one", async () => {
    await start(backend({ containers: () => ({ state: "available", containers: "x" }) }));
    expect(shell.one("ui-empty").props.title).toBe("No container");
  });

  it("keeps the default settings when the settings call fails", async () => {
    await start(backend({ settings: () => { throw new Error("no"); } }));
    expect(shell.text()).toContain("shop-web-1");
  });

  it("tells a refused start by the container it was for, and Docker's words", async () => {
    await start(backend({ containers: () => ({ state: "available", containers: [container({ state: "exited" })] }), start: () => { throw new Error("denied"); } }));
    await press(shell.byText("ui-button", "Start"));
    expect(toasts().map((t) => [t.id, t.text, t.cause])).toEqual([["docker-action-start", "Starting shop-web-1 failed: denied", "denied"]]);
  });

  it("tells a failing log read, and the pane says the log is not loaded, with Retry", async () => {
    let fails = true;
    await start(backend({ logs: () => { if (fails) throw new Error("gone"); return { lines: [{ stream: "stdout", text: "back" }] }; } }));
    await press(shell.byText("ui-button", "Logs"));
    expect(toasts().map((t) => t.text)).toEqual(["Reading the log of shop-web-1 failed: gone"]);
    expect(shell.text()).toContain("Log not loaded");
    fails = false;
    await press(shell.byText("ui-button", "Retry"));
    expect(shell.text()).toContain("back");
    expect(shell.text()).not.toContain("Log not loaded");
  });
});

describe("the engine and compose up", () => {
  it("offers to start a stopped engine, then waits for it", async () => {
    let state = "unavailable";
    await start(backend({
      containers: () => (state === "unavailable" ? { state, message: `stopped${ESC}` } : { state: "available", containers: [] }),
      engineStart: () => { state = "available"; return { kind: "engineStart", ids: [], state: "running", startedAt: 1, endedAt: null, message: "starting" }; },
    }));
    expect(shell.one("ui-empty").props.title).toBe("Docker is not running");
    await act("Start engine");
    expect(shell.calls.some((c) => c.handler === "engineStart")).toBe(true);
    expect(shell.all("ui-empty").map((e) => e.props.title)).toEqual(["No container"]);
  });

  it("asks before it stops the engine, and a cancel stops nothing", async () => {
    await start(backend({ engineStop: () => ({ kind: "engineStop", ids: [], state: "running", startedAt: 1, endedAt: null, message: "stopping" }) }));
    await act("Stop engine");
    expect(shell.all("ui-confirm")).toHaveLength(1);
    await press(shell.one("ui-confirm"), "close", { reason: "button" });
    expect(shell.all("ui-confirm")).toEqual([]);
    expect(shell.calls.some((c) => c.handler === "engineStop")).toBe(false);
    await act("Stop engine");
    await press(shell.one("ui-confirm"), "confirm");
    expect(shell.calls.some((c) => c.handler === "engineStop")).toBe(true);
  });

  it("points a missing program to the setting or to Detect again", async () => {
    await start(backend({ containers: () => ({ state: "missing", command: "docker", message: "the Docker command setting names another program" }) }));
    expect(shell.all("ui-link")).toHaveLength(1);
    expect(actionLabels()).not.toContain("Start engine");
  });

  it("brings a compose file up, shows the end of its output, and refuses nothing hostile", async () => {
    const run = { file: "-f", state: "failed", startedAt: 1, endedAt: 2, output: `one${ESC}\ntwo`, message: `no${RLO}` };
    let runs: unknown[] = [];
    await start(backend({
      files: () => ({ dockerfiles: [], composeFiles: [{ path: "-f", services: [{ name: "a", line: 1, image: `x${RLO}` }, { name: "b", line: 2, build: "./b", dockerfile: "D" }, { name: "c", line: 3 }] }], problems: [`bad${ESC}`] }),
      up: () => { runs = [run]; return run; },
      upRuns: () => runs,
    }));
    await goTab("files");
    expect(shell.text()).toContain("built from ./b (D)");
    await press(shell.byText("ui-button", "Up"));
    await press(shell.one("ui-confirm", { open: true }), "confirm");
    expect(shell.calls.find((c) => c.handler === "up")?.args).toEqual({ file: "-f" });
    expect(shell.text()).toContain("compose up -f");
    expect(shell.all("ui-status").some((b) => b.props.state === "failed")).toBe(true);
    // Failed at once: told once by the read after it; its cause stays out of the layout.
    expect(toasts().map((t) => t.text)).toEqual(["Bringing up -f failed: no"]);
    expect(shell.all("ui-text", { tone: "danger" })).toEqual([]);
  });

  it("says there are no Docker files", async () => {
    await start();
    await goTab("files");
    expect(shell.one("ui-empty").props.title).toBe("No Docker files");
  });
});

describe("the Connections view", () => {
  const services = [{ name: "web", image: "w", state: "running" }, { name: "db", state: "exited", health: null }, { name: `z${RLO}z` }, { name: "x" }];
  const links = [
    { from: "web", to: "db", source: "observed", port: 5432, keys: [] },
    { from: "x", to: "db", source: "dependsOn", port: null, keys: ["A"] },
    { from: "y", to: "db", source: "env", port: null, keys: [] },
  ];
  const available = (over: Record<string, unknown> = {}) => ({
    state: "available", projects: ["shop", "other"], project: "shop", services, links, notes: [`note${ESC}`], scan: null, ...over,
  });

  it("shows a missing engine as the not-set-up state, in the tab's words and with its one link", async () => {
    await start(backend({ connections: () => ({ state: "missing", message: "no program" }) }));
    await openConnections();
    expect(shell.one("ui-empty").props.title).toBe("Docker is not set up");
    expect(shell.all("ui-link")).toHaveLength(1);
  });

  it("draws the table with the shared services, and the running scan with its stop", async () => {
    const scan = { project: "shop", state: "running", method: "netns", passes: 1, until: 5, notes: ["n"], message: "m" };
    await start(backend({ connections: () => available({ scan }), scanStop: () => ({}), scan: () => ({}) }));
    await openConnections();
    await showAs("table");
    expect(shell.text()).toContain("shared · 3 callers");
    expect(shell.text()).toContain("seen by the scan");
    expect(shell.text()).toContain("scan running · 1 pass · per container");
    await press(shell.one("ui-page-toolbar", { label: "Connections" }), "press", { key: "stop" });
    expect(shell.calls.some((c) => c.handler === "scanStop")).toBe(true);
  });

  it("switches project, and focuses then unfocuses a service", async () => {
    await start(backend({ connections: () => available() }));
    await openConnections();
    await press(shell.one("ui-segmented", { label: "Project" }), "change", { value: "other" });
    expect(shell.calls.filter((c) => c.handler === "connections").at(-1)?.args).toEqual({ project: "other" });
    const graph = shell.one("ui-graph");
    await press(graph, "select", { id: "web" });
    await press(shell.one("ui-graph"), "select", { id: "web" });
    expect(shell.one("ui-graph").props.selected).toBeNull();
    await showAs("table");
    await showAs("graph");
  });

  it("closes the Mermaid dialog", async () => {
    await start(backend({ connections: () => available() }));
    await openConnections();
    await act("Copy as Mermaid…");
    await press(shell.byText("ui-button", "Close"));
    expect(shell.all("ui-dialog")).toEqual([]);
  });

  it("says when no project has containers, and when no link is known", async () => {
    await start(backend({ connections: () => available({ project: null, projects: [] }) }));
    await openConnections();
    expect(shell.all("ui-graph")).toEqual([]);
    await start(backend({ connections: () => available({ links: [], scan: { state: "failed", passes: 2, method: "x" } }) }));
    await openConnections();
    await showAs("table");
    expect(shell.one("ui-empty").props.title).toBe("No link known");
    expect(shell.all("ui-status").some((b) => b.props.state === "failed")).toBe(true);
  });
});

describe("the Mermaid text", () => {
  const link: Link = { from: "a", to: "b", source: "env", port: null, keys: [] };

  it("cannot be made to start a line of its own by a name", () => {
    const text = mermaid([`a"\nclick a call evil()`, "end", "é"], [link, link]);
    expect(text.split("\n").filter((l) => l.startsWith("click"))).toEqual([]);
    expect(text.split("\n")).toHaveLength(5);
  });
});
