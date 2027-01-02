import type { ActivityEntry } from "@bindings/ActivityEntry";
import type { ActivitySnapshot } from "@bindings/ActivitySnapshot";
import { describe, expect, it } from "vitest";
import { Topics } from "../src/api/topics";
import { countOutcome, dataParts, isPlainText, rowText, typeInterface, formatBytes, formatCost, formatTokens, matches, mergeRuns, metaParts, newestFirst, pluginsSeen, rowMeta } from "../src/state/activity";
import { parseActivityPlugin, parseRightPane, searchWithActivityPlugin, searchWithRightPane } from "../src/state/routes";
import { FakeTransport, settle } from "./fakes";

const T = "workspace/dev/activity";

function entry(number: number, over: Partial<ActivityEntry> = {}): ActivityEntry {
  return {
    number,
    at: 1_763_300_000_000 + number * 1000,
    workspace: "dev",
    plugin: "demo",
    interface: "http",
    target: `https://example.com:443/${number}`,
    outcome: "allowed",
    bytes: 0,
    count: 1,
    ...over,
  };
}

function setup() {
  const transport = new FakeTransport();
  const frames: (() => void)[] = [];
  const topics = new Topics(transport, (fn) => frames.push(fn));
  const frame = () => {
    for (const fn of frames.splice(0)) fn();
  };
  return { transport, topics, frame };
}

describe("the activity ring through the topic layer", () => {
  it("appends while short of capacity, then overwrites the oldest slot; newest first by number", async () => {
    const { transport, topics, frame } = setup();
    const handle = topics.acquire<ActivitySnapshot>(T);
    transport.of("sub")[0]?.resolve({ topic: T, seq: 1, snapshot: { entries: [entry(1), entry(2)], capacity: 3 } });
    await settle();
    const data = () => handle.state.data;
    const keptTwo = data()?.entries[1];

    // Slot 2: the array's length, an append.
    transport.push({ topic: T, seq: 2, ops: [{ op: "set", path: ["entries", 2], value: entry(3) }] });
    frame();
    expect(data()?.entries.map((e) => e.number)).toEqual([1, 2, 3]);

    // Entry 4 replaces entry 1 at slot 0; entry 2's object is untouched (its row is kept).
    transport.push({ topic: T, seq: 3, ops: [{ op: "set", path: ["entries", 0], value: entry(4, { outcome: "refused", reason: "not granted" }) }] });
    frame();
    const entries = data()?.entries ?? [];
    expect(entries.map((e) => e.number)).toEqual([4, 2, 3]);
    expect(entries[1]).toBe(keptTwo);
    expect(newestFirst(entries).map((e) => e.number)).toEqual([4, 3, 2]);
    expect(newestFirst(entries)[2]).toBe(keptTwo);
  });

  it("resubscribes when a patch skips a seq, or a slot leaves a hole", async () => {
    const { transport, topics, frame } = setup();
    topics.acquire<ActivitySnapshot>(T);
    transport.of("sub")[0]?.resolve({ topic: T, seq: 1, snapshot: { entries: [entry(1)], capacity: 1000 } });
    await settle();
    transport.push({ topic: T, seq: 3, ops: [{ op: "set", path: ["entries", 1], value: entry(2) }] });
    expect(transport.of("sub")).toHaveLength(2);

    transport.of("sub")[1]?.resolve({ topic: T, seq: 5, snapshot: { entries: [entry(1)], capacity: 1000 } });
    await settle();
    transport.push({ topic: T, seq: 6, ops: [{ op: "set", path: ["entries", 5], value: entry(6) }] });
    frame();
    expect(transport.of("sub")).toHaveLength(3);
    expect(topics.resubscribes).toBe(2);
  });
});

describe("activity filters and labels", () => {
  const log = [
    entry(3, { plugin: "files", interface: "filesystem", access: "write", count: 4, target: "C:\\work" }),
    entry(1, { outcome: "refused", reason: "host not granted" }),
    entry(2, { plugin: "files", outcome: "failed" }),
  ];

  it("filters by plugin and by outcome", () => {
    expect(log.filter((e) => matches(e, { plugin: null, outcome: "all", type: "all" }))).toHaveLength(3);
    expect(log.filter((e) => matches(e, { plugin: null, outcome: "refused", type: "all" })).map((e) => e.number)).toEqual([1]);
    expect(log.filter((e) => matches(e, { plugin: "files", outcome: "all", type: "all" })).map((e) => e.number)).toEqual([3, 2]);
    expect(log.filter((e) => matches(e, { plugin: "files", outcome: "refused", type: "all" }))).toHaveLength(0);
  });

  it("lists the plugins seen and counts outcomes", () => {
    expect(pluginsSeen(log)).toEqual(["demo", "files"]);
    expect(pluginsSeen(log, ["git", "demo"])).toEqual(["demo", "files", "git"]);
    expect(countOutcome(log, "refused")).toBe(1);
    expect(countOutcome(log, "failed")).toBe(1);
  });

  it("says the interface, access, folded uses and bytes", () => {
    expect(metaParts(log[0] ?? entry(0))).toEqual(["Files", "write", "4 uses"]);
    expect(metaParts(entry(9, { bytes: 2048 }))).toEqual(["HTTP", "2.0 KB"]);
    expect(metaParts(entry(10, { interface: "conversation" }))).toEqual(["Conversation"]);
    expect(formatBytes(0)).toBe("");
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(5 * 1024 * 1024)).toBe("5.0 MB");
  });
});

