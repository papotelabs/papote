// The tab and the panel against a stand-in shell and backend: what they draw in each state, and
// a failed source (the status page, or the core's claude.status) leaving the others drawn.

import { afterEach, describe, expect, it, vi } from "vitest";
import { FakeShell, type Handler } from "./fakeShell.ts";

const NOW = Date.now();
const sec = (ms: number) => Math.floor((NOW + ms) / 1000);

const CLI = { found: true, path: "C:\\Users\\me\\.local\\bin\\claude.exe", version: "2.1.319", signedIn: true,
  signInMethod: "claude.ai", subscription: "max", email: "a@b.c", orgName: "Acme", problem: null, configDir: null, detectedAt: NOW - 60_000 };
const PLAN = { status: "allowed", limitType: null, resetsAt: null, usingOverage: false, reportedAt: NOW - 180_000,
  fiveHour: { utilization: 0.34, resetsAt: sec(2 * 3600_000 + 600_000) }, sevenDay: { utilization: 0.41, resetsAt: sec(66 * 3600_000) } };
const STATUS = (components: { name: string; status: string }[], indicator = "none", description = "All Systems Operational") => ({
  readAt: NOW, status: { indicator, description, url: "https://status.claude.com", updatedAt: new Date(NOW).toISOString(), components,
    incidents: indicator === "none" ? [] : [{ name: "Elevated errors", status: "identified", impact: "minor", url: "https://stspg.io/x", updatedAt: null, latestUpdate: "A fix is going out." }] },
});
const ALL_OK = STATUS([{ name: "claude.ai", status: "operational" }, { name: "Claude API", status: "operational" }, { name: "Claude Code", status: "operational" }]);
const DEGRADED = STATUS([{ name: "claude.ai", status: "operational" }, { name: "Claude API", status: "degraded_performance" }], "minor", "Partially Degraded Service");

function backend(over: Record<string, Handler> = {}): Record<string, Handler> {
  return {
    "cli.inspect": () => ({ cli: CLI }),
    "quota.read": () => ({ plan: PLAN }),
    "status.read": () => ALL_OK,
    "settings.read": () => ({ refreshMinutes: 5 }),
    ...over,
  };
}

let shell: FakeShell;

