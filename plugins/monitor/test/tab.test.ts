// The Monitor tab against a stand-in shell and a fake backend: the header, the Overview, the
// sub-navigation and the range in the address, the placeholders, and polling paused while hidden.

import { afterEach, describe, expect, it, vi } from "vitest";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";
import { ALERTS, backend } from "./fixtures.ts";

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

async function start(path: string[] = [], query: Record<string, string> = {}, handlers: Record<string, Handler> = backend(), size = "wide"): Promise<void> {
  await stop();
  shell = new FakeShell(handlers);
  running = shell;
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(path, query, size);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

function navigates(): Record<string, unknown>[] {
  return shell.messages.filter((m) => (m as { t?: string }).t === "navigate") as Record<string, unknown>[];
}

afterEach(stop);

describe("the header", () => {
  it("names the server, the computer and its addresses", async () => {
    await start();
    const text = shell.text();
    expect(shell.one("ui-page-header", { icon: "activity" }).props).toMatchObject({ title: "papote-server", badge: { label: "running", tone: "success" }, meta: "v0.9.0" });
    expect(text).toContain("PID 18244");
    expect(text).toContain("up 3 days 4 hr 12 min");
    expect(text).toContain("3 processes");
    expect(text).toContain("this computer: 16 cores · 32 GB");
    expect(text).toContain("192.168.1.23");
    expect(text).toContain("203.0.113.42");
    expect(text).toMatch(/sampled every 2 s · \d\d:\d\d:\d\d/);
  });

  it("gives each address a copy button", async () => {
    await start();
    expect(shell.one("ui-copy-button", { label: "Copy the LAN address" }).props.text).toBe("192.168.1.23");
    expect(shell.one("ui-copy-button", { label: "Copy the public IP" }).props.text).toBe("203.0.113.42");
  });

  it("says the public IP is off, with a link to its setting, or unavailable with the last good one", async () => {
    await start([], {}, backend({ addresses: () => ({ lan: null, publicIp: { state: "off" } }) }));
    expect(shell.text()).toContain("public IP ·");
    expect(shell.one("ui-link", { href: "papote:settings/plugins/monitor#setting-publicIp" })).toBeTruthy();
    expect(shell.text()).toContain("LAN · none");
    await start([], {}, backend({ addresses: () => ({ lan: null, publicIp: { state: "unavailable", address: "203.0.113.42", lastGoodAt: 1_799_999_000, checkedAt: 1_800_000_000, error: "timed out" } }) }));
    expect(shell.text()).toContain("public IP · unavailable");
    expect(shell.text()).toContain("last 203.0.113.42 at");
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
