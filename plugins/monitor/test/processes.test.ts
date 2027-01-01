// The Processes page: its model (the tree, `pid:` and text filters, sorting, the query) in plain
// unit tests, then the page in the tab against a stand-in shell (rows, filter in the address,
// greyed ancestors, the drawer and its history, a process over an alert).

import { afterEach, describe, expect, it, vi } from "vitest";
// First, so the test is a view's worker before processes.ts (and the kept values it declares) loads.
import "./loadTab.ts";
import { asAlerts, asProcesses, type Alerts, type Proc } from "../views/shared/answers.ts";
import { alertOfFilter, alertsOn } from "../views/pages/alerts/model.ts";
import { selectedPid } from "../views/pages/processes.ts";
import { buildTree, commandLine, compare, kindCounts, matches, otherAsProc, othersOf, parseFilter, readQuery, visibleRows, writeQuery, type Query } from "../views/pages/processes/model.ts";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";
import { ALERTS, AT, OTHERS, backend, processesAnswer } from "./fixtures.ts";

const MB = 1024 ** 2;

function proc(pid: number, parentPid: number | null, name: string, rssMb: number, more: Partial<Proc> = {}): Proc {
  return {
    pid, parentPid, depth: 0, name, kind: "other", counted: true, cpuPercent: 0, rssBytes: rssMb * MB,
    peakCpuPercent: 0, peakRssBytes: rssMb * MB, startedAt: AT - pid, owner: null, ...more,
  };
}

/** The mockup's tree, cut down: the server, rust-analyzer and its macro server, an agent, a shell with node under it. */
const PROCS: Proc[] = [
  proc(18244, null, "papote-server", 182, { kind: "server", cpuPercent: 2.1 }),
  proc(17702, 18244, "rust-analyzer", 1270, { kind: "lsp", cpuPercent: 9.6, command: ["C:\\rust\\rust-analyzer.exe"] }),
  proc(17790, 17702, "rust-analyzer-proc-macro-srv", 86, { kind: "lsp" }),
  proc(22610, 18244, "claude", 512, { kind: "agent", cpuPercent: 4.8, command: ["claude.exe", "--model", "claude-opus-5-5"] }),
  proc(20412, 18244, "pwsh", 84, { kind: "terminal" }),
  proc(20530, 20412, "node", 62, { kind: "terminal", script: "pnpm dev", command: ["node", "C:\\Program Files\\pnpm\\pnpm.cjs", "dev"] }),
];

const TREE: Query = readQuery({});
const pids = (rows: { proc: Proc }[]) => rows.map((r) => r.proc.pid);

describe("the query", () => {
  it("defaults to memory, largest first, as a tree, and writes nothing for the defaults", () => {
    expect(TREE).toEqual({ filter: "", kind: null, sort: "memory", dir: "desc", flat: false, all: false });
    expect(writeQuery(TREE)).toEqual({});
  });

  it("reads and writes every choice, and ignores what it does not know", () => {
    const q = readQuery({ filter: "pid:17702", kind: "lsp", sort: "name", dir: "desc", view: "flat", range: "1h" });
    expect(q).toEqual({ filter: "pid:17702", kind: "lsp", sort: "name", dir: "desc", flat: true, all: false });
    expect(writeQuery(q)).toEqual({ filter: "pid:17702", kind: "lsp", sort: "name", dir: "desc", view: "flat" });
    expect(readQuery({ sort: "size", kind: "daemon", dir: "up" })).toEqual(TREE);
    expect(readQuery({ sort: "name" }).dir).toBe("asc");
  });

  it("keeps All processes in the address as all=1, and reads nothing else as on", () => {
    const q = readQuery({ all: "1", range: "1h" });
    expect(q.all).toBe(true);
    expect(writeQuery(q)).toEqual({ all: "1" });
    expect(writeQuery(readQuery(writeQuery(q)))).toEqual({ all: "1" });
    expect(readQuery({ all: "true" }).all).toBe(false);
    expect(readQuery({ all: "0" }).all).toBe(false);
  });

  it("reads the selected PID from the path", () => {
    expect(selectedPid(["17702"])).toBe(17702);
    expect(selectedPid([])).toBeNull();
    expect(selectedPid(["abc"])).toBeNull();
  });
});