async function start(view: "claude" | "panel", handlers: Record<string, Handler>, context: Record<string, unknown> = {}, size = "regular", holdCalls = false) {
  shell = new FakeShell(handlers);
  shell.install();
  if (holdCalls) shell.holdCalls();
  vi.resetModules();
  await import(`../views/${view}.ts`);
  shell.init(view === "panel" ? "dashboard.panel" : "shell.tab", context, size);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** The pieces of the `ui-text` whose text starts with `start`: its texts, and its elements by tag. */
function sentence(start: string): string[] {
  const text = shell.find("ui-text", (n) => shell.textOf(n).startsWith(start));
  return text.children.map((id) => shell.nodes.get(id)!).map((n) => (n.kind === "text" ? n.data : n.tag));
}

/** The titles of the error states drawn, one per line. */
const errors = (): string => shell.all("ui-error-state").map((n) => String(n.props.title)).join("\n");
const failing =(message: string): Handler => () => { throw new Error(message); };

afterEach(() => vi.clearAllTimers());

describe("the Claude tab", () => {
  it("draws Claude Code, both meters and every service", async () => {
    await start("claude", backend());
    const t = shell.text();
    expect(t).toContain("Found");
    expect(t).toContain("Signed in");
    expect(t).toContain("2.1.319");
    expect(t).toContain("C:\\Users\\me\\.local\\bin\\claude.exe");
    expect(t).toContain("Max");
    expect(t).toContain("As of the last Claude Code turn, 3 min. ago");
    expect(shell.all("ui-meter").map((m) => `${String(m.props.label)} ${String(m.props.text)}`)).toEqual(["Five hours 34% used", "Seven days, all models 41% used"]);
    expect(t).toContain("All systems operational");
    expect(sentence("As Papote's")).toEqual(["As Papote's Claude Code provider detected it. Another program is set in ", "ui-link", "."]);
    expect(t).toContain("Claude API Operational");
    // One Refresh, in the header, and one time, there too: no Look again, no foot.
    expect(shell.all("ui-button")).toHaveLength(0);
    expect(t).not.toMatch(/asked every|Look again|Detected/);
    expect(shell.all("ui-meter").map((p) => p.props.value)).toEqual([34, 41]);
  });

  it("keeps the quota and Claude Code when the status page fails", async () => {
    await start("claude", backend({ "status.read": failing("refused by the Papote sandbox: status.claude.com") }));
    const t = shell.text();
    expect(errors()).toContain("Could not read Claude's status: refused by the Papote sandbox: status.claude.com.");
    expect(shell.one("ui-meter", { label: "Five hours" }).props.text).toBe("34% used");
    expect(t).toContain("2.1.319");
  });

  it("keeps the service status when claude.status fails", async () => {
    await start("claude", backend({ "cli.inspect": failing("Papote is stopping"), "quota.read": failing("Papote is stopping") }));
    const t = shell.text();
    expect(errors()).toContain("Could not read Claude Code's state: Papote is stopping.");
    expect(errors()).toContain("Could not read the plan quota: Papote is stopping.");
    expect(t).toContain("Claude API Operational");
  });

  it("says what to do when Claude Code is not signed in, and that no turn ran yet", async () => {
    await start("claude", backend({ "cli.inspect": () => ({ cli: { ...CLI, signedIn: false, signInMethod: null, subscription: null, problem: "not signed in" } }), "quota.read": () => ({ plan: null }) }));
    const t = shell.text();
    expect(t).toContain("Not signed in");
    expect(sentence("Run ")).toEqual(["Run ", "ui-code", " in a terminal, then press Detect in ", "ui-link", "."]);
    expect(shell.all("ui-code").some((c) => shell.textOf(c) === "claude auth login")).toBe(true);
    expect(shell.all("ui-link").filter((l) => shell.textOf(l) === "Settings › Agents & models › Providers").map((l) => l.props.href)).toEqual(["papote:settings/agents/providers", "papote:settings/agents/providers"]);
    expect(t).not.toMatch(/[{}]/);
    expect(shell.one("ui-empty").props.title).toBe("No Claude Code turn yet: the quota shows after your first one.");
  });

  it("shows the account signed in, its organization after it when said", async () => {
    await start("claude", backend());
    const facts = () => shell.all("ui-kv-item").map((n) => String(n.props.label));
    const account = () => shell.textOf(shell.one("ui-kv-item", { label: "Account" }));
    expect(facts()).toEqual(["Version", "Program", "Plan", "Signed in with", "Account"]);
    expect(account()).toBe("a@b.c · Acme");

    await start("claude", backend({ "cli.inspect": () => ({ cli: { ...CLI, orgName: null } }) }));
    expect(account()).toBe("a@b.c");

    await start("claude", backend({ "cli.inspect": () => ({ cli: { ...CLI, email: null, orgName: null } }) }));
    expect(account()).toBe("Not said");
  });

  it("shows no account when not signed in, and tolerates a core that leaves the account out", async () => {
    await start("claude", backend({ "cli.inspect": () => ({ cli: { ...CLI, signedIn: false, email: null, orgName: null } }) }));
    expect(shell.all("ui-kv-item").some((n) => n.props.label === "Account")).toBe(false);

    const { email: _email, orgName: _org, ...older } = CLI;
    await start("claude", backend({ "cli.inspect": () => ({ cli: older }) }));
    expect(errors()).toBe("");
    expect(shell.textOf(shell.one("ui-kv-item", { label: "Account" }))).toBe("Not said");
  });

  it("says Claude Code is not set up, with the one thing to do and no failure", async () => {
    await start("claude", backend({ "cli.inspect": () => ({ cli: { ...CLI, found: false, path: null, version: null, signedIn: false } }) }));
    expect(shell.one("ui-empty").props).toMatchObject({ title: "No Claude Code yet", icon: "bot" });
    expect(sentence("Install Claude Code")).toEqual(["Install Claude Code, or give its path in ", "ui-link", ", then press Refresh."]);
    // No badge, no fact, nothing in red; the sign-in waits for Claude Code instead of saying what to run.
    expect(shell.all("ui-kv-item")).toHaveLength(0);
    expect(shell.all("ui-status").filter((b) => b.props.state !== "succeeded")).toHaveLength(0);
    expect(shell.all("ui-text", { tone: "danger" })).toHaveLength(0);
    expect(shell.text()).toContain("Shows once Claude Code is found.");
    expect(shell.text()).not.toMatch(/Not found|Not signed in|[{}]/);
  });

  it("names what it reads while it reads", async () => {
    const never = (): Promise<unknown> => new Promise(() => undefined);
    const waiting = backend({ "cli.inspect": never, "quota.read": never, "status.read": never });
    await start("claude", waiting, {}, "regular", true);
    expect(shell.all("ui-spinner").map((n) => n.props.label)).toEqual(["Reading Claude Code…", "Reading the plan quota…", "Reading Claude's status…"]);
    await start("panel", waiting, { columns: 2 }, "regular", true);
    expect(shell.all("ui-spinner").map((n) => n.props.label).sort()).toEqual(["Reading Claude's status…", "Reading the plan quota…"]);
  });

  it("detects Claude Code again on Refresh through the core's detect, then reads the quota again", async () => {
    await start("claude", backend());
    shell.event(shell.one("ui-page-toolbar"), "press", { key: "refresh" });
    await shell.settle();
    expect(shell.calls.filter((c) => c.handler === "cli.inspect").map((c) => c.args)).toEqual([{}, { refresh: true }]);
    // On start, beside the detection, and once Claude Code is known again.
    expect(shell.calls.filter((c) => c.handler === "quota.read")).toHaveLength(3);
  });

  it("heads the page with its title, what it shows, when the status was read, and Refresh", async () => {
    await start("claude", backend());
    expect(shell.one("ui-page-header").props).toMatchObject({ title: "Claude", icon: "bot", meta: expect.stringContaining("Claude Code on this computer") });
    expect(shell.textOf(shell.one("ui-page-meta"))).toMatch(/^Updated \d{1,2}:\d\d( [AP]M)?$/);
    expect(shell.one("ui-page-toolbar").props.items).toEqual([{ key: "refresh", label: "Refresh", icon: "refresh-cw" }]);
    expect(shell.all("ui-heading").map((h) => `${String(h.props.level)} ${shell.textOf(h)}`)).toEqual(["3 Claude Code", "3 Sign-in", "3 Plan quota", "3 Service status"]);
  });

  it("asks the status page fresh on Refresh", async () => {
    await start("claude", backend());
    shell.event(shell.one("ui-page-toolbar"), "press", { key: "refresh" });
    await shell.settle();
    expect(shell.calls.filter((c) => c.handler === "status.read").map((c) => c.args)).toEqual([{}, { fresh: true }]);
  });

  it("presses Refresh once while it runs, and enables it again after", async () => {
    await start("claude", backend());
    const bar = shell.one("ui-page-toolbar");
    shell.event(bar, "press", { key: "refresh" });
    shell.event(bar, "press", { key: "refresh" });
    await shell.settle();
    expect(shell.calls.filter((c) => c.handler === "status.read" && c.args.fresh === true)).toHaveLength(1);
    const disabled = (v: unknown) => Array.isArray(v) && (v[0] as { disabled?: boolean }).disabled === true;
    expect(shell.records.some((r) => r.op === "prop" && r.id === bar.id && r.name === "items" && disabled(r.value))).toBe(true);
    expect(bar.props.items).toEqual([{ key: "refresh", label: "Refresh", icon: "refresh-cw" }]);
  });

  it("links to the status page the backend names", async () => {
    const url = "https://status.example.com/claude";
    await start("claude", backend({ "status.read": () => ({ ...ALL_OK, status: { ...ALL_OK.status, url } }) }));
    expect(shell.all("ui-link").some((l) => l.props.href === url && shell.textOf(l) === "status.claude.com")).toBe(true);
  });

  it("draws again when the locale changes", async () => {
    await start("claude", backend());
    const before = shell.records.length;
    shell.init("shell.tab", {}, "regular", "fr-FR");
    await shell.settle();
    expect(shell.records.length).toBeGreaterThan(before);
    expect(shell.refused).toEqual([]);
    expect(shell.one("ui-meter", { label: "Five hours" }).props.label).toBe("Five hours");
    expect(shell.text()).toMatch(/il y a 3\smin/);
  });

  it("lists the open incidents with their latest update", async () => {
    await start("claude", backend({ "status.read": () => DEGRADED }));
    const t = shell.text();
    expect(t).toContain("Partially Degraded Service");
    expect(t).toContain("Claude API Degraded performance");
    expect(t).toContain("Identified · minor impact");
    expect(t).toContain("A fix is going out.");
  });
});

describe("the Claude panel", () => {
  it("at one column: one service line and both meters, no list", async () => {
    await start("panel", backend({ "status.read": () => DEGRADED }), { columns: 1 });
    const t = shell.text();
    expect(t).toContain("Partially Degraded Service");
    expect(t).not.toContain("Claude API");
    expect(shell.all("ui-meter").map((m) => `${String(m.props.label)} ${String(m.props.text)}`)).toEqual(["Five hours 34% used", "Seven days 41% used"]);
    // The panel may be on screen while sharing: the account is the tab's only.
    expect(t).not.toContain("a@b.c");
  });

  it("at two columns: only the services that are not operational, and the plan's name", async () => {
    await start("panel", backend({ "status.read": () => DEGRADED }), { columns: 2 });
    const t = shell.text();
    expect(t).toContain("Claude API Degraded performance");
    expect(t).not.toContain("claude.ai Operational");
    expect(t).toContain("Elevated errors");
    expect(t).toContain("Plan quota · Max");
    expect(shell.one("ui-grid").props.columns).toBe(2);
    expect(shell.one("ui-grid").props.fold).toBe(false);
  });

  it("heads its parts at the default level, which the Dashboard's slot puts under the panel's h3 title", async () => {
    // The panel sends no level: the Dashboard's `headingOffset` of 2 makes these h4. Sorted: each part is drawn as its answer comes.
    const headings = () => shell.all("ui-heading").map((h) => `${String(h.props.level ?? "default")} ${shell.textOf(h)}`).sort();
    await start("panel", backend({ "status.read": () => DEGRADED }), { columns: 2 });
    expect(headings()).toEqual(["default Plan quota · Max", "default Services"]);
    await start("panel", backend({ "cli.inspect": () => ({ cli: { ...CLI, subscription: null } }) }), { columns: 4 });
    expect(headings()).toEqual(["default Plan quota", "default Services"]);
  });

  it("at three columns: the meters side by side in a grid of two columns", async () => {
    await start("panel", backend(), { columns: 3 });
    const sideBySide = (g: { children: string[] }) =>
      g.children.length === 2 && g.children.every((c) => [...shell.walk(c)].some((n) => n.tag === "ui-meter"));
    const meters = shell.all("ui-grid").filter(sideBySide);
    expect(meters).toHaveLength(1);
    expect(meters[0]?.props).toMatchObject({ columns: 2, fold: false });
  });

  it("at two columns: the meters are stacked, not in a grid of their own", async () => {
    await start("panel", backend(), { columns: 2 });
    expect(shell.all("ui-grid")).toHaveLength(1);
  });

  it("draws each answer in its own place, not the whole panel again", async () => {
    await start("panel", backend(), { columns: 2 });
    const rootRemoves = shell.records.filter((r) => r.op === "remove" && r.parent === "~");
    const footers = shell.records.filter((r) => r.op === "insert" && JSON.stringify(r.node).includes("status.claude.com"));
    expect(rootRemoves).toEqual([]);
    expect(footers).toHaveLength(1);
  });

  it("at two columns: the footer right under the services, not under the taller quota", async () => {
    await start("panel", backend(), { columns: 2 });
    const page = shell.byText("ui-link", "status.claude.com");
    const [left, right] = shell.one("ui-grid").children;
    const under = (id: string | undefined) => [...shell.walk(id ?? "")].includes(page);
    expect(under(left)).toBe(true);
    expect(under(right)).toBe(false);
  });

  it("the footer: a small quiet link flush with the column, no button and its inline padding", async () => {
    await start("panel", backend(), { columns: 2 });
    const link = shell.byText("ui-link", "status.claude.com");
    expect(link.props).toMatchObject({ emphasis: "low" });
    expect(link.props.truncate).toBeUndefined();
    expect(shell.all("ui-text").find((t) => t.children.includes(link.id))?.props).toMatchObject({ size: "small" });
    expect(shell.all("ui-button")).toHaveLength(0);
  });

  it("a troubled service's name is never cut: the row wraps, the state after or under it", async () => {
    await start("panel", backend({ "status.read": () => DEGRADED }), { columns: 2 });
    const name = shell.byText("ui-text", "Claude API");
    expect(name.props.truncate).toBeUndefined();
    const nameRow = shell.all("ui-row").find((r) => r.children.includes(name.id))!;
    const line = shell.all("ui-row").find((r) => r.children.includes(nameRow.id))!;
    expect(line.props).toMatchObject({ wrap: true });
    expect(shell.textOf(line)).toBe("Claude API Degraded performance");
  });

  it("at two columns: one overall badge beside the heading, each troubled service a dot, never a second badge", async () => {
    await start("panel", backend({ "status.read": () => DEGRADED }), { columns: 2 });
    expect(shell.all("ui-status").map((n) => `${String(n.props.state)} ${shell.textOf(n)}`)).toEqual(["warning Partially Degraded Service"]);
    const heading = shell.byText("ui-heading", "Services");
    const headRow = shell.all("ui-row").find((r) => r.children.includes(heading.id))!;
    expect(headRow.children).toContain(shell.one("ui-status").id);
    expect(shell.all("ui-status-dot").map((n) => n.props)).toEqual([{ state: "warning", label: "Degraded performance" }]);
  });

  it("at two columns: an incident is one small quiet line cut with an ellipsis, a link only to an https address", async () => {
    const incident = (url: string) => ({ ...DEGRADED, status: { ...DEGRADED.status, incidents: [{ ...DEGRADED.status.incidents[0], url }] } });
    await start("panel", backend({ "status.read": () => incident("https://stspg.io/x") }), { columns: 2 });
    const link = shell.byText("ui-link", "Elevated errors");
    expect(link.props).toEqual({ href: "https://stspg.io/x", emphasis: "low", truncate: true });
    const line = shell.all("ui-text").find((t) => t.children.includes(link.id))!;
    expect(line.props).toEqual({ size: "small" });

    await start("panel", backend({ "status.read": () => incident("http://stspg.io/x") }), { columns: 2 });
    expect(shell.all("ui-link").filter((l) => shell.textOf(l) === "Elevated errors")).toHaveLength(0);
    expect(shell.byText("ui-text", "Elevated errors").props).toMatchObject({ size: "small", truncate: true });
  });

  it("links the status page the backend names from the footer, and no tab: it is hidden until the person shows it", async () => {
    const url = "https://status.example.com/claude";
    await start("panel", backend({ "status.read": () => ({ ...ALL_OK, status: { ...ALL_OK.status, url } }) }), { columns: 2 });
    expect(shell.all("ui-link").map((l) => l.props.href)).toEqual([url]);
  });

  it("links status.claude.com while the status page is not read", async () => {
    await start("panel", backend({ "status.read": failing("timed out") }), { columns: 1 });
    expect(shell.byText("ui-link", "status.claude.com").props.href).toBe("https://status.claude.com");
  });

  it("says Claude Code is not set up in short, in the quota's place, and no failure", async () => {
    await start("panel", backend({ "cli.inspect": () => ({ cli: { ...CLI, found: false, path: null, version: null, signedIn: false } }) }), { columns: 2 });
    expect(shell.byText("ui-status", "Not set up").props.state).toBe("warning");
    expect(sentence("Install Claude Code")).toEqual(["Install Claude Code, or give its path in ", "ui-link", ", then press Refresh."]);
    expect(shell.byText("ui-link", "Settings › Agents & models › Providers").props.href).toBe("papote:settings/agents/providers");
    expect(shell.all("ui-text", { tone: "danger" })).toHaveLength(0);
    expect(shell.all("ui-meter")).toHaveLength(0);
  });

  it("at one column: no grid", async () => {
    await start("panel", backend(), { columns: 1 });
    expect(shell.all("ui-grid")).toHaveLength(0);
  });

  it("says All systems operational when every service works", async () => {
    await start("panel", backend(), { columns: 2 });
    expect(shell.text()).toContain("All systems operational");
    expect(shell.text()).not.toContain("Operational Claude");
    expect(shell.byText("ui-text", "All systems operational").props).toMatchObject({ size: "small", tone: "success" });
    expect(shell.all("ui-status")).toHaveLength(0);
    expect(shell.all("ui-status-dot")).toHaveLength(0);
  });

  it("shows the quota when the status page fails, and the status when claude.status fails", async () => {
    await start("panel", backend({ "status.read": failing("timed out") }), { columns: 1 });
    expect(errors()).toContain("Could not read Claude's status: timed out.");
    expect(shell.one("ui-meter", { label: "Five hours" }).props.text).toBe("34% used");
    await start("panel", backend({ "cli.inspect": failing("stopping"), "quota.read": failing("stopping") }), { columns: 1 });
    expect(shell.text()).toContain("All systems operational");
    expect(errors()).toContain("Could not read the plan quota: stopping");
  });

  it("says when no turn ran yet, and what to do when not signed in", async () => {
    await start("panel", backend({ "quota.read": () => ({ plan: null }) }), { columns: 1 });
    expect(shell.text()).toContain("No Claude Code turn yet: the quota shows after your first one.");
    await start("panel", backend({ "cli.inspect": () => ({ cli: { ...CLI, signedIn: false } }) }), { columns: 1 });
    expect(shell.text()).toContain("Claude Code is not signed in to a Claude plan");
    expect(shell.all("ui-meter")).toHaveLength(0);
  });

  it("redraws when the dashboard gives it another width", async () => {
    await start("panel", backend({ "status.read": () => DEGRADED }), { columns: 1 });
    shell.context({ columns: 2 });
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.text()).toContain("Claude API Degraded performance");
  });
});

