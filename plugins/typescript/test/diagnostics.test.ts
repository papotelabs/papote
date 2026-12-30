// The Dashboard panel TypeScript diagnostics (views/diagnostics.ts, on
// @papote/plugin-common/diagnostics): the backend's answer read as untrusted, the states' looks and
// the problems' addresses, then the panel in a stand-in shell: never starting the server by being
// shown, Start, the problems opening in Files, the server's own updates, its empty and failed
// states. The Rust plugin tests the same shared panel with its own server.

import { describe, expect, it, vi } from "vitest";
import { FakeShell, type Handler, type Node } from "@papote/plugin-common/testing";
import "./loadDiagnostics.ts";
import { SHOWN, asAnswer, problemHref, problemKey, stateLook, strings, type PanelAnswer, type Problem, type ServerState } from "@papote/plugin-common/diagnostics";

const SERVER = "typescript-language-server";
const BUSY = "loading the project";

function answer(over: Partial<PanelAnswer> = {}): PanelAnswer {
  return { server: SERVER, state: "running", busy: BUSY, reason: null, health: null, errors: 0, warnings: 0, files: 0, problems: [], ...over };
}

const util: Problem = { path: "src/util.ts", line: 12, severity: "error", message: "Type 'string' is not assignable to type 'number'." };
const main: Problem = { path: "src/main.tsx", line: 3, severity: "warning", message: "'x' is declared but its value is never read." };
const problems = [util, main];

describe("the backend's answer", () => {
  it("is read as untrusted: a wrong shape is no answer, a wrong problem is left out", () => {
    for (const bad of [null, 3, "x", {}, { ...answer(), state: "dancing" }, { ...answer(), errors: -1 }, { ...answer(), files: 1.5 }, { ...answer(), problems: "none" }, { ...answer(), server: 1 }]) {
      expect(asAnswer(bad)).toBeNull();
    }
    const odd = [...problems, { path: "a.ts", line: 0, severity: "error", message: "x" }, { path: "a.ts", line: 1, severity: "hint", message: "x" }, { path: 1 }, null];
    const read = asAnswer({ ...answer(), busy: 3, reason: 4, health: "bad", problems: odd });
    expect(read?.problems).toEqual(problems);
    expect([read?.busy, read?.reason, read?.health]).toEqual(["", null, "bad"]);
    const many = Array.from({ length: SHOWN + 3 }, (_, i) => ({ ...util, line: i + 1 }));
    expect(asAnswer({ ...answer(), problems: many })?.problems).toHaveLength(SHOWN);
  });

  it("draws each state on the shared vocabulary, with its own words", () => {
    const w = strings("en");
    const states: ServerState[] = ["running", "busy", "notRunning", "missing", "failed"];
    expect(states.map((s) => [stateLook(s).state, w.t(stateLook(s).words)])).toEqual([
      ["succeeded", "Running"], ["running", "Busy"], ["idle", "Not running"], ["warning", "Not installed"], ["failed", "Did not start"],
    ]);
  });

  it("opens a problem's file at its line in the Files tab, never a path the shell would refuse", () => {
    expect(problemHref({ ...util, path: "src/my mod/a#b.ts" })).toBe("papote:files/src/my%20mod/a%23b.ts?line=12");
    for (const path of ["/etc/x.ts", "a/../b.ts", "./a.ts", "a//b.ts", "C:\\x.ts"]) {
      expect(problemHref({ ...util, path })).toBeNull();
    }
    expect(problemKey(util, 2)).toBe("2:src/util.ts:12");
  });
});

class PanelShell extends FakeShell {
  init(size = "regular", locale = "en"): void {
    this.post({
      t: "init", api: 1, slot: "dashboard.panel", context: { instance: "p_1", dashboard: "d_1", columns: 2, rows: "fit", config: {} },
      theme: { mode: "light", tokens: {} }, locale, size, workspace: { slug: "dev", name: "Dev" }, plugin: "typescript",
    });
  }
}

let shell: PanelShell;