describe("the filter", () => {
  it("reads pid: with one or several PIDs, any case and spacing", () => {
    expect(parseFilter("pid:17702")).toEqual({ kind: "pid", pids: [17702] });
    expect(parseFilter("  PID : 1, 2 3 ")).toEqual({ kind: "pid", pids: [1, 2, 3] });
    expect(parseFilter("pid:")).toEqual({ kind: "pid", pids: [] });
    expect(parseFilter("pid:abc")).toEqual({ kind: "pid", pids: [] });
    expect(parseFilter("")).toEqual({ kind: "none" });
    expect(parseFilter("Rust  Analyzer")).toEqual({ kind: "text", words: ["rust", "analyzer"] });
  });

  it("matches the name, the script, the PID and the command line, every word", () => {
    const [server, ra, , claude, , node] = PROCS as [Proc, Proc, Proc, Proc, Proc, Proc];
    expect(matches(ra, parseFilter("analyzer"))).toBe(true);
    expect(matches(ra, parseFilter("177"))).toBe(true);
    expect(matches(claude, parseFilter("opus"))).toBe(true);
    expect(matches(node, parseFilter("pnpm dev"))).toBe(true);
    expect(matches(node, parseFilter("pnpm vite"))).toBe(false);
    expect(matches(server, parseFilter("pid:18244"))).toBe(true);
    expect(matches(server, parseFilter("pid:1824"))).toBe(false);
    expect(matches(server, parseFilter("pid:"))).toBe(false);
  });
});

describe("the tree", () => {
  it("is built by parentPid; an unknown parent or a loop makes a root", () => {
    const roots = buildTree([...PROCS, proc(1, 999, "orphan", 1), proc(2, 3, "a", 1), proc(3, 2, "b", 1)]);
    expect(roots.map((r) => r.proc.pid)).toEqual([18244, 1, 3]);
    expect(roots[0]?.children.map((c) => c.proc.pid)).toEqual([17702, 22610, 20412]);
    expect(roots[2]?.children.map((c) => c.proc.pid)).toEqual([2]);
  });

  it("sorts by memory within each parent, each row at its depth in the tree", () => {
    const { rows, matched, total } = visibleRows(PROCS, TREE, new Set());
    expect(pids(rows)).toEqual([18244, 17702, 17790, 22610, 20412, 20530]);
    expect(rows.map((r) => r.depth)).toEqual([0, 1, 2, 1, 1, 2]);
    expect(rows.map((r) => r.parent)).toEqual([true, true, false, false, true, false]);
    expect(rows.every((r) => !r.context)).toBe(true);
    expect([matched, total]).toEqual([6, 6]);
  });

  it("sorts by any column, either way, ties by PID", () => {
    expect(pids(visibleRows(PROCS, readQuery({ sort: "name" }), new Set()).rows)).toEqual([18244, 22610, 20412, 20530, 17702, 17790]);
    expect(pids(visibleRows(PROCS, readQuery({ sort: "cpu", dir: "asc" }), new Set()).rows)).toEqual([18244, 20412, 20530, 22610, 17702, 17790]);
    const [a, b] = [proc(5, null, "x", 1), proc(4, null, "x", 1)];
    expect(compare(a, b, "memory")).toBeGreaterThan(0);
    expect(compare(proc(1, null, "x", 1, { startedAt: 10 }), proc(2, null, "x", 1, { startedAt: 20 }), "uptime")).toBeGreaterThan(0);
  });

  it("sorts globally when flat, every row at depth 0", () => {
    const { rows } = visibleRows(PROCS, readQuery({ view: "flat" }), new Set());
    expect(pids(rows)).toEqual([17702, 22610, 18244, 17790, 20412, 20530]);
    expect(rows.every((r) => r.depth === 0 && !r.parent)).toBe(true);
  });

  it("folds a collapsed parent", () => {
    const { rows } = visibleRows(PROCS, TREE, new Set([17702, 20412]));
    expect(pids(rows)).toEqual([18244, 17702, 22610, 20412]);
    expect(rows.find((r) => r.proc.pid === 17702)?.expanded).toBe(false);
  });

  it("keeps a match, what it started, and its ancestors greyed", () => {
    const { rows, matched } = visibleRows(PROCS, readQuery({ filter: "pid:17702" }), new Set());
    expect(pids(rows)).toEqual([18244, 17702, 17790]);
    expect(rows.map((r) => r.context)).toEqual([true, false, false]);
    expect(matched).toBe(2);
    const flat = visibleRows(PROCS, readQuery({ filter: "pid:17702", view: "flat" }), new Set());
    expect(pids(flat.rows)).toEqual([17702, 17790]);
  });

  it("narrows to a kind, its parents greyed, and to nothing on no match", () => {
    const { rows } = visibleRows(PROCS, readQuery({ kind: "terminal" }), new Set());
    expect(pids(rows)).toEqual([18244, 20412, 20530]);
    expect(rows.map((r) => r.context)).toEqual([true, false, false]);
    expect(visibleRows(PROCS, readQuery({ filter: "nothing-like-it" }), new Set()).rows).toEqual([]);
    expect(kindCounts(PROCS)).toEqual({ server: 1, agent: 1, lsp: 2, plugin: 0, terminal: 2, other: 0 });
  });

  it("writes the command line with arguments that hold spaces quoted", () => {
    expect(commandLine(PROCS[5] as Proc)).toBe('node "C:\\Program Files\\pnpm\\pnpm.cjs" dev');
    expect(commandLine(proc(1, null, "x", 1, { exe: "C:\\x.exe" }))).toBe("C:\\x.exe");
    expect(commandLine(proc(1, null, "x", 1))).toBeNull();
  });
});

