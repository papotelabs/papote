// The Dashboard panel Rust diagnostics (views/diagnostics.ts, on @papote/plugin-common/diagnostics):
// the backend's answer read as untrusted, the states' looks and the problems' addresses, then the
// panel in a stand-in shell: never starting the server by being shown, Start, the problems opening
// in Files, the server's own updates, its empty and failed states. The TypeScript plugin tests the
// same shared panel with its own server.

import { describe, expect, it, vi } from "vitest";
import { FakeShell, type Handler, type Node } from "@papote/plugin-common/testing";
import "./loadDiagnostics.ts";
import { SHOWN, asAnswer, problemHref, problemKey, stateLook, strings, type PanelAnswer, type Problem, type ServerState } from "@papote/plugin-common/diagnostics";

const SERVER = "rust-analyzer";
const BUSY = "indexing or checking";

function answer(over: Partial<PanelAnswer> = {}): PanelAnswer {
  return { server: SERVER, state: "running", busy: BUSY, reason: null, health: null, errors: 0, warnings: 0, files: 0, problems: [], ...over };
}

const lib: Problem = { path: "src/lib.rs", line: 12, severity: "error", message: "mismatched types" };
const main: Problem = { path: "src/main.rs", line: 3, severity: "warning", message: "unused variable: `x`" };
const problems = [lib, main];

describe("the backend's answer", () => {
  it("is read as untrusted: a wrong shape is no answer, a wrong problem is left out", () => {
    for (const bad of [null, 3, "x", {}, { ...answer(), state: "dancing" }, { ...answer(), errors: -1 }, { ...answer(), files: 1.5 }, { ...answer(), problems: "none" }, { ...answer(), server: 1 }]) {
      expect(asAnswer(bad)).toBeNull();
    }
    const odd = [...problems, { path: "a.rs", line: 0, severity: "error", message: "x" }, { path: "a.rs", line: 1, severity: "hint", message: "x" }, { path: 1 }, null];
    const read = asAnswer({ ...answer(), busy: 3, reason: 4, health: "warning: x", problems: odd });
    expect(read?.problems).toEqual(problems);
    expect([read?.busy, read?.reason, read?.health]).toEqual(["", null, "warning: x"]);
    const many = Array.from({ length: SHOWN + 3 }, (_, i) => ({ ...lib, line: i + 1 }));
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
    expect(problemHref({ ...lib, path: "src/my mod/a#b.rs" })).toBe("papote:files/src/my%20mod/a%23b.rs?line=12");
    for (const path of ["/etc/x.rs", "a/../b.rs", "./a.rs", "a//b.rs", "C:\\x.rs"]) {
      expect(problemHref({ ...lib, path })).toBeNull();
    }
    expect(problemKey(lib, 2)).toBe("2:src/lib.rs:12");
  });
});

