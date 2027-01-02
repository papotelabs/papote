// The Dashboard tab against a stand-in shell and backend: what it draws for each state of the file
// and of the lent panels, and what it sends for the person's actions.

import { beforeEach, describe, expect, it, vi } from "vitest";
import type { DashboardData, PanelData } from "../shared/types.ts";
import { FakeBackend } from "./fakeBackend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";
import "./loadDashboard.ts";

let shell: FakeShell;
let backend: FakeBackend;

async function start(b: FakeBackend, path: string[] = [], size = "wide"): Promise<void> {
  backend = b;
  shell = new FakeShell(b.handlers());
  shell.install();
  vi.resetModules();
  await import("../views/dashboard.ts");
  shell.init(path, size);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

function panel(id: string, plugin: string, kind: string, at: [number, number, number, PanelData["height"]], config: Record<string, unknown> = {}): PanelData {
  const [column, row, width, height] = at;
  return { id, plugin, panel: kind, title: kind === "todos" ? "Todos" : kind, width, height, column, row, config };
}

function dash(id: string, name: string, panels: PanelData[] = []): DashboardData {
  return { id, name, icon: "kanban", panels };
}

const press = async (n: Node, name = "press", payload: unknown = null) => {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
};

beforeEach(() => {
  vi.useRealTimers();
});

describe("a workspace without the file", () => {
  it("shows its first dashboard, one Add a panel slot and what a panel is; writes nothing", async () => {
    await start(new FakeBackend());
    expect(shell.one("ui-tab").props).toMatchObject({ label: "Dashboard", current: true });
    expect(shell.byText("ui-button", "Add a panel").props.tone).toBe("primary");
    expect(shell.one("ui-empty").props).toMatchObject({ title: "No panels yet", text: expect.stringContaining("A panel is a small view on this page") });
    expect(shell.all("ui-grid")).toHaveLength(0);
    expect(shell.calls.map((c) => c.handler).sort((a, b) => a.localeCompare(b))).toEqual(["contributions.list", "dashboards.read"]);
  });

  it("adds a Todos panel from the chooser, then items to its own list", async () => {
    await start(new FakeBackend());
    await press(shell.byText("ui-button", "Add a panel"));
    const pop = shell.one("ui-popover", { open: true });
    expect(pop.props.label).toBe("Add a panel here: 4 columns wide");
    expect(shell.one("ui-page-header", { title: "Add a panel here: 4 columns wide" })).toBeTruthy();
    const own = shell.one("ui-listbox", { label: "Panels" });
    expect(own.props.groups).toEqual([{ key: "dashboard", label: "Dashboard" }]);
    const options = own.props.options as { value: string; label: string; detail: string }[];
    expect(options.map((o) => o.label)).toEqual(["Note", "Todos", "Needs you", "Working now", "Spend", "By tag"]);
    expect(options[1]).toMatchObject({ detail: "A todo list of its own: each Todos panel keeps a separate list.", trailing: "Quarter · 3 rows" });
    await press(own, "change", { value: options[1]?.value });
    const saved = shell.calls.find((c) => c.handler === "dashboard.save");
    expect(saved?.args.version).toBe("");
    const p = (saved?.args.dashboard as DashboardData).panels[0];
    expect(p).toMatchObject({ plugin: "dashboard", panel: "todos", width: 1, height: 3, column: 1, row: 1, config: { items: [] } });
    expect(shell.one("ui-grid-cell", { key: p?.id }).props).toMatchObject({ column: 1, row: 1, columns: 1, rows: 3, label: "Todos" });
    expect(shell.all("ui-grid-handle")).toHaveLength(1);
    expect(shell.one("ui-empty").props.title).toBe("No todos yet");

    const field = shell.one("ui-text-field", { label: "New todo in Todos" });
    shell.post({ t: "event", node: field.id, name: "input", payload: { value: "Ship it" }, seq: 1 });
    await press(field, "submit", { value: "Ship it" });
    expect(shell.calls.at(-2)).toEqual({ handler: "todo.add", args: { instance: p?.id, text: "Ship it" } });
    expect(shell.one("ui-checkbox").props).toMatchObject({ label: "Ship it", checked: false });
    expect(field.props.value).toBe("");
    await press(shell.one("ui-checkbox"), "change", { checked: true });
    expect(shell.text()).toContain("1 of 1 done");
    expect(shell.one("ui-checkbox").props).toMatchObject({ checked: true, done: true });
    await press(shell.byText("ui-button", "Clear done"));
    expect(shell.one("ui-empty").props.title).toBe("No todos yet");
  });
});

describe("the frame's menu", () => {
  it("resizes and moves a panel with the placing functions, and asks before removing a list", async () => {
    const todos = panel("p_t", "dashboard", "todos", [1, 1, 1, 3], { items: [{ id: "t_1", text: "a", done: false }] });
    const note = panel("p_n", "dashboard", "note", [2, 1, 1, "fit"], { text: "# Hi" });
    await start(new FakeBackend([dash("d_1", "Today", [todos, note])]));
    expect(shell.one("ui-markdown").props.text).toBe("# Hi");
    await press(shell.one("ui-icon-button", { label: "Actions for Todos", icon: "ellipsis" }));
    const menu = shell.one("ui-menu", { open: true });
    expect(menu.props.anchor).toBeTruthy();
    const sizes = (label: string) => shell.one("ui-menu-item", { label }).children.map((c) => shell.nodes.get(c)?.props).map((p) => `${String(p?.label)}${p?.checked === true ? "*" : ""}`);
    expect(sizes("Width")).toEqual(["Quarter*", "Half", "Three quarters", "Full"]);
    expect(sizes("Height").slice(0, 3)).toEqual(["Fits its content", "2 rows", "3 rows*"]);
    await press(shell.one("ui-menu-item", { label: "Full" }), "select");
    const sent = (shell.calls.at(-2)?.args.dashboard as DashboardData).panels;
    expect(sent.map((x) => `${x.id}@${x.row},${x.column}w${x.width}`)).toEqual(["p_t@1,1w4", "p_n@4,2w1"]);
    expect(shell.one("ui-grid-cell", { key: "p_n" }).props).toMatchObject({ row: 4, column: 2 });

    await shell.choose("Todos", "Remove");
    const dialog = shell.one("ui-confirm", { open: true });
    expect(dialog.props.title).toBe("Remove Todos?");
    expect(dialog.props.text).toContain("Its 1 todo is deleted too.");
    await press(dialog, "confirm");
    expect(backend.dashboards[0]?.panels.map((x) => x.id)).toEqual(["p_n"]);
    expect(shell.all("ui-grid-cell", { key: "p_t" })).toHaveLength(0);
  });

  it("moves a panel to another dashboard in one write, and marks a full one", async () => {
    const todos = panel("p_t", "dashboard", "todos", [1, 1, 1, 3], { items: [{ id: "t_1", text: "a", done: false }] });
    const b = new FakeBackend([dash("d_1", "Today", [todos]), dash("d_2", "Later"), dash("d_3", "Full", [panel("p_x", "dashboard", "note", [1, 1, 1, "fit"])])]);
    b.limits.maxPanels = 1;
    await start(b);
    await press(shell.one("ui-icon-button", { label: "Actions for Todos" }));
    const sub = shell.one("ui-menu-item", { label: "Move to dashboard" });
    expect(sub.children.map((c) => shell.nodes.get(c)?.props)).toMatchObject([{ label: "Later" }, { label: "Full (full)", disabled: true }]);
    await press(shell.one("ui-menu-item", { label: "Later" }), "select");
    expect(shell.calls.filter((c) => c.handler === "panel.transfer").map((c) => c.args)).toEqual([{ version: "v1", panel: "p_t", to: "d_2" }]);
    expect(shell.calls.some((c) => c.handler === "dashboard.save")).toBe(false);
    expect(backend.dashboards.map((d) => d.panels.map((p) => p.id))).toEqual([[], ["p_t"], ["p_x"]]);
    expect(backend.dashboards[1]?.panels[0]?.config).toEqual({ items: [{ id: "t_1", text: "a", done: false }] });
    expect(shell.all("ui-grid-cell", { key: "p_t" })).toHaveLength(0);
    expect(shell.all("ui-menu", { open: true })).toHaveLength(0);
  });

  it("offers no move with a single dashboard", async () => {
    await start(new FakeBackend([dash("d_1", "Today", [panel("p_n", "dashboard", "note", [1, 1, 1, "fit"])])]));
    await press(shell.one("ui-icon-button", { label: "Actions for note" }));
    expect(shell.all("ui-menu-item", { label: "Move to dashboard" })).toHaveLength(0);
  });

  it("edits a Note's text and refuses one over the limit, naming it", async () => {
    const b = new FakeBackend([dash("d_1", "Today", [panel("p_n", "dashboard", "note", [1, 1, 2, "fit"])])]);
    b.limits.maxConfigKB = 1;
    await start(b);
    expect(shell.one("ui-empty").props.title).toBe("Nothing written yet");
    await press(shell.byText("ui-button", "Write the note"));
    const area = shell.one("ui-text-area");
    expect(shell.one("ui-icon-button", { label: "Edit text of note" }).props.disabled).toBe(true);
    shell.post({ t: "event", node: area.id, name: "input", payload: { value: "x".repeat(2000) }, seq: 1 });
    await press(shell.byText("ui-button", "Save"));
    expect(shell.told("danger")).toEqual([expect.stringContaining("Not saved: the note is 1.96 KB, and a panel keeps 1 KB at most.")]);
    shell.post({ t: "event", node: area.id, name: "input", payload: { value: "**Freeze** Friday" }, seq: 2 });
    // A new title too: the frame is kept and relabelled, not built again under the saving body.
    const cell = shell.one("ui-grid-cell", { key: "p_n" });
    shell.post({ t: "event", node: shell.one("ui-text-field", { label: "Title" }).id, name: "input", payload: { value: "Release 0.9" }, seq: 1 });
    await press(shell.byText("ui-button", "Save"));
    expect(backend.dashboards[0]?.panels[0]).toMatchObject({ title: "Release 0.9", config: { text: "**Freeze** Friday" } });
    expect(shell.one("ui-markdown").props.text).toBe("**Freeze** Friday");
    expect(shell.one("ui-grid-cell", { key: "p_n" }).id).toBe(cell.id);
    expect(shell.one("ui-icon-button", { label: "Actions for Release 0.9" })).toBeTruthy();
    expect(shell.one("ui-icon-button", { label: "Edit text of Release 0.9" }).props.disabled).toBe(false);
  });
});

describe("lent panels", () => {
  const runs = panel("p_r", "runner", "runs", [1, 1, 2, 3], { tab: "ci" });

  it("hosts an offered one in a ui-slot and saves what it writes back", async () => {
    const b = new FakeBackend([dash("d_1", "Today", [runs])]);
    b.list = { ...b.list, contributions: [{ plugin: "runner", id: "runs", title: "Runs", priority: 0, entry: {} }], plugins: [...b.list.plugins, { id: "runner", name: "Runner" }] };
    await start(b);
    const slot = shell.one("ui-slot");
    expect(slot.props).toMatchObject({ slot: "dashboard.panel", contribution: "runner.runs", context: { instance: "p_r", dashboard: "d_1", columns: 2, rows: "3", config: { tab: "ci" } } });
    expect(shell.one("ui-scroll").props.label).toBe("runs, scrollable");
    await press(slot, "config", { request: "r1", config: { tab: "main" } });
    expect(shell.sent("command").at(-1)).toMatchObject({ node: slot.id, name: "config-result", args: { request: "r1" } });
    expect(shell.one("ui-slot").props.context).toMatchObject({ config: { tab: "main" } });
    expect(shell.one("ui-slot").id).toBe(slot.id);
    await press(slot, "config", { request: "r2", config: { big: "y".repeat(20_000) } });
    expect(shell.sent("command").at(-1)).toMatchObject({ args: { request: "r2", error: expect.stringMatching(/the settings are .* 16 KB at most/) } });
    await press(slot, "config", { request: "r3", config: ["not", "an", "object"] });
    expect(shell.sent("command").at(-1)).toMatchObject({ args: { request: "r3", error: "Not saved: a panel's settings are an object of named values." } });
  });

  it("refuses a lent panel's setting that would make its context heavier than the shell allows, whatever the config limit", async () => {
    const b = new FakeBackend([dash("d_1", "Today", [runs])]);
    b.limits.maxConfigKB = 64;
    b.list = { ...b.list, contributions: [{ plugin: "runner", id: "runs", priority: 0, entry: {} }], plugins: [...b.list.plugins, { id: "runner", name: "Runner" }] };
    await start(b);
    const slot = shell.one("ui-slot");
    // 20,430 bytes of config: under the plugin's 64 KB, over 20,480 with instance, dashboard, columns and rows.
    await press(slot, "config", { request: "r1", config: { big: "y".repeat(20_420) } });
    expect(shell.sent("command").at(-1)).toMatchObject({ args: { request: "r1", error: expect.stringContaining("20 KB at most") } });
    expect(shell.calls.filter((c) => c.handler === "dashboard.save")).toHaveLength(0);
    await press(slot, "config", { request: "r2", config: { big: "y".repeat(20_000) } });
    expect(shell.sent("command").at(-1)).toEqual(expect.objectContaining({ args: { request: "r2" } }));
  });

  it("frames each panel: banded when lent, dashed when missing, named with its plugin", async () => {
    const b = new FakeBackend([dash("d_1", "Today", [runs, panel("p_t", "dashboard", "todos", [3, 1, 1, 3], { items: [] }), panel("p_g", "github", "prs", [4, 1, 1, 2])])]);
    b.list = { ...b.list, contributions: [{ plugin: "runner", id: "runs", title: "Runs", priority: 0, entry: {} }], plugins: [...b.list.plugins, { id: "runner", name: "Runner" }] };
    await start(b);
    const frames = shell.all("ui-panel");
    expect(frames.map((n) => n.props)).toEqual([{ label: "runs, lent by Runner", lent: true }, { label: "Todos" }, { label: "prs, from github", missing: true }]);
    for (const n of frames) expect(n.children.map((c) => shell.nodes.get(c)?.tag)).toEqual(["ui-row", "ui-divider", expect.stringMatching(/^ui-(scroll|stack)$/)]);
    expect(shell.text()).toContain("Runner");
  });

  it("tells the states apart by slot.list: failed, not added, switched off, broken, no longer offered", async () => {
    const at = (id: string, kind: string, column: number) => panel(id, kind === "prs" ? "github" : kind === "findings" ? "security" : "runner", kind, [column, 1, 1, 2]);
    const b = new FakeBackend([dash("d_1", "Today", [at("p_g", "prs", 1), at("p_s", "findings", 2), at("p_w", "svn", 3), at("p_o", "old", 4), panel("p_x", "runner", "gone", [1, 3, 1, 2])])]);
    b.list = {
      contributions: [],
      unavailable: [{ plugin: "security", reason: "failed", message: "exit code 101" }],
      errors: [{ plugin: "runner", contribution: "old", message: "\"width\" must be integer" }],
      plugins: [{ id: "dashboard", name: "Dashboard" }, { id: "runner", name: "Runner" }, { id: "security", name: "Security" }],
      withheld: [{ plugin: "runner", id: "svn", reason: "when" }],
      notAdded: [{ id: "demo", name: "Demo" }],
    };
    await start(b);
    expect(shell.all("ui-empty").map((e) => `${String(e.props.title)}: ${String(e.props.text)} ${shell.textOf(e)}`.trim())).toEqual([
      "Not added: This panel comes from the github plugin, which this workspace does not use. Add it…",
      expect.stringContaining("Plugin not loaded: The Security plugin did not load: exit code 101."),
      "Switched off: This panel is switched off in the Runner plugin's settings. Open its settings",
      expect.stringContaining("The Runner plugin no longer offers this panel as it is: \"width\" must be integer"),
      "No longer offered: The Runner plugin no longer offers this panel.",
    ]);
    expect(shell.all("ui-empty").every((e) => typeof e.props.icon === "string") && shell.reds().length === 0).toBe(true);
    expect(shell.all("ui-link").map((l) => l.props.href)).toEqual(["papote:settings/marketplace/github", "papote:settings/plugins/runner"]);
    // The failed plugin's panel keeps its menu; the others offer Remove only.
    await press(shell.one("ui-icon-button", { label: "Actions for findings" }));
    expect(shell.one("ui-menu", { open: true }).children.length).toBeGreaterThan(1);
  });

  it("says why a panel is not drawn: its plugin failed, or it is not offered here", async () => {
    const b = new FakeBackend([dash("d_1", "Today", [runs, panel("p_g", "github", "prs", [3, 1, 2, 2])])]);
    b.list = { ...b.list, unavailable: [{ plugin: "runner", reason: "failed", message: "exit code 101" }], plugins: [...b.list.plugins, { id: "runner", name: "Runner" }] };
    await start(b);
    expect(shell.all("ui-empty").map((e) => e.props.text)).toEqual([expect.stringContaining("The Runner plugin did not load: exit code 101."), expect.stringContaining("This panel comes from the github plugin")]);
    expect(shell.one("ui-link").props.href).toBe("papote:settings/marketplace/github");
    await press(shell.one("ui-icon-button", { label: "Actions for prs" }));
    const open = shell.one("ui-menu", { open: true });
    expect(open.children.map((c) => shell.nodes.get(c)?.props.label)).toEqual(["From github", "Remove"]);
  });
});

describe("the file", () => {
  it("says a change refused because the file changed, and reads it again", async () => {
    const b = new FakeBackend([dash("d_1", "Today", [panel("p_t", "dashboard", "todos", [1, 1, 1, 3], { items: [] })])]);
    await start(b);
    b.conflictNext = true;
    await shell.choose("Todos", "Half");
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "dashboard-save", tone: "danger", text: expect.stringContaining("Your last change was not saved") })]);
    expect(shell.calls.at(-1)?.handler).toBe("dashboards.read");
  });

  it("saves a menu change over the file as it is now, not as it was when the menu opened", async () => {
    const todos = panel("p_t", "dashboard", "todos", [1, 1, 1, 3], { items: [] });
    const b = new FakeBackend([dash("d_1", "Today", [todos])]);
    await start(b);
    await press(shell.one("ui-icon-button", { label: "Actions for Todos" }));
    // The Assistant adds a todo while the menu is open: the view follows.
    b.dashboards[0] = dash("d_1", "Today", [panel("p_t", "dashboard", "todos", [1, 1, 1, 3], { items: [{ id: "t_1", text: "Ship it", done: false }] })]);
    b.version += 1;
    shell.viewEvent("changed", { version: b.v });
    await shell.settle();
    await press(shell.one("ui-menu-item", { label: "Half" }), "select");
    expect(b.dashboards[0]?.panels[0]).toMatchObject({ width: 2, config: { items: [{ id: "t_1", text: "Ship it", done: false }] } });
    expect(shell.toasts()).toEqual([]);
  });

  it("keeps a right-clicked menu when the chooser was open, and the chooser through a redraw", async () => {
    const todos = panel("p_t", "dashboard", "todos", [1, 1, 1, 3], { items: [] });
    const b = new FakeBackend([dash("d_1", "Today", [todos])]);
    await start(b);
    // Two slots: the columns beside the panel, and the whole row after it, which the command uses.
    expect(shell.all("ui-button").filter((n) => shell.textOf(n).startsWith("Add a panel"))).toHaveLength(2);
    shell.viewEvent("add-panel");
    await shell.settle();
    const chooser = shell.one("ui-popover", { open: true });
    expect(chooser.props).toMatchObject({ label: "Add a panel here: 4 columns wide", width: 26 });
    shell.viewEvent("changed", { version: b.v });
    await shell.settle();
    expect(shell.one("ui-popover", { open: true }).id).toBe(chooser.id);
    const head = shell.all("ui-row", { justify: "between" }).find((r) => shell.textOf(r).startsWith("Todos"));
    expect(head).toBeTruthy();
    await press(head as Node, "contextmenu", { x: 5, y: 5 });
    expect(shell.all("ui-popover", { open: true })).toHaveLength(0);
    shell.viewEvent("changed", { version: b.v });
    await shell.settle();
    expect(shell.one("ui-menu", { open: true })).toBeTruthy();
  });

  it("says an unreadable file in a toast, and Dashboards not loaded in its place, with Retry and nothing to change", async () => {
    const b = new FakeBackend([]);
    b.state = "unreadable";
    b.reason = "it has git conflict markers (line 41) and is not valid JSON";
    await start(b);
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "dashboard-read", tone: "danger", text: expect.stringContaining("dashboards.json: it has git conflict markers (line 41)"), action: { label: "Retry" } })]);
    expect(shell.one("ui-empty").props).toMatchObject({ title: "Dashboards not loaded", text: expect.stringContaining("Nothing is saved over") });
    expect(shell.all("ui-button").some((n) => shell.textOf(n) === "Add a panel")).toBe(false);
    expect(shell.byText("ui-button", "Retry")).toBeTruthy();
    expect(shell.all("ui-link").map((l) => [l.props.href, shell.textOf(l)])).toEqual([["papote:files/.papote/dashboard", "Open the file's folder"]]);
  });

  it("follows a change made elsewhere when the backend says so", async () => {
    const b = new FakeBackend([dash("d_1", "Today")]);
    await start(b);
    b.dashboards[0] = dash("d_1", "Renamed");
    b.version += 1;
    shell.viewEvent("changed", { version: b.v });
    await shell.settle();
    expect(shell.one("ui-tab").props.label).toBe("Renamed");
  });
});