describe("the other processes", () => {
  const OTHER = OTHERS.map(otherAsProc);
  const show = (q: Record<string, string>) => visibleRows(PROCS, readQuery({ all: "1", ...q }), new Set(), OTHER, { cpuPercent: 4.5, rssBytes: 1330 * MB });

  it("are parsed as untrusted data: a bad row is dropped, the totals are summed when missing", () => {
    const answer = asProcesses({
      ...processesAnswer("10m", true),
      others: [...OTHERS, { pid: "x", name: "bad" }, null, { pid: 9, name: "ok", cpuPercent: 1, rssBytes: 2, command: ["a", 5] }],
      othersTotal: { cpuPercent: "x" },
    });
    expect(answer?.others?.map((o) => o.pid)).toEqual([4100, 5200, 6300, 9]);
    // A command line sent anyway is not kept: another program's may hold its token.
    expect(answer?.others?.[3]).toEqual({ pid: 9, parentPid: null, name: "ok", exe: null, startedAt: 0, cpuPercent: 1, rssBytes: 2 });
    expect(answer?.othersTotal?.rssBytes).toBe(1330 * MB + 2);
    expect(asProcesses(processesAnswer())?.others).toBeUndefined();
    expect(asProcesses(processesAnswer())?.othersTotal).toBeUndefined();
  });

  it("are absent unless All processes is on", () => {
    const off = visibleRows(PROCS, TREE, new Set(), OTHER);
    expect(off.others).toEqual([]);
    expect(off.group).toBeNull();
    expect(othersOf(asProcesses(processesAnswer("10m", true)), { all: false })).toEqual([]);
  });

  it("follow Papote's rows, flat, with the computer's totals, and count apart from Papote's", () => {
    const shown = show({});
    expect(pids(shown.others)).toEqual([4100, 5200, 6300]);
    expect(shown.others.every((r) => r.other === true && r.depth === 0 && !r.parent)).toBe(true);
    expect(shown.group).toMatchObject({ count: 3, total: 3, cpuPercent: 4.5, rssBytes: 1330 * MB });
    expect([shown.matched, shown.total]).toEqual([6, 6]);
    expect(kindCounts(PROCS).other).toBe(0);
  });

  it("are sorted and filtered like the others rows", () => {
    expect(pids(show({ sort: "name", dir: "desc" }).others)).toEqual([6300, 5200, 4100]);
    expect(pids(show({ sort: "cpu" }).others)).toEqual([4100, 5200, 6300]);
    expect(pids(show({ sort: "pid", dir: "asc" }).others)).toEqual([4100, 5200, 6300]);
    const text = show({ filter: "svchost" });
    expect(pids(text.others)).toEqual([6300]);
    expect(text.group).toMatchObject({ count: 1, total: 3, rssBytes: 30 * MB });
    expect(pids(show({ filter: "pid:5200" }).others)).toEqual([5200]);
    // The executable's path.
    expect(pids(show({ filter: "windows" }).others)).toEqual([6300]);
    expect(show({ filter: "nothing-like-it" }).group).toBeNull();
  });

  it("are left out while a kind is chosen", () => {
    const shown = show({ kind: "lsp" });
    expect(shown.others).toEqual([]);
    expect(shown.group).toBeNull();
  });
});

