// Who owns a process: the owner's check and words (shared/owner.ts), the Processes page's owner
// line, drawer and row menu, and the Memory page's By conversation card, against a stand-in shell.

import { afterEach, describe, expect, it, vi } from "vitest";
import type { ViewSize } from "@papote/plugin/view";
import { asProcesses, type Processes } from "../views/shared/answers.ts";
import { formats } from "../views/shared/format.ts";
import { asConversations, asOwner, conversationHref, folderName, ownerText, pluginName } from "../views/shared/owner.ts";
import { pageLink, type PageEnv } from "../views/shared/page.ts";
import { sharedWords } from "../views/shared/strings.ts";
import { conversationRows, conversationsCard, showsConversations } from "../views/pages/memory/conversations.ts";
import { memoryWords } from "../views/pages/memory/strings.ts";
import { FakeShell, type Handler } from "./fakeShell.ts";
import "./loadTab.ts";
import { AT, backend, processesAnswer } from "./fixtures.ts";

const MB = 1024 ** 2;
const GB = 1024 ** 3;
const words = sharedWords("en");

const conversation = (id: string, title: string | null, workspace = "dev", inherited = false) =>
  ({ kind: "conversation", id, workspace, title, inherited });

/** The mockup's tree with owners, as the backend answers it in the workspace `dev`. */
function ownedAnswer(range = "10m", agentCounted = true): Record<string, unknown> {
  const base = processesAnswer(range);
  const row = (pid: number, parentPid: number, name: string, kind: string, rssMb: number, owner: unknown, more: Record<string, unknown> = {}) => (
    { pid, parentPid, depth: 1, name, kind, counted: true, cpuPercent: 0, rssBytes: rssMb * MB, peakCpuPercent: 0, peakRssBytes: rssMb * MB, startedAt: AT - 100, owner, ...more }
  );
  const rust = { kind: "plugin", id: "rust", workspace: "dev" };
  return {
    ...base,
    workspace: "dev",
    totals: { processes: 7, cpuPercent: 1, rssBytes: 3 * GB, byKind: { agent: { processes: 2, cpuPercent: 0, rssBytes: 600 * MB, counted: agentCounted } } },
    processes: [
      { ...(base.processes as Record<string, unknown>[])[0], owner: null },
      row(17702, 18244, "rust-analyzer", "lsp", 1270, { ...rust, inherited: false }),
      row(17790, 17702, "rust-analyzer-proc-macro-srv", "lsp", 86, { ...rust, inherited: true }),
      row(22610, 18244, "claude", "agent", 512, conversation("c_1", "Fix runner restart race")),
      row(22700, 22610, "node", "agent", 64, conversation("c_1", "Fix runner restart race", "dev", true)),
      row(23104, 18244, "claude", "agent", 348, conversation("c_2", "Elsewhere", "other")),
      row(20412, 18244, "pwsh", "terminal", 84, { kind: "terminal", session: "t_1", conversation: null, workspace: "dev", inherited: false }, { folder: "C:\\work\\papote\\shell" }),
      row(20530, 20412, "node", "terminal", 62, { kind: "terminal", session: "t_1", conversation: null, workspace: "dev", inherited: true }),
      row(30000, 18244, "chrome", "other", 200, { kind: "browser", inherited: false }),
    ],
    byConversation: [
      { id: "c_1", title: "Fix runner restart race", workspace: "dev", processes: 2, memoryNow: 576 * MB, memoryPeak: 640 * MB },
      { id: "c_2", title: "Elsewhere", workspace: "other", processes: 1, memoryNow: 348 * MB, memoryPeak: 348 * MB },
    ],
  };
}