describe("dense row formatting", () => {
  it("formats tokens, cost and the clock compactly", () => {
    expect(formatTokens(340)).toBe("340");
    expect(formatTokens(1200)).toBe("1.2k");
    expect(formatTokens(1000)).toBe("1k");
    expect(formatTokens(12_345)).toBe("12k");
    expect(formatTokens(2_500_000)).toBe("2.5M");
    expect(formatTokens(-1)).toBe("0");
    expect(formatCost(4200)).toBe("$0.0042");
    expect(formatCost(1_250_000)).toBe("$1.25");
    expect(formatCost(0)).toBe("$0");
    expect(formatCost(40)).toBe("<$0.0001");
    expect(formatCost(-5)).toBe("");
  });

  it("shows one row per program run: a start goes once its end is listed, the oldest start first", () => {
    const run = (n: number, reason: string, over: Partial<ActivityEntry> = {}) => entry(n, { interface: "process", target: "git", reason, ...over });
    const list = [
      run(7, "exit 1", { outcome: "failed" }), // ends the start 3
      run(6, "started"), // still runs
      run(5, "exit 0"), // ends the start 2
      run(4, "not granted", { outcome: "refused" }), // never started
      run(3, "started"),
      run(2, "started"),
      run(1, "exit 0", { plugin: "files" }), // an end whose start is not listed
      entry(0),
    ];
    const rows = mergeRuns(list);
    expect(rows.map((e) => e.number)).toEqual([7, 6, 5, 4, 1, 0]);
    // The same objects, so a row is kept while its entry is.
    expect(rows[0]).toBe(list[0]);
  });

  it("says a model request as Model · purpose · tokens · cost, leaving out what is absent", () => {
    const m = entry(1, { interface: "model", plugin: "papote", target: "claude-x", purpose: "title", inputTokens: 1200, outputTokens: 340, costMicros: 4200 });
    expect(metaParts(m)).toEqual(["Model", "title", "1.2k in / 340 out", "$0.0042"]);
    expect(metaParts(entry(2, { interface: "model", inputTokens: 5 }))).toEqual(["Model", "5 in"]);
    expect(metaParts(entry(3, { interface: "model", outputTokens: 7 }))).toEqual(["Model", "7 out"]);
    expect(metaParts(entry(4, { interface: "model" }))).toEqual(["Model"]);
    expect(rowMeta(m, "papote").plugin).toBeNull();
  });

  it("warns only for a refusal, a failure or a non-zero exit", () => {
    const run = (over: Partial<ActivityEntry>) => rowMeta(entry(1, { interface: "process", ...over }), "Runner");
    expect(run({ reason: "exit 0" })).toMatchObject({ plugin: "Runner", detail: "exit 0", warn: false });
    expect(run({ reason: "started" }).warn).toBe(false);
    expect(run({ reason: "exit 0" }).warn).toBe(false);
    expect(run({ reason: "exit 2" }).warn).toBe(true);
    expect(run({ reason: "exit 10" }).warn).toBe(true);
    expect(run({ outcome: "refused", reason: "not granted" })).toMatchObject({ detail: "not granted", warn: true });
    expect(run({ outcome: "failed" })).toMatchObject({ detail: "", warn: true });
    expect(run({})).toMatchObject({ detail: "", warn: false });
    expect(rowMeta(entry(2, { interface: "grant", reason: "network", outcome: "revoked" }), "x")).toMatchObject({ detail: "", warn: false });
  });
});