class PanelShell extends FakeShell {
  init(size = "regular", locale = "en"): void {
    this.post({
      t: "init", api: 1, slot: "dashboard.panel", context: { instance: "p_1", dashboard: "d_1", columns: 2, rows: "fit", config: {} },
      theme: { mode: "light", tokens: {} }, locale, size, workspace: { slug: "dev", name: "Dev" }, plugin: "rust",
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
    expect(shell.one("ui-empty").props.title).toBe("rust-analyzer is not running");
    expect(shell.one("ui-status").props.state).toBe("idle");
    expect(shell.all("ui-badge")).toEqual([]);
    await press(shell.byText("ui-button", "Start rust-analyzer"));
    expect(shell.calls.map((c) => c.handler)).toEqual(["diagnosticsPanel", "startServer"]);
    expect(shell.one("ui-status").props).toMatchObject({ state: "running", detail: BUSY });
    expect(shell.all("ui-badge").map((b) => shell.textOf(b))).toEqual(["0 errors", "0 warnings"]);
    expect(shell.one("ui-empty").props).toMatchObject({ title: "No problems", text: "rust-analyzer is still indexing or checking: more may come." });
  });

  it("lists the problems errors first, each a link to its line in Files, and Enter opens one", async () => {
    await open(handlers(() => answer({ errors: 4, warnings: 3, files: 2, problems })));
    expect(shell.all("ui-badge").map((b) => [shell.textOf(b), b.props.tone])).toEqual([["4 errors", "danger"], ["3 warnings", "warning"]]);
    expect(shell.text()).toContain("in 2 files");
    const rows = shell.all("ui-list-item");
    expect(rows.map((r) => pieces(shell.nodes.get(r.children[0] ?? "")!))).toEqual([["mismatched types"], ["unused variable: ", "ui-code:x"]]);
    expect(shell.all("ui-link").map((l) => [shell.textOf(l), l.props.href])).toEqual([
      ["src/lib.rs:12", "papote:files/src/lib.rs?line=12"],
      ["src/main.rs:3", "papote:files/src/main.rs?line=3"],
    ]);
    expect(rows.map((r) => [...shell.walk(r.id)].find((n) => n.tag === "ui-status")?.props.state)).toEqual(["error", "warning"]);
    expect(shell.text()).toContain("The first 2 of 7.");
    await press(shell.one("ui-item-list"), "activate", { key: "1:src/main.rs:3" });
    await press(shell.one("ui-item-list"), "activate", { key: "nothing" });
    expect(routes()).toEqual(["papote:files/src/main.rs?line=3"]);
  });

  it("shows a path the shell would refuse as text, and says the files' count at every size, only when there are files", async () => {
    await open(handlers(() => answer({ errors: 1, files: 1, problems: [{ ...lib, path: "../x.rs" }] })), "compact");
    expect(shell.all("ui-link")).toEqual([]);
    expect(shell.text()).toContain("../x.rs:12");
    expect(shell.text()).toContain("in 1 file");
    expect(shell.text()).not.toContain("The first");
    shell.post({ t: "init", api: 1, slot: "dashboard.panel", context: {}, theme: { mode: "light", tokens: {} }, locale: "en", size: "regular" });
    await shell.settle();
    expect(shell.text()).toContain("in 1 file");
    await open(handlers(() => answer({ errors: 1, files: 0, problems: [lib] })), "compact");
    expect(shell.text()).not.toMatch(/in \d+ files?/);
  });

  it("says there are no problems in the files the server looked at, and its health when not good, its code as code", async () => {
    await open(handlers(() => answer({ health: "warning: failed to load `Cargo.toml`" })));
    expect(shell.one("ui-empty").props).toMatchObject({ title: "No problems", text: "No errors or warnings in the files rust-analyzer has looked at." });
    expect(pieces(shell.one("ui-text", { tone: "warning" }))).toEqual(["warning: failed to load ", "ui-code:Cargo.toml"]);
  });

  it("follows the server's own updates without calling, and reads again on an event it cannot read", async () => {
    await open(handlers(() => answer()));
    shell.viewEvent("diagnostics.changed", answer({ errors: 1, files: 1, problems: [lib] }));
    await shell.settle();
    expect(shell.all("ui-list-item")).toHaveLength(1);
    expect(shell.calls).toHaveLength(1);
    shell.viewEvent("diagnostics.changed", { garbled: true });
    await shell.settle();
    expect(shell.calls).toHaveLength(2);
    expect(shell.all("ui-list-item")).toHaveLength(0);
  });

  it("says rust-analyzer is not installed as a state and no failure: what to do with its command as code, Retry, the plugin's settings", async () => {
    const reason = "Install it with `rustup component add rust-analyzer`, then press Retry";
    await open(handlers(() => answer({ state: "missing", reason }), () => answer({ state: "running" })));
    expect(shell.one("ui-empty").props).toEqual({ title: "rust-analyzer is not installed", icon: "package", compact: true });
    expect(shell.one("ui-status").props.state).toBe("warning");
    expect(pieces(shell.find("ui-text", (n) => shell.textOf(n).startsWith("Install it")))).toEqual(["Install it with ", "ui-code:rustup component add rust-analyzer", ", then press Retry."]);
    expect(shell.byText("ui-link", "Settings › Plugins › Rust").props.href).toBe("/settings/plugins/plugin/rust?ws=dev#plugin-grants");
    expect(shell.all("ui-error-state")).toEqual([]);
    await press(shell.byText("ui-button", "Retry"));
    expect(shell.one("ui-status").props.state).toBe("succeeded");
  });

  it("says why it did not start, without the error state, and starts it again on Retry", async () => {
    const reason = "This workspace has no Cargo.toml at its top";
    let starts = 0;
    await open(handlers(() => answer({ state: "failed", reason }), () => { starts += 1; return answer({ state: "failed", reason: "still no Cargo.toml" }); }));
    expect(shell.one("ui-empty").props).toEqual({ title: "rust-analyzer did not start", icon: "triangle-alert", compact: true });
    expect(shell.text()).toContain("This workspace has no Cargo.toml at its top.");
    expect(shell.all("ui-error-state")).toEqual([]);
    await press(shell.byText("ui-button", "Retry"));
    expect(starts).toBe(1);
    expect(shell.text()).toContain("still no Cargo.toml.");
  });

  it("draws a program's permission item in the reason as code, never the punctuation after it nor a piece of a longer word", async () => {
    const reason = "Grant program:rust-analyzer, then program:cargo.exe. Not reprogram:x, program:a_ nor program:b- nor `program:git` (program:rustc)";
    await open(handlers(() => answer({ state: "missing", reason })));
    expect(pieces(shell.find("ui-text", (n) => shell.textOf(n).startsWith("Grant")))).toEqual([
      "Grant ", "ui-code:program:rust-analyzer", ", then ", "ui-code:program:cargo.exe", ". Not reprogram:x, program:a_ nor program:b- nor ",
      "ui-code:program:git", " (", "ui-code:program:rustc", ").",
    ]);
    const stack = [...shell.walk(shell.one("ui-empty").id)].find((n) => n.tag === "ui-stack");
    expect(stack?.props.align).toBe("start");
  });

  it("tells in a toast why the diagnostics could not be read, says they are not loaded, and reads again on Retry", async () => {
    let fail: unknown = new Error("the plugin stopped");
    await open(handlers(() => { if (fail) throw fail; return answer(); }));
    expect(told()).toEqual(["The diagnostics could not be read: the plugin stopped."]);
    expect(shell.one("ui-empty").props).toEqual({ title: "Diagnostics not loaded", compact: true });
    expect(shell.all("ui-error-state")).toEqual([]);
    // Asked for by the person: the same failure is told again.
    await press(shell.byText("ui-button", "Retry"));
    expect(told()).toHaveLength(2);
    fail = null;
    await press(shell.byText("ui-button", "Retry"));
    expect(shell.one("ui-status").props.state).toBe("succeeded");
  });

  it("says an answer it cannot read, and a Start that fails", async () => {
    await open(handlers(() => ({ nonsense: true }), () => { throw new Error("timed out"); }));
    expect(told()).toEqual(["The diagnostics could not be read: an answer this panel cannot read."]);
    shell.viewEvent("diagnostics.changed", answer({ state: "notRunning" }));
    await shell.settle();
    await press(shell.byText("ui-button", "Start rust-analyzer"));
    expect(told().at(-1)).toBe("The diagnostics could not be read: timed out.");
    expect(shell.one("ui-empty").props.title).toBe("Diagnostics not loaded");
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
