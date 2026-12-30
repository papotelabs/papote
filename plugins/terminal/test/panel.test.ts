// The Dashboard panel Terminals (views/panel/sessions.ts) against a stand-in shell and the tab's
// fake backend (rig.ts): what each row says (name, shell, state, busy or idle, owner, last
// printed), the strip's order, the tabs a Papote restart ended, the cap, the empty state, and when
// it reads again. It calls only `list_sessions`, `layout` and `list_profiles`: it starts, types
// into and closes nothing.

import { FakeShell, type Node } from "@papote/plugin-common/testing";
import { afterEach, describe, expect, it, vi } from "vitest";
import { sessionsOf } from "../views/model.ts";
import { columnsOf, narrow, panelList, panelSessions, unknownProfiles } from "../views/panel/sessionsModel.ts";
import { strings } from "../views/strings.ts";
import { Backend, type Row } from "./rig.ts";

let shell: FakeShell;
let backend: Backend;

const panelContext = (columns = 2) => ({ instance: "p1", dashboard: "main", columns, rows: 3, config: {} });

async function start(setup: (b: Backend) => void = () => {}, columns = 2, size = "regular"): Promise<void> {
  backend = new Backend();
  setup(backend);
  shell = new FakeShell(backend.handlers());
  shell.install();
  vi.resetModules();
  await import("../views/panel/sessions.ts");
  shell.post({ t: "init", api: 1, slot: "dashboard.panel", context: panelContext(columns), theme: { mode: "light", tokens: {} }, locale: "en", size });
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function post(message: unknown): Promise<void> {
  shell.post(message);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

afterEach(() => {
  // Stops the panel's timer.
  (shell as FakeShell | undefined)?.post({ t: "hidden" });
});

const count = (handler: string): number => shell.calls.filter((c) => c.handler === handler).length;
const rows = (): Node[] => shell.all("ui-list-item");
const rowText = (key: string): string => shell.textOf(shell.one("ui-list-item", { key }));

describe("the panel's model", () => {
  const w = strings("en");
  const listed = (rows: Row[]) => sessionsOf({ sessions: rows }) ?? [];

  it("reads the columns and the brief rows as untrusted", () => {
    expect([columnsOf({ columns: 1 }), columnsOf({ columns: 4 }), columnsOf({ columns: 7 }), columnsOf({ columns: "2" }), columnsOf({})]).toEqual([1, 4, 2, 2, 2]);
    expect([narrow(1, "compact"), narrow(1, "regular"), narrow(2, "compact")]).toEqual([true, false, false]);
  });

  it("puts the sessions in the strip's order, a lost tab ended, and the core's order without a layout", () => {
    const list = listed([
      { session: "a", profile: "pwsh", state: "running", owner: { kind: "person" } },
      { session: "b", profile: "cmd", state: "running", owner: { kind: "agent", conversation: "c1", title: "Fix it" } },
      { session: "c", profile: "pwsh", state: "running", owner: { kind: "person" } },
    ]);
    const tabs = [{ session: "c", profile: "pwsh", name: null, cwd: null, conversation: null }, { session: "gone", profile: "pwsh", name: "dev", cwd: null, conversation: null }];
    const ordered = panelSessions(list, tabs);
    expect(ordered.map((s) => [s.id, s.restored])).toEqual([["c", false], ["gone", true], ["a", false], ["b", false]]);
    expect(panelSessions(list, null).map((s) => s.id)).toEqual(["a", "c", "b"]);
    expect(unknownProfiles(ordered, [{ id: "pwsh", name: "PowerShell 7", icon: "terminal", default: true, custom: false }])).toEqual(["cmd"]);
  });

  it("says each state, and when it last printed, to the second", () => {
    const list = listed([
      { session: "a", profile: "x", state: "ended", exitCode: 0, lastOutputAgoS: 5 },
      { session: "b", profile: "", state: "ended", exitCode: 3 },
      { session: "c", profile: "x", state: "ended" },
      { session: "d", profile: "x", state: "running", busy: true, lastOutputAgoS: -1 },
      { session: "e", profile: "x", state: "running", busy: null },
      { session: "f", profile: "x", state: "running", busy: false },
    ]);
    const { rows, more } = panelList(list, [], w, 100_500);
    expect(rows.map((r) => [r.state, r.stateText, r.busy, r.printedAt])).toEqual([
      ["succeeded", "Exited 0", null, 95_000],
      ["failed", "Exited 3", null, null],
      ["stopped", "Ended", null, null],
      ["running", "Running", true, null],
      ["running", "Running", null, null],
      ["running", "Running", false, null],
    ]);
    expect(rows[1]?.detail).toBe("Terminal · opened by you");
    expect(rows[1]?.name).toBe("b");
    expect(more).toBe(0);
  });
});

describe("the Terminals panel", () => {
  it("lists each session with its shell, state, busy or idle, owner and last output, each opening the Terminal tab on it", async () => {
    await start((b) => {
      b.add("pwsh", { name: "dev server", busy: true, lastOutputAgoS: 30 });
      b.add("cmd", { busy: false });
      b.add("pwsh", { state: "ended", exitCode: 2 });
      b.add("powershell", { owner: { kind: "agent", conversation: "c1", title: "Fix the build" } });
      b.add("powershell", { owner: { kind: "agent", conversation: "c2" } });
    });
    expect(shell.calls.map((c) => c.handler).sort()).toEqual(["layout", "list_profiles", "list_sessions"]);
    expect(rows().map((n) => [n.props.key, n.props.icon, n.props.detail])).toEqual([
      ["t_1", "square-terminal", "PowerShell 7 · opened by you"],
      ["t_2", "terminal", "Command Prompt · opened by you"],
      ["t_3", "square-terminal", "PowerShell 7 · opened by you"],
      ["t_4", "terminal", "Windows PowerShell · opened by Fix the build"],
      ["t_5", "terminal", "Windows PowerShell · opened by an agent"],
    ]);
    expect(rowText("t_1")).toContain("dev server");
    expect(rowText("t_1")).toContain("busy");
    expect(rowText("t_1")).toContain("printed");
    expect(rowText("t_2")).toContain("Command Prompt");
    expect(rowText("t_2")).toContain("at the prompt");
    expect(rowText("t_3")).toContain("Exited 2");
    expect(rowText("t_3")).not.toContain("at the prompt");
    expect(shell.all("ui-status").map((n) => n.props.state)).toEqual(["running", "running", "failed", "running", "running"]);
    expect(shell.all("ui-time")).toHaveLength(1);
    const links = shell.all("ui-link").map((n) => n.props.href);
    expect(links).toEqual(["papote:terminal?session=t_1", "papote:terminal?session=t_2", "papote:terminal?session=t_3", "papote:terminal?session=t_4", "papote:terminal?session=t_5", "papote:terminal"]);
    expect(shell.text()).not.toContain("more");
  });

  it("says neither busy nor at the prompt of a running session the core cannot tell about (busy null)", async () => {
    await start((b) => {
      b.add("pwsh", { busy: null });
      b.add("cmd", { busy: false });
    });
    expect(rowText("t_1")).toContain("Running");
    expect(rowText("t_1")).not.toContain("busy");
    expect(rowText("t_1")).not.toContain("at the prompt");
    expect(rowText("t_2")).toContain("at the prompt");
    expect(shell.all("ui-badge")).toEqual([]);
  });

  it("shows the tabs a Papote restart ended, in the strip's order", async () => {
    await start((b) => {
      const id = b.add("cmd");
      b.remember("t_old", "pwsh", "api");
      b.layout.push(id);
    });
    expect(rows().map((n) => n.props.key)).toEqual(["t_old", "t_1"]);
    expect(rowText("t_old")).toContain("Ended when Papote restarted");
    expect(rowText("t_old")).toContain("api");
  });

  it("lists the sessions when the layout cannot be read", async () => {
    await start((b) => {
      b.add("cmd");
      b.remember("t_old", "pwsh");
      const handlers = b.handlers.bind(b);
      b.handlers = () => ({ ...handlers(), layout: () => { throw new Error("no layout"); } });
    });
    expect(rows().map((n) => n.props.key)).toEqual(["t_1"]);
  });

  it("shows 8 sessions at most and counts the rest", async () => {
    await start((b) => { for (let i = 0; i < 11; i++) b.add("pwsh"); });
    expect(rows()).toHaveLength(8);
    expect(shell.text()).toContain("and 3 more");
  });

  it("says when there is no session, with a button that opens the Terminal tab", async () => {
    await start();
    expect(shell.one("ui-empty").props.title).toBe("No terminal open");
    await post({ t: "event", node: shell.byText("ui-button", "Open Terminal").id, name: "press", payload: null });
    expect(shell.sent("navigate")).toEqual([{ t: "navigate", route: "papote:terminal" }]);
  });

  it("opens a session's row on Enter or a double-click, as its name's link does, and nothing for a row it does not show", async () => {
    await start((b) => { b.add("pwsh"); b.add("cmd"); });
    const list = shell.one("ui-item-list");
    expect(list.events).toContain("activate");
    await post({ t: "event", node: list.id, name: "activate", payload: { key: "t_2" } });
    expect(shell.sent("navigate")).toEqual([{ t: "navigate", route: "papote:terminal?session=t_2" }]);
    expect(shell.byText("ui-link", "Command Prompt").props.href).toBe("papote:terminal?session=t_2");
    await post({ t: "event", node: list.id, name: "activate", payload: { key: "t_9" } });
    expect(shell.sent("navigate")).toHaveLength(1);
    // It opens the tab and asks the backend nothing more: no session is started, typed into or closed.
    expect(shell.calls.map((c) => c.handler).sort()).toEqual(["layout", "list_profiles", "list_sessions"]);
  });

  it("reads again on the plugin's sessions event and when shown again, and draws only what changed", async () => {
    await start((b) => { b.add("pwsh"); });
    expect(count("list_sessions")).toBe(1);
    const drawn = shell.records.length;
    shell.viewEvent("sessions", { running: 1, ended: 0 });
    await shell.settle();
    expect(count("list_sessions")).toBe(2);
    expect(shell.records.length).toBe(drawn);
    shell.viewEvent("look", {});
    await shell.settle();
    expect(count("list_sessions")).toBe(2);
    backend.add("cmd");
    await post({ t: "hidden" });
    await post({ t: "visible" });
    expect(count("list_sessions")).toBe(3);
    expect(rows()).toHaveLength(2);
  });

  it("lists the shells again only for a profile it does not know, once", async () => {
    await start((b) => { b.add("pwsh"); });
    expect(count("list_profiles")).toBe(1);
    backend.add("custom:p1");
    shell.viewEvent("sessions", {});
    await shell.settle();
    expect(count("list_profiles")).toBe(2);
    expect(shell.one("ui-list-item", { key: "t_2" }).props.detail).toBe("custom:p1 · opened by you");
    shell.viewEvent("sessions", {});
    await shell.settle();
    expect(count("list_profiles")).toBe(2);
  });

  it("keeps the rows when the shells cannot be listed", async () => {
    await start((b) => {
      b.add("pwsh");
      const handlers = b.handlers.bind(b);
      b.handlers = () => ({ ...handlers(), list_profiles: () => { throw new Error("busy"); } });
    });
    expect(shell.one("ui-list-item", { key: "t_1" }).props.detail).toBe("pwsh · opened by you");
  });

  it("offers Try again when the listing fails, and says an answer it cannot read", async () => {
    let fail = true;
    await start((b) => {
      b.add("pwsh");
      const handlers = b.handlers.bind(b);
      b.handlers = () => ({ ...handlers(), list_sessions: () => { if (fail) throw new Error("refused"); return { sessions: b.sessions }; } });
    });
    // A toast with the reason and a muted "not loaded" with Retry, never a failure drawn in the layout.
    expect(shell.all("ui-error-state")).toHaveLength(0);
    expect(shell.sent("toast").filter((m) => m.tone === "danger").map((m) => String(m.text)).join("\n")).toContain("refused");
    expect(shell.one("ui-empty").props.title).toBe("Sessions not loaded");
    const retry = shell.one("ui-button");
    fail = false;
    await post({ t: "event", node: retry.id, name: "press", payload: null });
    expect(shell.all("ui-empty")).toHaveLength(0);
    expect(rows()).toHaveLength(1);
    await start((b) => {
      const handlers = b.handlers.bind(b);
      b.handlers = () => ({ ...handlers(), list_sessions: () => ({ nothing: true }) as unknown as { sessions: Row[] } });
    });
    expect(shell.all("ui-error-state")).toHaveLength(0);
    expect(shell.sent("toast").map((m) => String(m.text)).join("\n")).toContain("could not be read");
    expect(shell.one("ui-empty").props.title).toBe("Sessions not loaded");
  });

  it("leaves out when it last printed in a one-column compact panel, and follows the context and the environment", async () => {
    await start((b) => { b.add("pwsh", { lastOutputAgoS: 3 }); }, 1, "compact");
    expect(shell.all("ui-time")).toHaveLength(0);
    await post({ t: "context", context: panelContext(2) });
    expect(shell.all("ui-time")).toHaveLength(1);
    await post({ t: "context", context: panelContext(1) });
    expect(shell.all("ui-time")).toHaveLength(0);
    // A repeated `init` is the environment's change: a regular box holds the whole row.
    await post({ t: "init", api: 1, slot: "dashboard.panel", context: panelContext(1), theme: { mode: "dark", tokens: {} }, locale: "fr", size: "regular" });
    expect(shell.all("ui-time")).toHaveLength(1);
    expect(count("list_sessions")).toBe(1);
  });
});