async function open(handlers: Record<string, Handler>, size = "regular"): Promise<void> {
  shell = new PanelShell(handlers);
  shell.install();
  vi.resetModules();
  await import("../views/diagnostics.ts");
  shell.init(size);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function press(n: Node, name = "press", payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
}

const handlers = (panel: () => unknown, start: () => unknown = panel): Record<string, Handler> => ({ diagnosticsPanel: panel, startServer: start });
const routes = (): unknown[] => shell.sent("navigate").map((m) => (m as { route?: unknown }).route);
const told = (): unknown[] => shell.sent("toast").map((m) => (m as { text?: unknown }).text);
/** A node's children as pieces: its texts, and its elements as `tag:text`. */
const pieces = (n: Node): string[] => n.children.map((id) => shell.nodes.get(id)!).map((c) => (c.kind === "text" ? c.data : `${c.tag}:${shell.textOf(c)}`));

describe("the panel", () => {
  it("says the server is not running, starts it only on Start, then shows its counts", async () => {
    let state = answer({ state: "notRunning" });
    await open(handlers(() => state, () => { state = answer({ state: "busy" }); return state; }));
    expect(shell.calls.map((c) => c.handler)).toEqual(["diagnosticsPanel"]);
    expect(shell.one("ui-empty").props.title).toBe("typescript-language-server is not running");
    expect(shell.one("ui-status").props.state).toBe("idle");
    expect(shell.all("ui-badge")).toEqual([]);
    await press(shell.byText("ui-button", "Start typescript-language-server"));
    expect(shell.calls.map((c) => c.handler)).toEqual(["diagnosticsPanel", "startServer"]);
    expect(shell.one("ui-status").props).toMatchObject({ state: "running", detail: BUSY });
    expect(shell.all("ui-badge").map((b) => shell.textOf(b))).toEqual(["0 errors", "0 warnings"]);
    expect(shell.one("ui-empty").props).toMatchObject({ title: "No problems", text: "typescript-language-server is still loading the project: more may come." });
  });

  it("lists the problems errors first, each a link to its line in Files, and Enter opens one", async () => {
    await open(handlers(() => answer({ errors: 1, warnings: 1, files: 2, problems })));
    expect(shell.all("ui-badge").map((b) => [shell.textOf(b), b.props.tone])).toEqual([["1 error", "danger"], ["1 warning", "warning"]]);
    expect(shell.text()).toContain("in 2 files");
    const rows = shell.all("ui-list-item");
    expect(rows.map((r) => pieces(shell.nodes.get(r.children[0] ?? "")!))).toEqual([[util.message], [main.message]]);
    expect(shell.all("ui-link").map((l) => [shell.textOf(l), l.props.href])).toEqual([
      ["src/util.ts:12", "papote:files/src/util.ts?line=12"],
      ["src/main.tsx:3", "papote:files/src/main.tsx?line=3"],
    ]);
    expect(rows.map((r) => [...shell.walk(r.id)].find((n) => n.tag === "ui-status")?.props.state)).toEqual(["error", "warning"]);
    expect(shell.text()).not.toContain("The first");
    await press(shell.one("ui-item-list"), "activate", { key: "0:src/util.ts:12" });
    expect(routes()).toEqual(["papote:files/src/util.ts?line=12"]);
  });

  it("says how many are not listed, its files' count at a compact size too, and shows a path the shell would refuse as text", async () => {
    await open(handlers(() => answer({ errors: 9, warnings: 0, files: 1, problems: [{ ...util, path: "a//x.ts" }] })), "compact");
    expect(shell.all("ui-link")).toEqual([]);
    expect(shell.text()).toContain("a//x.ts:12");
    expect(shell.text()).toContain("in 1 file");
    expect(shell.text()).toContain("The first 1 of 9.");
    await press(shell.one("ui-item-list"), "activate", { key: "0:a//x.ts:12" });
    expect(routes()).toEqual([]);
  });

  it("says there are no problems in the files the server looked at", async () => {
    await open(handlers(() => answer()));
    expect(shell.one("ui-empty").props).toMatchObject({ title: "No problems", text: "No errors or warnings in the files typescript-language-server has looked at." });
    expect(shell.all("ui-text", { tone: "warning" })).toEqual([]);
  });

  it("follows the server's own updates without calling, and reads again on an event it cannot read", async () => {
    await open(handlers(() => answer()));
    shell.viewEvent("diagnostics.changed", answer({ errors: 1, files: 1, problems: [util] }));
    await shell.settle();
    expect(shell.all("ui-list-item")).toHaveLength(1);
    expect(shell.calls).toHaveLength(1);
    shell.viewEvent("diagnostics.changed", null);
    await shell.settle();
    expect(shell.calls).toHaveLength(2);
    expect(shell.all("ui-list-item")).toHaveLength(0);
  });

  it("says the server is not installed as a state and no failure: what to do with its command as code, Retry, the plugin's settings", async () => {
    const reason = "Install it with TypeScript, globally (`npm install -g typescript-language-server typescript`)";
    await open(handlers(() => answer({ state: "missing", reason }), () => answer({ state: "missing", reason })));
    expect(shell.one("ui-empty").props).toEqual({ title: "typescript-language-server is not installed", icon: "package", compact: true });
    expect(pieces(shell.find("ui-text", (n) => shell.textOf(n).startsWith("Install it")))).toEqual([
      "Install it with TypeScript, globally (", "ui-code:npm install -g typescript-language-server typescript", ").",
    ]);
    expect(shell.byText("ui-link", "Settings › Plugins › TypeScript").props.href).toBe("/settings/plugins/plugin/typescript?ws=dev#plugin-grants");
    await press(shell.byText("ui-button", "Retry"));
    expect(shell.calls.map((c) => c.handler)).toEqual(["diagnosticsPanel", "startServer"]);
    expect(shell.one("ui-status").props.state).toBe("warning");
    expect(shell.all("ui-error-state")).toEqual([]);
  });

  it("says why it did not start, without the error state, and starts it again on Retry", async () => {
    const reason = "typescript-language-server was found inside the workspace";
    let starts = 0;
    await open(handlers(() => answer({ state: "failed", reason: null }), () => { starts += 1; return answer({ state: "failed", reason }); }));
    expect(shell.one("ui-empty").props).toEqual({ title: "typescript-language-server did not start", icon: "triangle-alert", compact: true });
    expect(shell.all("ui-error-state")).toEqual([]);
    expect(shell.text()).not.toContain("inside the workspace");
    await press(shell.byText("ui-button", "Retry"));
    expect(starts).toBe(1);
    expect(shell.text()).toContain("typescript-language-server was found inside the workspace.");
  });

  it("draws the permission item the reason names to grant as code, and Retry with the settings link at the start, with the words", async () => {
    const reason = "node is not granted to TypeScript: press Grant again beside program:node under What it may touch in Settings › Plugins › TypeScript (Unblock first if it is blocked).";
    await open(handlers(() => answer({ state: "failed", reason })));
    expect(pieces(shell.find("ui-text", (n) => shell.textOf(n).startsWith("node is not granted")))).toEqual([
      "node is not granted to TypeScript: press Grant again beside ", "ui-code:program:node", " under What it may touch in Settings › Plugins › TypeScript (Unblock first if it is blocked).",
    ]);
    const stack = [...shell.walk(shell.one("ui-empty").id)].find((n) => n.tag === "ui-stack");
    expect(stack?.props.align).toBe("start");
  });

  it("tells in a toast why the diagnostics could not be read, with the backend's own words, and reads again on Retry", async () => {
    let fail: unknown = Object.assign(new Error("plugin error -32000: x"), { data: { message: "the plugin stopped" } });
    await open(handlers(() => { if (fail) throw fail; return answer(); }));
    expect(told()).toHaveLength(1);
    expect(told()[0]).toMatch(/^The diagnostics could not be read: .+\.$/);
    expect(shell.one("ui-empty").props).toEqual({ title: "Diagnostics not loaded", compact: true });
    fail = null;
    await press(shell.byText("ui-button", "Retry"));
    expect(shell.one("ui-status").props.state).toBe("succeeded");
  });

  it("says a Start that fails", async () => {
    await open(handlers(() => answer({ state: "notRunning" }), () => { throw new Error("timed out"); }));
    await press(shell.byText("ui-button", "Start typescript-language-server"));
    expect(told()).toEqual(["The diagnostics could not be read: timed out."]);
    expect(shell.one("ui-empty").props.title).toBe("Diagnostics not loaded");
  });

  it("draws only the code spans of an untrusted message: an unclosed backtick stays, no other Markdown is read", async () => {
    const message = "Use `npm i` or `pnpm i`, not `yarn: [docs](https://x.example) **now**";
    await open(handlers(() => answer({ errors: 1, files: 1, problems: [{ ...util, message }] })));
    const row = shell.one("ui-list-item");
    expect(row.props.label).toBeUndefined();
    expect(pieces(shell.nodes.get(row.children[0] ?? "")!)).toEqual(["Use ", "ui-code:npm i", " or ", "ui-code:pnpm i", ", not `yarn: [docs](https://x.example) **now**"]);
    expect(shell.all("ui-link").map((l) => l.props.href)).toEqual(["papote:files/src/util.ts?line=12"]);
  });

  it("reads again when shown after being hidden", async () => {
    await open(handlers(() => answer()));
    shell.post({ t: "hidden" });
    await shell.settle();
    shell.post({ t: "visible" });
    await shell.settle();
    expect(shell.calls.map((c) => c.handler)).toEqual(["diagnosticsPanel", "diagnosticsPanel"]);
  });
});