describe("reads that overlap", () => {
  it("keep the fresher status when an older read answers last", async () => {
    let releaseFirst: (v: unknown) => void = () => undefined;
    let reads = 0;
    await start("claude", backend({
      "status.read": () => {
        reads += 1;
        // The first read (at start) is held until Refresh's fresh read has answered.
        return reads === 1 ? new Promise((r) => { releaseFirst = r; }) : DEGRADED;
      },
    }), {}, "regular", true);
    shell.event(shell.one("ui-page-toolbar"), "press", { key: "refresh" });
    for (let i = 0; i < 10; i += 1) await new Promise((r) => setTimeout(r, 0));
    expect(shell.text()).toContain("Partially Degraded Service");
    releaseFirst(ALL_OK);
    for (let i = 0; i < 10; i += 1) await new Promise((r) => setTimeout(r, 0));
    expect(shell.text()).toContain("Partially Degraded Service");
    expect(shell.text()).not.toContain("All systems operational");
  });
});

describe("the Claude panel at one column, with each model's week", () => {
  it("shows the two quota meters only, and every meter when wider", async () => {
    const withModels = { ...PLAN, models: { fable: { utilization: 0.5, resetsAt: sec(48 * 3600_000) } } };
    await start("panel", backend({ "quota.read": () => ({ plan: withModels }) }), { columns: 1 });
    expect(shell.all("ui-meter").map((m) => String(m.props.label))).toEqual(["Five hours", "Seven days"]);
    await start("panel", backend({ "quota.read": () => ({ plan: withModels }) }), { columns: 2 });
    expect(shell.all("ui-meter")).toHaveLength(3);
  });
});
