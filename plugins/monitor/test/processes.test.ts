// The Processes page: its model (the tree, `pid:` and text filters, sorting, the query) in plain
// unit tests, then the page in the tab against a stand-in shell (rows, filter in the address,
// greyed ancestors, the drawer and its history, a process over an alert).

import { afterEach, describe, expect, it, vi } from "vitest";
import { asAlerts, type Alerts, type Proc } from "../views/shared/answers.ts";
import { alertOfFilter, alertsOn } from "../views/pages/alerts/model.ts";
import { selectedPid } from "../views/pages/processes.ts";
import { buildTree, commandLine, compare, kindCounts, matches, parseFilter, readQuery, visibleRows, writeQuery, type Query } from "../views/pages/processes/model.ts";
import { guideText } from "../views/pages/processes/table.ts";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";
import { ALERTS, AT, backend, processesAnswer } from "./fixtures.ts";

const MB = 1024 ** 2;

function proc(pid: number, parentPid: number | null, name: string, rssMb: number, more: Partial<Proc> = {}): Proc {
  return {
    pid, parentPid, depth: 0, name, kind: "other", counted: true, cpuPercent: 0, rssBytes: rssMb * MB,
    peakCpuPercent: 0, peakRssBytes: rssMb * MB, startedAt: AT - pid, ...more,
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
    expect(TREE).toEqual({ filter: "", kind: null, sort: "memory", dir: "desc", flat: false });
    expect(writeQuery(TREE)).toEqual({});
  });

  it("reads and writes every choice, and ignores what it does not know", () => {
    const q = readQuery({ filter: "pid:17702", kind: "lsp", sort: "name", dir: "desc", view: "flat", range: "1h" });
    expect(q).toEqual({ filter: "pid:17702", kind: "lsp", sort: "name", dir: "desc", flat: true });
    expect(writeQuery(q)).toEqual({ filter: "pid:17702", kind: "lsp", sort: "name", dir: "desc", view: "flat" });
    expect(readQuery({ sort: "size", kind: "daemon", dir: "up" })).toEqual(TREE);
    expect(readQuery({ sort: "name" }).dir).toBe("asc");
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

  it("sorts by memory within each parent, with guides to the parent", () => {
    const { rows, matched, total } = visibleRows(PROCS, TREE, new Set());
    expect(pids(rows)).toEqual([18244, 17702, 17790, 22610, 20412, 20530]);
    const [pipe, blank, tee, elbow] = [" │ ", "   ", " ├ ", " └ "];
    expect(rows.map((r) => guideText(r.guides))).toEqual(["", tee, pipe + elbow, tee, elbow, blank + elbow]);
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

  it("sorts globally when flat, without guides", () => {
    const { rows } = visibleRows(PROCS, readQuery({ view: "flat" }), new Set());
    expect(pids(rows)).toEqual([17702, 22610, 18244, 17790, 20412, 20530]);
    expect(rows.every((r) => r.guides.length === 0 && !r.parent)).toBe(true);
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
    expect(shell.one("ui-table").props.columns).toContainEqual({ label: "Memory ↓", align: "end" });
    expect(shell.one("ui-link", { href: "papote:monitor/processes/17702?range=10m" })).toBeTruthy();
    expect(shell.text()).not.toMatch(/\bStop\b/);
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
    expect(text).toContain("Command line");
    expect(text).toContain("See on Memory");
    expect(text).not.toContain("Copy PID");
    expect(shell.one("ui-panel", { label: "Details of rust-analyzer 17702" })).toBeTruthy();
    expect(shell.all("ui-svg").some((s) => String(s.props.svg).includes("<polyline"))).toBe(true);
  });

  it("says a PID that is not running is gone", async () => {
    await start(["processes", "4242"], {}, backend({ processes: () => processesAnswer() }));
    expect(shell.text()).toContain("PID 4242 is not running now");
  });
});

describe("a process over an alert", () => {
  /** The state dot of the row reading `name`. */
  const dot = (name: string): Node => {
    const inRow = (r: Node) => new Set([...shell.walk(r.id)].map((n) => n.id));
    const row = shell.find("ui-table-row", (r) => { const ids = inRow(r); return shell.all("ui-link").some((l) => ids.has(l.id) && shell.textOf(l) === name); });
    const ids = inRow(row);
    return shell.find("ui-text", (t) => ids.has(t.id) && shell.textOf(t) === "●");
  };
  const tipOf = (n: Node) => shell.find("ui-tooltip", (t) => t.props.for === n.id).props.text;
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