describe("several dashboards", () => {
  const two = () => new FakeBackend([dash("d_1", "Today", [panel("p_t", "dashboard", "todos", [1, 1, 1, 3], { items: [{ id: "t_1", text: "a", done: true }, { id: "t_2", text: "b", done: false }] })]), dash("d_2", "Release")]);

  it("shows the path's dashboard, and says when there is no such one", async () => {
    await start(two(), ["d_2"]);
    expect(shell.one("ui-tab", { current: true }).props.label).toBe("Release");
    shell.context(["d_9"]);
    await shell.settle();
    expect(shell.one("ui-empty").props.title).toBe("No such dashboard");
    await press(shell.byText("ui-button", "Open the first one"));
    expect(shell.sent("navigate").at(-1)).toMatchObject({ path: [] });
  });

  it("moves the current dashboard with Alt+→, and counts what a delete takes", async () => {
    await start(two());
    await press(shell.one("ui-tabs"), "key", { name: "Alt+ArrowRight", mods: { ctrl: false, shift: false, alt: true, meta: false } });
    expect(shell.calls.find((c) => c.handler === "dashboards.order")?.args).toEqual({ version: "v1", ids: ["d_2", "d_1"] });
    expect(shell.all("ui-tab").map((t) => t.props.label)).toEqual(["Release", "Today"]);
    const bar = shell.one("ui-page-toolbar", { label: "Dashboard actions", overflowLabel: "Actions for Today" });
    const items = () => (bar.props.items as { key: string; show?: string; disabled?: boolean }[]).map((i) => `${i.key}:${i.show ?? "always"}${i.disabled === true ? ":off" : ""}`);
    expect(items()).toEqual(["add-panel:always", "details:menu", "left:menu", "right:menu:off", "delete:menu"]);
    expect(shell.one("ui-page-header", { title: "Dashboard" }).props).toMatchObject({ lead: "tabs", meta: "1 panel" });
    await press(bar, "press", { key: "left" });
    expect(shell.all("ui-tab").map((t) => t.props.label)).toEqual(["Today", "Release"]);
    expect(shell.sent("announce").at(-1)).toMatchObject({ text: "Today moved to place 1." });
    expect(items().slice(2, 4)).toEqual(["left:menu:off", "right:menu"]);
    await press(bar, "press", { key: "delete" });
    const dialog = shell.one("ui-confirm", { open: true });
    expect(dialog.props.title).toBe("Delete Today?");
    expect(dialog.props.text).toContain("Its 1 panel and 2 todos are deleted too.");
  });

  it("moves the focused dashboard with Alt+←, not the current one, and says where it went", async () => {
    await start(new FakeBackend([dash("d_1", "Today"), dash("d_2", "Release"), dash("d_3", "Ops")]));
    await press(shell.one("ui-tabs"), "key", { name: "Alt+ArrowLeft", mods: { ctrl: false, shift: false, alt: true, meta: false }, key: "d_3" });
    expect(shell.calls.find((c) => c.handler === "dashboards.order")?.args).toEqual({ version: "v1", ids: ["d_1", "d_3", "d_2"] });
    expect(shell.one("ui-tab", { current: true }).props.label).toBe("Today");
    expect(shell.sent("announce").at(-1)).toMatchObject({ text: "Ops moved to place 2." });
  });

  it("creates a dashboard from the command and goes to it", async () => {
    await start(two());
    shell.viewEvent("new-dashboard");
    await shell.settle();
    expect(shell.sent("navigate").at(-1)).toMatchObject({ path: ["d_3"] });
  });

  it("lets its tabs lead the header at every width: no title icon, no picker, Add panel primary in the bar", async () => {
    for (const size of ["wide", "compact"]) {
      await start(two(), [], size);
      const header = shell.one("ui-page-header", { title: "Dashboard" });
      expect(header.props.lead).toBe("tabs");
      expect(header.props.icon).toBeUndefined();
      expect(shell.one("ui-tabs").props.collapse).toBeUndefined();
      expect(shell.all("ui-tab")).toHaveLength(2);
      expect(shell.all("ui-chip")).toHaveLength(0);
      const add = (shell.one("ui-page-toolbar").props.items as { key: string; tone?: string; show?: string; icon?: string }[])[0];
      // Not "plus": below 24 rem only its icon shows, beside the strip's "+" of New dashboard.
      expect(add).toMatchObject({ key: "add-panel", tone: "primary", icon: "grid-2x2-plus" });
      expect(shell.one("ui-tabs").props.addLabel).toBe("New dashboard");
      expect(add?.show).toBeUndefined();
    }
  });
});