describe("the owner", () => {
  it("reads each kind the core gives, and none of another shape", () => {
    expect(asOwner(conversation("c_1", null))).toEqual({ kind: "conversation", id: "c_1", workspace: "dev", title: null, inherited: false });
    expect(asOwner({ kind: "compaction", conversation: "c_1", workspace: null, title: "T", inherited: true })).toMatchObject({ kind: "compaction", conversation: "c_1", inherited: true });
    expect(asOwner({ kind: "terminal", session: "t_1", conversation: "c_1", workspace: "dev" })).toMatchObject({ kind: "terminal", conversation: "c_1", inherited: false });
    expect(asOwner({ kind: "browser" })).toEqual({ kind: "browser", inherited: false });
    expect(asOwner({ kind: "conversation" })).toBeNull();
    expect(asOwner({ kind: "something-new" })).toBeNull();
    expect(asOwner(null)).toBeNull();
  });

  it("names each owner as the mockup does", () => {
    const t = (o: unknown, root: { name: string; folder?: string } | null = null, full = false) => ownerText(asOwner(o) as never, root, words, "en", full);
    expect(t(conversation("c_1", "Fix it"))).toBe("Fix it");
    expect(t(conversation("c_1", null))).toBe("Untitled conversation");
    expect(t({ kind: "compaction", conversation: "c_1", workspace: null, title: "Fix it" })).toBe("Compacting Fix it");
    expect(t({ kind: "plugin", id: "rust", workspace: "dev" })).toBe("Rust plugin");
    const terminal = { kind: "terminal", session: "t_1", conversation: null, workspace: "dev" };
    expect(t(terminal, { name: "pwsh", folder: "C:\\work\\papote\\shell" })).toBe("Terminal · pwsh in shell");
    expect(t(terminal, { name: "pwsh", folder: "C:\\work\\papote\\shell" }, true)).toBe("Terminal · pwsh in C:\\work\\papote\\shell");
    expect(t(terminal, { name: "bash" })).toBe("Terminal · bash");
    expect(t({ kind: "browser" })).toBe("Browser");
    expect(folderName("/home/me/work/")).toBe("work");
    expect(pluginName("typescript", "en")).toBe("Typescript");
  });

  it("drops a malformed conversation row and keeps the peak at least the memory now", () => {
    expect(asConversations([{ id: "c_1", memoryNow: 10, memoryPeak: 5 }, { title: "no id", memoryNow: 1 }, "x"])).toEqual([
      { id: "c_1", title: null, workspace: null, processes: 0, memoryNow: 10, memoryPeak: 10 },
    ]);
    expect(asConversations(undefined)).toEqual([]);
  });
});

function fakeEnv(processes: Processes | null, range: "10m" | "1h" | "24h" = "1h"): PageEnv {
  return {
    state: { range, processes, history: null, disk: null, addresses: null, alerts: null, errors: {} },
    size: "wide" as unknown as ViewSize,
    words,
    formats: formats("en"),
    path: [],
    query: { range },
    now: AT,
    href: (page, path = [], query = {}) => pageLink(page, path, { ...query, range }),
    go: () => undefined,
    refresh: () => undefined,
    call: () => Promise.resolve(undefined as never),
  };
}