describe("?rpane", () => {
  it("knows only the panes the shell has", () => {
    expect(parseRightPane("activity")).toBe("activity");
    expect(parseRightPane("usage")).toBeNull();
    expect(parseRightPane(null)).toBeNull();
  });

  it("is set and removed keeping the other parameters", () => {
    expect(searchWithRightPane("?c=c_1", "activity")).toBe("?c=c_1&rpane=activity");
    expect(searchWithRightPane("?c=c_1&rpane=activity", null)).toBe("?c=c_1");
    expect(searchWithRightPane("?rpane=activity", null)).toBe("");
  });

  it("keeps the plugin filter with Activity and drops it with any other pane", () => {
    expect(searchWithRightPane("?rpane=activity&plugin=files", "activity")).toBe("?rpane=activity&plugin=files");
    expect(searchWithRightPane("?rpane=activity&plugin=files", null)).toBe("");
    expect(searchWithRightPane("?rpane=activity&plugin=files", "git:changes")).toBe("?rpane=git%3Achanges");
  });

  it("filters by type: plugin uses are the sandbox's interfaces, the others one interface each", () => {
    const log = [entry(1), entry(2, { interface: "tool", plugin: "papote" }), entry(3, { interface: "model" }), entry(4, { interface: "event" }), entry(5, { interface: "user" }), entry(6, { interface: "request" })];
    const of = (type: Parameters<typeof matches>[1]["type"]) => log.filter((e) => matches(e, { plugin: null, outcome: "all", type })).map((e) => e.number);
    expect(of("all")).toEqual([1, 2, 3, 4, 5, 6]);
    expect(of("plugin")).toEqual([1]);
    expect(of("tool")).toEqual([2]);
    expect(of("event")).toEqual([4]);
    expect(of("request")).toEqual([6]);
    expect(typeInterface("all")).toBeNull();
    expect(typeInterface("plugin")).toBeNull();
    expect(typeInterface("user")).toBe("user");
  });

  it("shows a summary as the row's text, the kind and the decision, and no plugin for the core's records", () => {
    const answer = entry(1, { interface: "user", plugin: "papote", target: "c_1", kind: "user.answer", data: { decision: "declined", secret: "x" } });
    expect(rowText(answer)).toBe("Declined a card");
    const core = (kind: string, over: Partial<ActivityEntry> = {}) => entry(9, { interface: "user", plugin: "papote", target: "c_1", kind, ...over });
    expect(rowText(core("user.message"))).toBe("Sent a message");
    expect(rowText(core("user.stop"))).toBe("Stopped a turn");
    expect(rowText(core("user.conversation.close"))).toBe("Closed a conversation");
    expect(rowText(core("user.conversation.reopen"))).toBe("Reopened a conversation");
    expect(rowText(core("user.answer", { data: { decision: "answered" } }))).toBe("Answered a card");
    expect(rowText(core("user.setting", { target: "activityKeepDays" }))).toBe("Changed a setting: activityKeepDays");
    expect(rowText(core("user.setting"))).toBe("Changed a setting");
    expect(rowText(core("request.ask", { interface: "request" }))).toBe("Asked a question");
    expect(rowText(core("request.agent.nested", { interface: "request" }))).toBe("Called an agent (nested)");
    expect(rowText(core("user.future"))).toBe("user.future");
    expect(rowText(core("tool.call", { interface: "tool", target: "files.read" }))).toBe("files.read");
    expect(isPlainText(core("user.message"))).toBe(true);
    expect(isPlainText(core("tool.call", { interface: "tool", target: "files.read" }))).toBe(false);
    expect(rowText(entry(2, { interface: "event", plugin: "git", kind: "git.pull-request.merged", summary: "PR #4 merged" }))).toBe("PR #4 merged");
    expect(metaParts(answer)).toEqual(["You", "user.answer", "declined"]);
    expect(dataParts(answer)).toEqual(["declined"]);
    expect(dataParts(entry(3, { data: "text" }))).toEqual([]);
    expect(dataParts(entry(4, { data: { decision: 3 } }))).toEqual([]);
    expect(rowMeta(answer, "Papote").plugin).toBeNull();
    expect(rowMeta(entry(5, { interface: "tool", plugin: "papote", kind: "tool.call" }), "Papote")).toMatchObject({ plugin: null, parts: ["Tool call", "tool.call"] });
    expect(rowMeta(entry(6, { interface: "event", plugin: "git", kind: "git.x" }), "Git")).toMatchObject({ plugin: "Git", parts: ["Event", "git.x"] });
  });

  it("reads and writes the plugin filter", () => {
    expect(parseActivityPlugin("files")).toBe("files");
    expect(parseActivityPlugin("")).toBeNull();
    expect(parseActivityPlugin("a/b")).toBeNull();
    expect(parseActivityPlugin(null)).toBeNull();
    expect(searchWithActivityPlugin("?rpane=activity", "files")).toBe("?rpane=activity&plugin=files");
    expect(searchWithActivityPlugin("?rpane=activity&plugin=files", null)).toBe("?rpane=activity");
  });
});