describe("dragging on the grid (a stub of the shell's editable grid)", () => {
  const todos = () => panel("p_t", "dashboard", "todos", [1, 1, 1, 3], { items: [] });
  const note = () => panel("p_n", "dashboard", "note", [2, 1, 1, "fit"], { text: "# Hi" });
  const saves = () => shell.calls.filter((c) => c.handler === "dashboard.save");
  const where = () => backend.dashboards[0]?.panels.map((x) => `${x.id}@${x.row},${x.column}:${x.width}x${x.height}`);

  it("makes the grid editable on a wide page, with the rows' limit, and not in one column", async () => {
    await start(new FakeBackend([dash("d_1", "Today", [todos()])]));
    expect(shell.one("ui-grid").props).toMatchObject({ editable: true, maxRows: 8, fixedRows: true, columns: 4, fold: false });
    expect(shell.one("ui-grid").events).toEqual(expect.arrayContaining(["move", "resize"]));
    await start(new FakeBackend([dash("d_1", "Today", [todos()])]), [], "compact");
    expect(shell.one("ui-grid").props).toMatchObject({ editable: false, fold: true });
  });

  it("saves a move, pushing the panel in the way down, and keeps the moved frame in the tree", async () => {
    await start(new FakeBackend([dash("d_1", "Today", [todos(), note()])]));
    const moving = shell.one("ui-grid-cell", { key: "p_n" });
    await press(shell.one("ui-grid"), "move", { key: "p_n", column: 1, row: 1 });
    expect(saves()).toHaveLength(1);
    expect(where()).toEqual(["p_n@1,1:1xfit", "p_t@2,1:1x3"]);
    expect(shell.one("ui-grid-cell", { key: "p_n" }).id).toBe(moving.id);
    expect(shell.one("ui-grid-cell", { key: "p_n" }).props).toMatchObject({ column: 1, row: 1 });
    expect(shell.one("ui-grid-cell", { key: "p_t" }).props).toMatchObject({ column: 1, row: 2 });
    const grid = shell.one("ui-grid");
    expect(grid.children.map((id) => shell.nodes.get(id)?.props.key).filter((k) => k !== undefined)).toEqual(["p_n", "p_t"]);
  });

  it("saves a resize with its size clamped, and the panels it reaches pushed down", async () => {
    await start(new FakeBackend([dash("d_1", "Today", [todos(), note()])]));
    const cell = shell.one("ui-grid-cell", { key: "p_t" });
    await press(shell.one("ui-grid"), "resize", { key: "p_t", columns: 9, rows: 20 });
    expect(where()).toEqual(["p_t@1,1:4x8", "p_n@9,2:1xfit"]);
    expect(shell.one("ui-grid-cell", { key: "p_t" }).props).toMatchObject({ columns: 4, rows: 8 });
    expect(shell.one("ui-grid-cell", { key: "p_t" }).id).toBe(cell.id);
    await press(shell.one("ui-grid"), "resize", { key: "p_n", columns: 2, rows: "fit" });
    expect(where()).toEqual(["p_t@1,1:4x8", "p_n@9,2:2xfit"]);
  });

  it("keeps the cell and its title when a panel goes from fitting to a fixed height and back", async () => {
    await start(new FakeBackend([dash("d_1", "Today", [todos(), note()])]));
    const cell = shell.one("ui-grid-cell", { key: "p_n" });
    const handle = shell.all("ui-grid-handle").find((h) => shell.textOf(h) === "note");
    await press(shell.one("ui-grid"), "resize", { key: "p_n", columns: 1, rows: 2 });
    expect(where()).toEqual(["p_t@1,1:1x3", "p_n@1,2:1x2"]);
    expect(shell.one("ui-grid-cell", { key: "p_n" }).id).toBe(cell.id);
    expect(shell.all("ui-grid-handle").map((h) => h.id)).toContain(handle?.id);
    expect(shell.one("ui-scroll", { label: "note, scrollable" })).toBeTruthy();
    expect(shell.one("ui-markdown").props.text).toBe("# Hi");
    await press(shell.one("ui-grid"), "resize", { key: "p_n", columns: 1, rows: "fit" });
    expect(shell.all("ui-scroll", { label: "note, scrollable" })).toHaveLength(0);
    expect(shell.one("ui-grid-cell", { key: "p_n" }).id).toBe(cell.id);
    expect(shell.one("ui-markdown").props.text).toBe("# Hi");
  });

  it("saves nothing for a drop that changes nothing, a panel not here, or a payload that is not one", async () => {
    await start(new FakeBackend([dash("d_1", "Today", [todos(), note()])]));
    const grid = shell.one("ui-grid");
    await press(grid, "move", { key: "p_t", column: 1, row: 1 });
    await press(grid, "resize", { key: "p_n", columns: 1, rows: "fit" });
    await press(grid, "move", { key: "p_gone", column: 3, row: 2 });
    await press(grid, "resize", { key: "p_t", columns: "wide", rows: 2 });
    await press(grid, "move", null);
    expect(saves()).toHaveLength(0);
  });

  it("builds a Todos or lent panel's body again between fitting and a fixed height, touching no node it does not hold", async () => {
    const b = new FakeBackend([dash("d_1", "Today", [todos(), panel("p_r", "runner", "runs", [2, 1, 1, 3])])]);
    b.list = { ...b.list, contributions: [{ plugin: "runner", id: "runs", priority: 0, entry: {} }], plugins: [...b.list.plugins, { id: "runner", name: "Runner" }] };
    await start(b);
    for (const key of ["p_t", "p_r"]) {
      await press(shell.one("ui-grid"), "resize", { key, columns: 1, rows: "fit" });
      await press(shell.one("ui-grid"), "resize", { key, columns: 1, rows: 2 });
    }
    // A title changed elsewhere relabels the frame, the pencil and the scroll box only.
    b.dashboards[0] = dash("d_1", "Today", (b.dashboards[0]?.panels ?? []).map((p) => ({ ...p, title: `${p.title}!` })));
    b.version += 1;
    shell.viewEvent("changed", { version: b.v });
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.all("ui-panel").map((n) => n.props.label)).toEqual(["Todos!", "runs!, lent by Runner"]);
  });

  it("refuses a drop or a menu change that would push a panel below row 1000, saving nothing", async () => {
    const low = panel("p_n", "dashboard", "note", [1, 1000, 1, 1], { text: "x" });
    await start(new FakeBackend([dash("d_1", "Today", [low, panel("p_t", "dashboard", "todos", [2, 1000, 1, 1], { items: [] })])]));
    await shell.choose("note", "Half");
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "dashboard-save", tone: "danger", text: expect.stringContaining("There is no room") })]);
    expect(shell.text()).not.toContain("There is no room");
    await press(shell.one("ui-grid"), "move", { key: "p_t", column: 1, row: 1000 });
    expect(saves()).toHaveLength(0);
    expect(where()).toEqual(["p_n@1000,1:1x1", "p_t@1000,2:1x1"]);
  });

  it("keeps the panel moved by the menu in the tree", async () => {
    await start(new FakeBackend([dash("d_1", "Today", [todos(), note()])]));
    const cell = shell.one("ui-grid-cell", { key: "p_n" });
    await shell.choose("note", "Move earlier");
    expect(where()).toEqual(["p_n@1,1:1xfit", "p_t@1,2:1x3"]);
    expect(shell.one("ui-grid-cell", { key: "p_n" }).id).toBe(cell.id);
    expect(shell.sent("announce").at(-1)).toEqual({ t: "announce", text: "note moved to place 1." });
  });

  it("says each menu change once saved, a failure in its toast (read out as it is), and not a drop (the grid says those)", async () => {
    await start(new FakeBackend([dash("d_1", "Today", [todos(), note()])]));
    const menu = (item: string) => shell.choose("Todos", item);
    await menu("Half");
    expect(shell.sent("announce").at(-1)).toMatchObject({ text: "Todos: width Half." });
    await menu("Fits its content");
    expect(shell.sent("announce").at(-1)).toMatchObject({ text: "Todos: height Fits its content." });
    backend.failNext = "disk full";
    await menu("Full");
    expect(shell.told("danger")).toEqual([expect.stringContaining("Could not save the layout: disk full")]);
    const said = shell.sent("announce").length;
    await press(shell.one("ui-grid"), "move", { key: "p_n", column: 4, row: 1 });
    expect(shell.sent("announce")).toHaveLength(said);
    await menu("Remove");
    expect(shell.sent("announce").at(-1)).toMatchObject({ text: "Todos removed." });
  });
});
