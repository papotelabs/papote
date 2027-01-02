// The Monitor tab against a stand-in shell and a fake backend: the header, the Overview, the
// sub-navigation and the range in the address, the placeholders, and polling paused while hidden.

import { afterEach, describe, expect, it, vi } from "vitest";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";
import "./loadTab.ts";
import { ALERTS, backend, processesAnswer } from "./fixtures.ts";

let shell: FakeShell;
/** The shell whose view runs, until `stop`. */
let running: FakeShell | null = null;

/** Stops the running view: one left running would keep polling into the next shell. */
async function stop(): Promise<void> {
  if (!running) return;
  running.post({ t: "dispose" });
  await running.settle();
  running = null;
}

/** Starts the tab against `handlers`, without waiting for their answers. */
async function boot(handlers: Record<string, Handler>, path: string[] = [], query: Record<string, string> = {}, size = "wide"): Promise<void> {
  await stop();
  shell = new FakeShell(handlers);
  running = shell;
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(path, query, size);
}

async function start(path: string[] = [], query: Record<string, string> = {}, handlers: Record<string, Handler> = backend(), size = "wide"): Promise<void> {
  await boot(handlers, path, query, size);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

function navigates(): Record<string, unknown>[] {
  return shell.messages.filter((m) => (m as { t?: string }).t === "navigate") as Record<string, unknown>[];
}

afterEach(stop);

const PUBLIC_IP = "203.0.113.42";
const UNAVAILABLE = { state: "unavailable", address: PUBLIC_IP, lastGoodAt: 1_799_999_000, checkedAt: 1_800_000_000, error: "timed out" };

/** Whether the page shows `text`: in a text, or in any prop but a copy button's `text`, which the shell never draws. */
function shown(text: string): boolean {
  return [...shell.walk()].some((n) => n.data.includes(text) || Object.entries(n.props).some(([k, v]) => !(n.tag === "ui-copy-button" && k === "text") && JSON.stringify(v ?? "").includes(text)));
}

const eye = (): Node => shell.find("ui-icon-button", (n) => /the public IP$/.test(String(n.props.label)));

describe("the header", () => {
  it("names the server and its addresses in few facts, the rest in tooltips", async () => {
    await start();
    const text = shell.text();
    expect(shell.one("ui-page-header", { icon: "activity" }).props).toMatchObject({ title: "papote-server", badge: { label: "up", tone: "success" }, meta: "v0.9.0" });
    expect(text).toContain("PID 18244");
    expect(text).toContain("up 3 days 4 hr 12 min");
    expect(text).toContain("192.168.1.23");
    expect(text).toMatch(/sampled \d\d:\d\d:\d\d/);
    // Seven facts, to stay on two lines: what a page repeats is a tooltip, or left to the page.
    expect(shell.one("ui-page-meta").children).toHaveLength(7);
    expect(text).not.toContain("this computer");
    const tips = shell.all("ui-tooltip").map((t) => String(t.props.text));
    expect(tips).toContain("This computer: 16 cores · 32 GB");
    expect(tips).toContain("Sampled every 2 s");
    expect(tips.some((t) => t.startsWith("Started "))).toBe(true);
    // The tooltips hang on text no key reaches: the start and the period are said under the page too.
    const about = shell.find("ui-text", (n) => shell.textOf(n).startsWith("papote-server started "));
    expect(shell.textOf(about)).toMatch(/^papote-server started .+ · sampled every 2 s$/);
    expect(about.props).toMatchObject({ size: "small", emphasis: "low" });
  });

  it("comes first in its parent, followed by one node holding the tabs and the page", async () => {
    // The shell keeps a header still above a single body, which scrolls (viewLook.ts, PINNED).
    await start();
    const header = shell.one("ui-page-header", { icon: "activity" });
    const parent = [...shell.walk()].find((n) => n.children.includes(header.id)) as Node;
    expect(parent.children.indexOf(header.id)).toBe(0);
    expect(parent.children).toHaveLength(2);
    const body = parent.children[1] ?? "";
    const inBody = (n: Node): boolean => [...shell.walk(body)].some((m) => m.id === n.id);
    expect(inBody(shell.one("ui-tabs"))).toBe(true);
    expect(inBody(shell.one("ui-card", { title: "Top by memory" }))).toBe(true);
  });

  it("says a first read once, by the spinner's label alone, and the badge in full", async () => {
    let answer: (value: unknown) => void = () => undefined;
    const held = new Promise((resolve) => { answer = resolve; });
    await boot(backend({ processes: () => held }));
    await vi.waitFor(() => { expect(shell.one("ui-spinner").props.label).toBe("Reading Papote's processes…"); });
    // The spinner draws its label: the same words as a text beside it were said twice.
    expect(shell.text()).not.toContain("Reading Papote's processes");
    expect(shell.one("ui-page-header", { icon: "activity" }).props.badge).toEqual({ label: "not sampled", tone: "neutral" });
    answer(processesAnswer());
    await shell.settle();
    expect(shell.all("ui-spinner")).toEqual([]);
    expect(shell.refused).toEqual([]);
  });

  it("gives each address a copy button, an icon alone with its name", async () => {
    await start();
    const lan = shell.one("ui-copy-button", { copyLabel: "Copy the LAN address" });
    expect(lan.props).toMatchObject({ text: "192.168.1.23", size: "small" });
    expect(lan.props.label).toBeUndefined();
    // The public IP is copied without being shown.
    expect(shell.one("ui-copy-button", { copyLabel: "Copy the public IP" }).props.text).toBe(PUBLIC_IP);
    expect(shown(PUBLIC_IP)).toBe(false);
  });

  it("masks the public IP until Show is pressed, in place, and again at the next mount", async () => {
    await start();
    expect(shown(PUBLIC_IP)).toBe(false);
    expect(shell.text()).toContain("public IP ••••••••");
    const button = eye();
    expect(button.props).toMatchObject({ icon: "eye", label: "Show the public IP" });
    shell.event(button, "press");
    await shell.settle();
    expect(shell.text()).toContain(`public IP ${PUBLIC_IP}`);
    // The same node, so the focus stays on it; it now hides.
    expect(eye().id).toBe(button.id);
    expect(eye().props).toMatchObject({ icon: "eye-off", label: "Hide the public IP" });
    shell.event(button, "press");
    await shell.settle();
    expect(shown(PUBLIC_IP)).toBe(false);
    shell.event(eye(), "press");
    await shell.settle();
    expect(shown(PUBLIC_IP)).toBe(true);
    // Leaving the tab masks it again, before the tab is shown again; so does a new mount.
    shell.hide();
    await shell.settle();
    expect(shown(PUBLIC_IP)).toBe(false);
    expect(eye().props).toMatchObject({ icon: "eye", label: "Show the public IP" });
    await start();
    expect(shown(PUBLIC_IP)).toBe(false);
  });

  it("says the public IP is off, with a link to its setting, or unavailable with the last good one, masked too", async () => {
    await start([], {}, backend({ addresses: () => ({ lan: null, publicIp: { state: "off" } }) }));
    expect(shell.text()).toContain("public IP ·");
    expect(shell.one("ui-link", { href: "papote:settings/plugins/monitor#setting-publicIp" })).toBeTruthy();
    expect(shell.text()).toContain("LAN · none");
    await start([], {}, backend({ addresses: () => ({ lan: null, publicIp: UNAVAILABLE }) }));
    expect(shell.text()).toContain("public IP · unavailable");
    expect(shell.text()).toContain("last •••••••• at");
    expect(shown(PUBLIC_IP)).toBe(false);
    shell.event(eye(), "press");
    await shell.settle();
    expect(shell.text()).toContain(`last ${PUBLIC_IP} at`);
    // With no last good address there is nothing to show.
    await start([], {}, backend({ addresses: () => ({ lan: null, publicIp: { ...UNAVAILABLE, address: null, lastGoodAt: null } }) }));
    expect(eye().props.disabled).toBe(true);
  });
});

describe("the header's alert chip", () => {
  it("says the alert that holds, with when it started", async () => {
    await start();
    const chip = shell.all("ui-badge", { tone: "warning", icon: "triangle-alert" }).find((b) => shell.textOf(b).includes("since"));
    expect(chip && shell.textOf(chip)).toMatch(/^Memory above 25% since \d{1,2}:\d\d( [AP]M)?$/);
  });

  it("shows the first alert and +N for the others, and nothing while none holds", async () => {
    const second = { ...ALERTS.active[0], id: "cpu", culprit: null };
    const third = { ...second, id: "disk" };
    await start([], {}, backend({ alerts: () => ({ ...ALERTS, active: [...ALERTS.active, second, third] }) }));
    expect(shell.text()).toMatch(/Memory above 25% since \d{1,2}:\d\d( [AP]M)? \+2/);
    await start([], {}, backend({ alerts: () => ({ ...ALERTS, active: [] }) }));
    expect(shell.all("ui-badge").some((b) => shell.textOf(b).includes("since"))).toBe(false);
  });
});

describe("the Overview", () => {
  it("draws the three tiles with their figures, charts and footers", async () => {
    await start();
    const text = shell.text();
    const stats = shell.all("ui-stat");
    expect(stats.map((s) => s.props.value)).toEqual(["22%", "3.8 GB", "4.2 GB"]);
    expect(stats.map((s) => s.props.hint)).toEqual(["of 16 cores · 3.6 cores busy", "of 32 GB · 12%", "data folder · + 6.8 GB in the workspaces"]);
    expect(text).toContain("avg 18%");
    expect(text).toContain("61.3 GB free of 476 GB on C:\\");
    expect(text).toContain("+176 MB in 24 h");
    // The fixture's memory alert holds: two tiles are normal, the memory tile is in alert (overview.test.ts).
    expect(shell.all("ui-badge").filter((b) => shell.textOf(b) === "normal")).toHaveLength(2);
    const charts = shell.all("ui-chart");
    expect(charts).toHaveLength(2);
    expect(shell.all("ui-progress").length).toBeGreaterThanOrEqual(2);
    for (const c of charts) {
      expect(c.props.kind).toBe("area");
      expect((c.props.series as unknown[]).length).toBeGreaterThan(0);
    }
    expect(shell.all("ui-svg")).toEqual([]);
  });

  it("lists the top processes by memory and links every tile to its page, keeping the range", async () => {
    await start([], { range: "1h" });
    const top = shell.one("ui-table", { label: "The processes holding the most memory" });
    const names = top.children.map((id) => shell.textOf(shell.nodes.get(id) as Node).split(" ")[0]);
    expect(names).toEqual(["rust-analyzer", "node", "papote-server"]);
    expect(shell.text()).toContain("cli.js");
    expect(shell.all("ui-link", { href: "papote:monitor/processes?range=1h" })).toHaveLength(2);
    expect(shell.one("ui-link", { href: "papote:monitor/memory?range=1h" })).toBeTruthy();
    expect(shell.one("ui-link", { href: "papote:monitor/disk?range=1h" })).toBeTruthy();
    expect(shell.text()).toContain("All 3 processes");
    expect(shell.calls.find((c) => c.handler === "history")?.args).toEqual({ range: "1h" });
  });

  it("says the disk is being measured before the first measurement", async () => {
    await start([], {}, backend({ disk: () => ({ measuredAt: null, measuring: true }) }));
    expect(shell.all("ui-stat").map((s) => s.props.hint)).toContain("Measuring Papote's storage…");
  });

  it("says why a read failed", async () => {
    await start([], {}, backend({ history: () => { throw new Error("backend stopped"); } }));
    expect(shell.text()).toContain("Monitor's backend did not answer");
  });
});

describe("navigation", () => {
  it("goes to a page through the address and shows that page", async () => {
    await start();
    const tabs = shell.one("ui-tabs");
    shell.event(tabs, "select", { key: "memory" });
    await shell.settle();
    expect(navigates().at(-1)).toMatchObject({ path: ["memory"], query: { range: "10m" } });
    expect(shell.one("ui-card", { title: "Memory by kind" })).toBeTruthy();
    expect(shell.text()).not.toContain("Top by memory");
    expect(shell.all("ui-tab").find((t) => t.props.current === true)?.props.key).toBe("memory");
  });

  it("opens the page the address names, and its range", async () => {
    await start(["disk"], { range: "24h" });
    expect(shell.one("ui-card", { title: "Largest items" })).toBeTruthy();
    expect(shell.text()).not.toContain("Top by memory");
    expect(shell.one("ui-segmented").props.value).toBe("24h");
    shell.address([], { range: "1h" });
    await shell.settle();
    expect(shell.one("ui-card", { title: "Top by memory" })).toBeTruthy();
    expect(shell.one("ui-segmented").props.value).toBe("1h");
  });

  it("keeps the range in the address and reads again with it", async () => {
    await start();
    shell.event(shell.one("ui-segmented") as Node, "change", { value: "24h" });
    await shell.settle();
    expect(navigates().at(-1)).toMatchObject({ path: [], query: { range: "24h" }, replace: true });
    expect(shell.calls.filter((c) => c.handler === "processes").at(-1)?.args).toEqual({ range: "24h" });
    expect(shell.calls.filter((c) => c.handler === "history").at(-1)?.args).toEqual({ range: "24h" });
  });
});

describe("polling", () => {
  it("stops while the tab is hidden and reads at once when it is shown again", async () => {
    await start();
    const count = () => shell.calls.filter((c) => c.handler === "processes").length;
    shell.hide();
    await shell.settle();
    const hidden = count();
    // Past the 2 s a shown tab waits between two reads.
    await new Promise((r) => setTimeout(r, 2300));
    expect(count()).toBe(hidden);
    shell.show();
    await shell.settle();
    expect(count()).toBe(hidden + 1);
  }, 10_000);
});