describe("a conversation's link", () => {
  it("opens one of this workspace beside the page, another's by its entry address", () => {
    const e = fakeEnv(asProcesses(ownedAnswer()));
    const here = { page: "processes" as const, path: ["22610"], query: { filter: "claude" } };
    expect(conversationHref(e, here, "c_1", "dev")).toBe("papote:monitor/processes/22610?filter=claude&c=c_1&range=1h");
    expect(conversationHref(e, here, "c_2", "other")).toBe("/c/c_2");
    expect(conversationHref(e, here, "c_3", null)).toBe("/c/c_3");
    expect(conversationHref(fakeEnv(null), here, "c_1", "dev")).toBe("/c/c_1");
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

async function start(path: string[], query: Record<string, string> = {}, handlers: Record<string, Handler> = backend({ processes: (a) => ownedAnswer(String(a.range ?? "1h")) })): Promise<void> {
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

const rowOf = (pid: number) => shell.find("ui-table-row", (r) => r.props.key === String(pid));
const navigates = () => shell.messages.filter((m) => (m as { t?: string }).t === "navigate") as Record<string, unknown>[];

describe("the Processes page", () => {
  it("names each process's owner beside its name, a conversation as a link, an inherited one muted", async () => {
    await start(["processes"]);
    expect(shell.textOf(rowOf(17702))).toContain("Rust plugin");
    expect(shell.textOf(rowOf(20412))).toContain("Terminal · pwsh in shell");
    expect(shell.textOf(rowOf(20530))).toContain("Terminal · pwsh in shell");
    expect(shell.textOf(rowOf(30000))).toContain("Browser");
    expect(shell.textOf(rowOf(18244))).not.toContain("plugin");
    // The claude and the node it started both open their conversation.
    const links = shell.all("ui-link").filter((n) => shell.textOf(n) === "Fix runner restart race");
    expect(links.map((n) => n.props.href)).toEqual(["papote:monitor/processes?c=c_1&range=10m", "papote:monitor/processes?c=c_1&range=10m"]);
    expect(shell.byText("ui-link", "Elsewhere").props.href).toBe("/c/c_2");
    // The macro server inherits the Rust plugin: its owner is muted, rust-analyzer's is not.
    const owners = shell.all("ui-text", { size: "small" }).filter((n) => shell.textOf(n) === "Rust plugin");
    expect(owners.map((n) => n.props.emphasis ?? null).sort()).toEqual(["low", null]);
  });

  it("finds a process by its conversation's title", async () => {
    await start(["processes"], { filter: "restart race" });
    const keys = shell.all("ui-table-row").map((r) => r.props.key);
    expect(keys).toContain("22610");
    expect(keys).toContain("22700");
    expect(keys).not.toContain("17702");
  });

  it("says in the drawer who started an agent session and that its next step is the conversation's", async () => {
    await start(["processes", "22610"]);
    const startedBy = shell.one("ui-kv-item", { label: "Started by" });
    expect(shell.textOf(startedBy)).toContain("Conversation");
    expect(shell.textOf(startedBy)).toContain("Fix runner restart race");
    const step = shell.one("ui-callout", { title: "Next step" });
    expect(shell.textOf(step)).toContain("Stop its turn from the conversation. Monitor only reads; it stops nothing.");
    const open = shell.find("ui-link", (n) => shell.textOf(n) === "Open the conversation");
    expect(open.props.href).toBe("papote:monitor/processes/22610?c=c_1&range=10m");
    expect(shell.all("ui-copy-button").map((c) => c.props.label)).toContain("Copy PID");
  });

  it("names a plugin's process and its workspace, with no next step of an agent", async () => {
    await start(["processes", "17790"]);
    const startedBy = shell.textOf(shell.one("ui-kv-item", { label: "Started by" }));
    expect(startedBy).toContain("Rust plugin");
    expect(startedBy).toContain("for dev");
    expect(startedBy).toContain("through the process that started it");
    expect(shell.all("ui-callout", { title: "Next step" })).toHaveLength(0);
  });

  it("offers Open the conversation in the row menu only for a conversation of this workspace", async () => {
    await start(["processes"]);
    const item = () => shell.find("ui-menu-item", (n) => n.props.label === "Open the conversation");
    const more = (pid: number) => shell.find("ui-icon-button", (n) => String(n.props.label).endsWith(` ${String(pid)}`));
    shell.event(more(17702), "press");
    await shell.settle();
    expect(item().props.disabled).toBe(true);
    shell.event(more(23104), "press");
    await shell.settle();
    expect(item().props.disabled).toBe(true);
    shell.event(more(22610), "press");
    await shell.settle();
    expect(item().props.disabled).toBe(false);
    shell.event(item(), "select");
    await shell.settle();
    expect(navigates().at(-1)).toMatchObject({ path: ["processes"], query: { c: "c_1", range: "10m" } });
  });
});

describe("By conversation", () => {
  const list = asConversations([
    { id: "c_a", title: "A", memoryNow: 3.4 * GB, memoryPeak: 3.7 * GB, processes: 4 },
    ...[1, 2, 3, 4, 5].map((i) => ({ id: `c_${String(i)}`, title: null, memoryNow: i * 100 * MB, memoryPeak: i * 100 * MB, processes: 1 })),
  ]);

  it("lists the top 5 by memory, with their share of the cap when it is known", () => {
    const capped = conversationRows(list, 4096);
    expect(capped.map((r) => r.id)).toEqual(["c_a", "c_5", "c_4", "c_3", "c_2"]);
    expect(capped[0]?.share).toBeCloseTo(3.4 * 1024 / 4096);
    expect(capped[0]?.near).toBe(true);
    expect(capped[1]?.near).toBe(false);
    const plain = conversationRows(list, null);
    expect(plain.every((r) => r.share === null && !r.near)).toBe(true);
  });

  it("is shown while the Agents kind is counted", () => {
    expect(showsConversations(asProcesses(ownedAnswer()))).toBe(true);
    expect(showsConversations(asProcesses(ownedAnswer("1h", false)))).toBe(false);
    expect(showsConversations(null)).toBe(false);
  });

  it("draws the conversations on the Memory page, each a link, without a cap's bar or note", async () => {
    await start(["memory"]);
    const card = shell.one("ui-card", { title: "By conversation" });
    const text = shell.textOf(card);
    expect(text).toContain("Fix runner restart race");
    expect(text).toContain("Elsewhere");
    expect(shell.byText("ui-link", "Fix runner restart race").props.href).toBe("papote:monitor/memory?c=c_1&range=10m");
    expect(text).not.toContain("claudeMaxMemoryMb");
    expect(shell.all("ui-meter")).toHaveLength(0);
    const table = shell.one("ui-table", { label: "Conversations holding memory now, each opening the conversation" });
    expect((table.props.columns as { label: string }[]).map((c) => c.label)).toEqual(["Conversation", "Processes", "Memory now", "Peak, 10 min"]);
    // One line a row: a long title is cut, a figure never wraps.
    const texts = [...shell.walk(table.id)].filter((n) => n.tag === "ui-text");
    expect(texts.length).toBeGreaterThan(0);
    expect(texts.every((t) => t.props.truncate === true)).toBe(true);
  });

  it("is left out of the Memory page while Agents is not counted", async () => {
    await start(["memory"], {}, backend({ processes: (a) => ownedAnswer(String(a.range ?? "1h"), false) }));
    expect(shell.all("ui-card", { title: "By conversation" })).toHaveLength(0);
  });

  it("with a cap, draws a bar per conversation, amber from 80%, and says what the cap is", async () => {
    // A shell only to give the view's runtime; the card is drawn here, not by the tab.
    shell = new FakeShell();
    running = shell;
    shell.install();
    const card = conversationsCard(memoryWords("en"), 4096);
    const answer = asProcesses({ ...ownedAnswer("1h"), byConversation: [{ id: "c_a", title: "Near", workspace: "dev", processes: 4, memoryNow: 3.4 * GB, memoryPeak: 3.7 * GB }, { id: "c_b", title: "Far", workspace: "dev", processes: 1, memoryNow: 512 * MB, memoryPeak: 640 * MB }] });
    const records = JSON.stringify(card.update(fakeEnv(answer)));
    expect(records).toContain("The cap is 4,096 MB per conversation (the workspace setting claudeMaxMemoryMb); a conversation near it is marked amber.");
    expect(records).toContain("Of the 4,096 MB cap");
    expect(records).toContain("\"warning\"");
    expect(records).toContain("85%");
    expect(records).toContain("13%");
  });
});
