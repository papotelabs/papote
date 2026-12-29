// The Log tab (views/log.ts) against a stand-in shell and backend: the `ui-log` it places, the
// lines it appends through `logAppender`, the backend calls of the ticker and the flood (whose lines
// the shell routes past the view), its Clear, what it says of the widget's events, and its links.

import type { ToolbarItem } from "@papote/plugin/view";
import { describe, expect, it, vi } from "vitest";
import { buildSteps } from "../views/logBuild.ts";
import { FakeShell, type Node } from "./fakeShell.ts";

const SLOT = "shell.tab";
const wait = (ms: number) => new Promise((done) => setTimeout(done, ms));

let shell: FakeShell;
/** The stand-in backend's ticker. */
let ticker = { on: false, line: 0 };

async function start(size = "regular", running = { on: false, line: 0 }): Promise<void> {
  ticker = { ...running };
  shell = new FakeShell({
    "log.ticker.state": () => ticker,
    "log.ticker.start": () => (ticker = { ...ticker, on: true }),
    "log.ticker.stop": () => (ticker = { ...ticker, on: false }),
    "log.flood": (args) => ({ lines: args.count, notices: 7 }),
  });
  shell.install();
  vi.resetModules();
  await import("../views/log.ts");
  shell.init(SLOT, { path: "", query: {} }, size);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function act(node: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(node, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** The header's toolbar, and its action labelled `label` (as `props`, to read like a node's). */
const bar = (): Node => shell.one("ui-page-toolbar");
const button = (label: string) => {
  const found = (bar().props.items as ToolbarItem[]).filter((i) => i.label === label);
  if (found.length !== 1) throw new Error(`${found.length} actions "${label}"`);
  return { key: (found[0] as ToolbarItem).key, props: found[0] as ToolbarItem };
};
/** Presses the action labelled `label` in the header's toolbar; `pressed` waits for what it does. */
const press = (label: string): void => shell.event(bar(), "press", { key: button(label).key });
const pressed = (label: string): Promise<void> => act(bar(), "press", { key: button(label).key });
const log = () => shell.one("ui-log");
/** The text of every `append` sent, raw chunks and built lines in order. */
const appended = () => shell.commands.filter((c) => c.name === "append").map((c) => {
  const a = c.args as { text?: string; lines?: { text: string }[] };
  return a.text ?? (a.lines ?? []).map((l) => `${l.text}\n`).join("");
}).join("");

describe("the Log tab", () => {
  it("places a log fed by the backend's notice, with every tool, its paths read from the plugin's folder", async () => {
    await start();
    expect(log().props).toMatchObject({
      log: "demo-build", label: "Demo log", feed: "log.feed", timestamps: "time", maxLines: 100_000, lineNumbers: true,
      cwd: "plugins/demo", toolbar: ["find", "filter", "levels", "wrap", "time", "follow", "copy"],
    });
    expect(shell.one("ui-page-header").props).toMatchObject({ title: "Log", icon: "square-terminal", meta: "An example log: play a fake build, or have the backend send lines." });
    expect(log().props.placeholder).toBe("Generate a build or start the ticker.");
    expect(shell.all("ui-heading")).toEqual([]);
    expect((bar().props.items as ToolbarItem[]).map((i) => [i.label, i.show ?? "always"])).toEqual([
      ["Generate a build", "always"], ["Start ticker", "auto"], ["Send 100,000 lines", "auto"], ["Clear", "auto"],
    ]);
    // Following the newest line is the usual state: the facts say nothing of it.
    expect(shell.textOf(shell.one("ui-page-meta")).trim()).toBe("");
    // It asked the backend whether the ticker runs, and nothing else.
    expect(shell.calls).toEqual([{ handler: "log.ticker.state", args: {} }]);
  });

  it("generates a build through the appender: a few appends, each line stamped, a divider from the second", async () => {
    await start();
    await pressed("Generate a build");
    expect(button("Generate a build").props.disabled).toBe(true);
    await wait(1_000);
    await shell.settle();
    expect(button("Generate a build").props.disabled ?? null).toBeNull();
    const appends = shell.commands.filter((c) => c.name === "append");
    // Batched: far fewer messages than steps, and every one sent to the log.
    expect(appends.length).toBeLessThan(buildSteps(1).length);
    expect(shell.commands.every((c) => c.node === log().id)).toBe(true);
    const text = appended();
    expect(text).toContain("$ pnpm build");
    expect(text).toContain("\rtransforming [##########] 100%");
    expect(text).toContain("Build failed");
    for (const a of appends) {
      const args = a.args as { ts?: number; lines?: { ts?: number }[] };
      if (args.lines) expect(args.lines.every((l) => typeof l.ts === "number")).toBe(true);
      else expect(typeof args.ts).toBe("number");
    }
    expect(shell.commands.some((c) => c.name === "divider")).toBe(false);

    shell.commands.length = 0;
    await pressed("Generate a build");
    await wait(1_000);
    await shell.settle();
    expect(shell.commands[0]?.name).toBe("divider");
    expect(String((shell.commands[0]?.args as { label: string }).label)).toMatch(/^Build 2 · /);
    expect(appended()).toContain("built in 1.24 s");
  });

  it("starts and stops the backend's ticker, whose lines skip the view", async () => {
    await start();
    shell.calls.length = 0;
    await pressed("Start ticker");
    expect(shell.calls).toEqual([{ handler: "log.ticker.start", args: { log: "demo-build" } }]);
    expect(button("Stop ticker").props.icon).toBe("square");
    expect(button("Stop ticker").props.disabled ?? null).toBeNull();
    await pressed("Stop ticker");
    expect(shell.calls[1]).toEqual({ handler: "log.ticker.stop", args: {} });
    expect(button("Start ticker").props.icon).toBe("play");
    // The lines go from the backend to the widget: the view appends nothing.
    expect(shell.commands).toEqual([]);
  });

  it("finds the ticker still running when it starts again, and follows the backend's word on it", async () => {
    await start("regular", { on: true, line: 42 });
    expect(button("Stop ticker")).toBeDefined();
    expect(shell.text()).toContain("kept running while this tab was away: 42 lines so far.");
    // Another view stopped it, then started it again.
    shell.viewEvent("log.ticker", { on: false, line: 50 });
    await shell.settle();
    expect(button("Start ticker")).toBeDefined();
    shell.viewEvent("log.ticker", { on: true, line: 50 });
    await shell.settle();
    // The backend, started again meanwhile, lost it: Stop does no harm and shows Start.
    ticker = { on: false, line: 0 };
    await pressed("Stop ticker");
    expect(button("Start ticker")).toBeDefined();
    // A notice of another shape is not believed.
    shell.viewEvent("log.ticker", { on: "yes" });
    await shell.settle();
    expect(button("Start ticker")).toBeDefined();
  });

  it("sends 100,000 lines through the backend and says what the widget dropped", async () => {
    await start();
    shell.calls.length = 0;
    await pressed("Send 100,000 lines");
    expect(shell.calls).toEqual([{ handler: "log.flood", args: { log: "demo-build", count: 100_000 } }]);
    expect(shell.text()).toContain("The backend sent 100,000 lines in 7 notices.");
    await act(log(), "dropped", { count: 90_000, first: 90_001 });
    expect(shell.text()).toContain("90,000 earlier lines dropped: a log holds at most what Settings › General allows.");
    await act(log(), "follow", { on: false });
    expect(shell.text()).toContain("Scrolled back: new lines wait below.");
    await act(log(), "follow", { on: true });
    expect(shell.text()).not.toContain("Scrolled back");
  });

  it("writes only to the page shown when the page is built again during a flood or a build", async () => {
    await start();
    let release: () => void = () => undefined;
    const gate = new Promise<void>((done) => { release = done; });
    shell.handlers["log.flood"] = async (args) => (await gate, { lines: args.count, notices: 7 });
    press("Send 100,000 lines");
    press("Generate a build");
    await wait(20);
    expect(button("Send 100,000 lines").props.disabled).toBe(true);
    // A new language builds the page again, while both run.
    shell.post({ t: "init", api: 1, slot: SLOT, context: { path: "", query: {} }, theme: { mode: "light", tokens: {} }, locale: "fr", size: "regular" });
    await wait(20);
    expect(button("Generate a build").props.disabled).toBe(true);
    // Send is the page's own: the page built anew (its number in French) offers it again.
    const send = (bar().props.items as ToolbarItem[]).find((i) => i.key === "flood");
    expect(send?.label).toMatch(/^Send 100\s000 lines$/u);
    expect(send?.disabled ?? null).toBeNull();
    release();
    await wait(1_000);
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(button("Generate a build").props.disabled ?? null).toBeNull();
  });

  it("says how many lines the filter shows, and nothing once it is off", async () => {
    await start();
    const options = { caseSensitive: false, wholeWord: false, regexp: false };
    await act(log(), "filter", { text: "GET", options, levels: ["error"], shown: 12, held: 300 });
    expect(shell.text()).toContain("The filter shows 12 of 300 lines.");
    await act(log(), "filter", { text: "", options, levels: [], shown: 300, held: 300 });
    expect(shell.text()).not.toContain("The filter shows");
  });

  it("opens a path link's workspace file in Files at its line, and says why it opens no other", async () => {
    await start();
    await act(log(), "link", {
      kind: "path", path: "../../crates/papote-core/src/lib.rs", resolved: "crates/papote-core/src/lib.rs", line: 12, col: 5, text: "x", at: 4,
    });
    expect(shell.navigations).toEqual(["papote:files/crates/papote-core/src/lib.rs?line=12"]);
    expect(shell.text()).toContain("Opened crates/papote-core/src/lib.rs in Files at line 12.");
    expect(shell.all("ui-link")).toEqual([]);
    await act(log(), "link", { kind: "path", path: "C:\\work\\a.rs", line: 3, text: "x", at: 5 });
    expect(shell.navigations).toHaveLength(1);
    expect(shell.text()).toContain("C:\\work\\a.rs is an absolute path");
    expect(shell.text()).not.toContain("Opened crates");
    await act(log(), "link", { kind: "path", path: "views/tab.ts", resolved: "plugins/demo/views/tab.ts", text: "x", at: 6 });
    expect(shell.navigations.at(-1)).toBe("papote:files/plugins/demo/views/tab.ts");
    expect(shell.text()).toContain("Opened plugins/demo/views/tab.ts in Files.");
    await act(log(), "link", { kind: "url", href: "https://vite.dev/guide/build.html", text: "x", at: 7 });
    expect(shell.navigations).toHaveLength(2);
    expect(shell.text()).toContain("Papote opened https://vite.dev/guide/build.html outside it.");
    // A payload of another shape changes nothing.
    await act(log(), "link", { kind: "path" });
    expect(shell.text()).toContain("Papote opened https://vite.dev");
  });

  it("clears the log with its own button, and forgets the drops once the widget says cleared", async () => {
    await start();
    await act(log(), "dropped", { count: 1, first: 2 });
    expect(shell.text()).toContain("1 earlier line dropped");
    await pressed("Clear");
    expect(shell.commands.map((c) => [c.name, c.args])).toEqual([["clear", {}]]);
    await act(log(), "cleared", {});
    expect(shell.text()).not.toContain("dropped");
  });

  it("tells a command the widget refused and a failed call in toasts, never in the header", async () => {
    await start();
    await act(log(), "error", { code: "too-large", message: "over 256 KiB" });
    shell.handlers["log.ticker.start"] = () => { throw new Error("backend gone"); };
    await pressed("Start ticker");
    expect(shell.told("danger")).toEqual(["The log refused a command (too-large): over 256 KiB", "The backend did not answer: backend gone"]);
    expect(shell.text()).not.toContain("backend gone");
    expect(shell.reds()).toEqual([]);
    expect(button("Start ticker").props.disabled ?? null).toBeNull();
  });

  it("drops the line numbers in a narrow slot, and puts them back when it widens", async () => {
    await start("compact");
    expect(log().props.lineNumbers).toBe(false);
    shell.resize(SLOT, { path: "", query: {} }, "regular");
    await shell.settle();
    expect(log().props.lineNumbers).toBe(true);
  });
});