// The page in the tab.

describe("the alerts' culprits", () => {
  const alerts = asAlerts(ALERTS) as Alerts;

  it("finds the alerts naming a process, and the alert a pid: filter came from", () => {
    expect(alertsOn(alerts, 17702).map((a) => a.id)).toEqual(["memory"]);
    expect(alertsOn(alerts, 17800)).toEqual([]);
    expect(alertsOn(null, 17702)).toEqual([]);
    expect(alertOfFilter(alerts, "pid:17702")?.id).toBe("memory");
    expect(alertOfFilter(alerts, " PID : 17702 ")?.id).toBe("memory");
    expect(alertOfFilter(alerts, "pid:17702,17800")).toBeNull();
    expect(alertOfFilter(alerts, "17702")).toBeNull();
    expect(alertOfFilter(alerts, "pid:17800")).toBeNull();
  });
});

let shell: FakeShell;
let running: FakeShell | null = null;

async function stop(): Promise<void> {
  if (!running) return;
  running.post({ t: "dispose" });
  await running.settle();
  running = null;
}

async function start(path: string[], query: Record<string, string> = {}, handlers: Record<string, Handler> = backend()): Promise<void> {
  await stop();
  shell = new FakeShell(handlers);
  running = shell;
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(path, query, "wide");
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

afterEach(stop);

const navigates = () => shell.messages.filter((m) => (m as { t?: string }).t === "navigate") as Record<string, unknown>[];

describe("the page", () => {
  it("draws a row per process, largest first under the server, with links to each one's details", async () => {
    await start(["processes"]);
    const rows = shell.all("ui-table-row");
    expect(rows).toHaveLength(3);
    expect(shell.textOf(rows[0] as never)).toContain("papote-server");
    expect(shell.textOf(rows[1] as never)).toContain("rust-analyzer");
    expect(shell.textOf(rows[2] as never)).toContain("node");
    const table = shell.one("ui-table");
    // Sortable headings, the sort in force on the table, the owner, kind and uptime columns hidden when narrow.
    expect(table.props.columns).toContainEqual({ label: "Memory", align: "end", sortable: true });
    expect(table.props.columns).toContainEqual({ label: "Kind", sortable: true, hideBelow: "regular" });
    expect(table.props.columns).toContainEqual({ label: "Owner", hideBelow: "regular" });
    const narrow = (table.props.columns as { label: string; hideBelow?: string }[]).filter((c) => c.hideBelow === undefined).map((c) => c.label);
    expect(narrow).toEqual(["Name", "PID", "CPU", "Memory", "State", ""]);
    expect(table.props.sort).toEqual({ column: 5, dir: "desc" });
    const first = shell.all("ui-table-row")[0];
    expect(first?.props).toMatchObject({ key: "18244", depth: 0, expandable: true, expanded: true });
    expect(shell.all("ui-table-row")[1]?.props).toMatchObject({ key: "17702", depth: 1 });
    expect(shell.one("ui-link", { href: "papote:monitor/processes/17702?range=10m" })).toBeTruthy();
    expect(shell.text()).not.toMatch(/\bStop\b/);
  });

  it("draws each row on one line: the name's link is the first cell, beside the tree's chevron, and no figure wraps", async () => {
    await start(["processes"]);
    const columns = (shell.one("ui-table").props.columns as unknown[]).length;
    for (const row of shell.all("ui-table-row")) {
      const cells = row.children.map((id) => shell.nodes.get(id) as Node);
      expect(cells).toHaveLength(columns);
      // An inline cell: a stack, a row or a text is a block, and drops under the chevron the table draws.
      expect(cells[0]?.tag).toBe("ui-link");
      // One line: a squeezed Name column never breaks the name ("papote-server") in the middle.
      expect(cells[0]?.props.truncate).toBe(true);
      // The owner and what the row runs, side by side.
      expect(cells[1]?.tag).toBe("ui-row");
      expect(cells[1]?.props.wrap ?? false).toBe(false);
      const texts = [...shell.walk(row.id)].filter((n) => n.tag === "ui-text");
      expect(texts.every((t) => t.props.truncate === true)).toBe(true);
      expect([...shell.walk(row.id)].some((n) => n.tag === "ui-progress" || n.tag === "ui-stack" && n.children.length > 1)).toBe(false);
    }
    expect(shell.textOf(shell.nodes.get(shell.all("ui-table-row")[0]?.children[1] ?? "") as Node)).toBe("this Papote");
  });

  it("opens the row's menu where a right-click or the Menu key asks, and on its ⋯ button", async () => {
    await start(["processes"]);
    shell.event(shell.one("ui-table"), "rowcontextmenu", { key: "17702", x: 40, y: 60, via: "mouse" });
    await shell.settle();
    expect(shell.one("ui-menu").props).toMatchObject({ open: true, at: { x: 40, y: 60 }, anchor: null });
    const more = shell.one("ui-icon-button", { label: "Actions for rust-analyzer 17702" });
    shell.event(more, "press");
    await shell.settle();
    expect(shell.one("ui-menu").props).toMatchObject({ open: true, at: null, anchor: more.id });
  });

  it("puts the filter in the address and greys the ancestors of a pid: match", async () => {
    await start(["processes"]);
    shell.event(shell.one("ui-text-field"), "input", { value: "pid:17702" });
    await shell.settle();
    expect(navigates().at(-1)).toMatchObject({ path: ["processes"], query: { filter: "pid:17702", range: "10m" }, replace: true });
    shell.address(["processes"], { filter: "pid:17702" });
    await shell.settle();
    expect(shell.all("ui-table-row")).toHaveLength(2);
    expect(shell.text()).toContain("parent, not matching");
    expect(shell.text()).toContain("1 of 3 processes match");
    shell.event(shell.byText("ui-button", "Show all 3"), "press");
    await shell.settle();
    expect(navigates().at(-1)).toMatchObject({ path: ["processes"], query: { range: "10m" } });
  });

  it("opens the drawer the address names and reads its history by pid and startedAt", async () => {
    const history = vi.fn<Handler>((args) => ({ range: "10m", process: { pid: 17702, startedAt: AT - 900, name: "rust-analyzer", kind: "lsp", lastSeen: AT }, points: [[AT - 60, 9, 1.2 * 1024 ** 3, 10, 1.25 * 1024 ** 3]], args }));
    await start(["processes", "17702"], {}, backend({ history }));
    expect(history).toHaveBeenCalledWith(expect.objectContaining({ pid: 17702, startedAt: AT - 900, range: "10m" }));
    const text = shell.text();
    expect(shell.one("ui-kv-item", { label: "Command line" })).toBeTruthy();
    expect(text).toContain("See on Memory");
    const copies = shell.all("ui-copy-button");
    expect(copies.find((c) => c.props.label === "Copy PID")?.props.text).toBe("17702");
    const copyCommand = copies.find((c) => c.props.label === "Copy command line");
    // This process has no readable command line: nothing to copy, so the button is off.
    expect(copyCommand?.props.text).toBe("");
    expect(copyCommand?.props.disabled).toBe(true);
    expect(shell.one("ui-panel", { label: "Details of rust-analyzer 17702" })).toBeTruthy();
    expect(shell.all("ui-chart").some((c) => c.props.kind === "area" && (c.props.series as { values: number[] }[])[0]?.values.length === 1)).toBe(true);
    // Its header: the name, the PID, the state as the table's dot says it, and Close, which goes back to the list.
    const header = shell.find("ui-page-header", (n) => n.props.title === "rust-analyzer");
    expect(header.props).toMatchObject({ meta: "17702", badge: { tone: expect.any(String) } });
    const close = shell.find("ui-page-toolbar", (n) => (n.props.items as { key: string }[] | undefined)?.some((i) => i.key === "close") === true);
    shell.event(close, "press", { key: "close" });
    await shell.settle();
    expect(shell.messages.filter((m) => (m as { t?: string }).t === "navigate").at(-1)).toMatchObject({ path: ["processes"] });
  });

  it("asks for the others only while All processes is on, and draws them under a group header", async () => {
    const processes = vi.fn<Handler>((args) => processesAnswer(String(args.range ?? "1h"), args.all === true));
    await start(["processes"], {}, backend({ processes }));
    expect(processes.mock.calls.every(([a]) => !("all" in a))).toBe(true);
    expect(shell.all("ui-table-row")).toHaveLength(3);
    const box = shell.one("ui-checkbox", { label: "All processes" });
    expect(box.props.checked).toBe(false);
    shell.event(box, "change", { checked: true });
    await shell.settle();
    expect(navigates().at(-1)).toMatchObject({ path: ["processes"], query: { all: "1", range: "10m" }, replace: true });
    shell.address(["processes"], { all: "1" });
    await shell.settle();
    expect(processes).toHaveBeenLastCalledWith(expect.objectContaining({ all: true }));
    const rows = shell.all("ui-table-row");
    expect(rows).toHaveLength(7);
    expect(shell.textOf(rows[3] as never)).toContain("Other processes (3)");
    expect(shell.textOf(rows[4] as never)).toContain("chrome");
    expect(shell.text()).toContain("3 other processes on the computer, not Papote's");
    // The kind chips count only Papote's processes.
    expect(shell.one("ui-chip", { label: "All 3" })).toBeTruthy();
    shell.address(["processes"], {});
    await shell.settle();
    expect(processes.mock.calls.at(-1)?.[0]).not.toHaveProperty("all");
    expect(shell.all("ui-table-row")).toHaveLength(3);
  });

  it("draws at most 50 other processes, so no message goes over the shell's 1 MB (batch-too-large)", async () => {
    // A computer runs hundreds of processes, with long command lines.
    const many = Array.from({ length: 400 }, (_, i) => ({
      pid: 20000 + i, parentPid: 4, name: `app${i}`, exe: `C:\\Program Files\\App ${i}\\app${i}.exe`,
      command: [`app${i}.exe`, "--flag=" + "x".repeat(400)], startedAt: AT - 100, cpuPercent: i % 7, rssBytes: (400 - i) * 1024 ** 2,
    }));
    const processes = vi.fn<Handler>((args) => ({ ...processesAnswer(String(args.range ?? "1h")), ...(args.all === true ? { others: many, othersTotal: { cpuPercent: 50, rssBytes: 1024 ** 3 } } : {}) }));
    await start(["processes"], { all: "1" }, backend({ processes }));
    const largest = Math.max(...shell.messages.map((m) => new TextEncoder().encode(JSON.stringify(m)).length));
    expect(largest).toBeLessThan(1_000_000);
    const rows = shell.all("ui-table-row");
    expect(rows).toHaveLength(3 + 1 + 50);
    expect(shell.textOf(rows[4] as never)).toContain("app0");
    expect(shell.text()).toContain("the first 50 shown");
    // The filter still reaches the ones not drawn.
    shell.address(["processes"], { all: "1", filter: "app399" });
    await shell.settle();
    expect(shell.text()).toContain("app399");
  });

  it("opens the details of another process without history", async () => {
    const history = vi.fn<Handler>(() => ({}));
    await start(["processes", "4100"], { all: "1" }, backend({ history }));
    expect(history).not.toHaveBeenCalled();
    expect(shell.one("ui-panel", { label: "Details of chrome 4100" })).toBeTruthy();
    // Its executable only: another program's command line is never read.
    expect(shell.text()).toContain(String.raw`C:\chrome.exe`);
    expect(shell.text()).not.toContain("See on Memory");
    expect(shell.text()).not.toContain("Memory, last");
  });

  it("says a PID that is not running is gone", async () => {
    await start(["processes", "4242"], {}, backend({ processes: () => processesAnswer() }));
    // The drawer's header: the title says so, no PID beside it and no state badge.
    const header = shell.find("ui-page-header", (n) => n.props.title === "PID 4242 is not running now");
    expect(header.props.meta ?? null).toBeNull();
    expect(header.props.badge ?? null).toBeNull();
  });
});

describe("a process over an alert", () => {
  /** The state dot of the row reading `name`. */
  const dot = (name: string): Node => {
    const inRow = (r: Node) => new Set([...shell.walk(r.id)].map((n) => n.id));
    const row = shell.find("ui-table-row", (r) => { const ids = inRow(r); return shell.all("ui-link").some((l) => ids.has(l.id) && shell.textOf(l) === name); });
    const ids = inRow(row);
    return shell.find("ui-status-dot", (t) => ids.has(t.id));
  };
  const tipOf = (n: Node) => n.props.label;
  const NORMAL = { ...ALERTS, active: [] };

  it("marks the culprit's dot, says so in the legend, and names the alert the filter came from", async () => {
    await start(["processes"], { filter: "pid:17702" });
    expect(dot("rust-analyzer").props.tone).toBe("danger");
    expect(tipOf(dot("rust-analyzer"))).toBe("The largest process while memory is over its alert");
    // The parent kept for context is not marked.
    expect(dot("papote-server").props.tone).not.toBe("danger");
    expect(shell.text()).toContain("over an alert");
    const from = shell.find("ui-badge", (b) => shell.textOf(b).startsWith("From the alert at "));
    expect(from.props.tone).toBe("warning");
  });

  it("says in the drawer why the culprit is named", async () => {
    await start(["processes", "17702"], { filter: "pid:17702" });
    const note = shell.one("ui-panel", { label: "The largest process while memory is over its alert" });
    expect(note.props.tone).toBe("warning");
    // 1.24 GB of Papote's 3.8 GB.
    expect(shell.textOf(note)).toMatch(/1\.24 GB, 33% of Papote's 3\.8 GB: the largest of its processes while Papote's memory is over its alert of 8 GB, since /);
    expect(shell.text()).not.toContain("Next step");
  });

  it("shows no mark, no badge and no note while no alert holds", async () => {
    await start(["processes", "17702"], { filter: "pid:17702" }, backend({ alerts: () => NORMAL }));
    expect(dot("rust-analyzer").props.tone).not.toBe("danger");
    expect(shell.all("ui-badge").some((b) => shell.textOf(b).startsWith("From the alert"))).toBe(false);
    expect(shell.all("ui-panel", { tone: "warning" })).toEqual([]);
  });
});
