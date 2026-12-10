import type { ActivityEntry } from "@bindings/ActivityEntry";
import type { ActivitySnapshot } from "@bindings/ActivitySnapshot";
import { describe, expect, it } from "vitest";
import { Topics } from "../src/api/topics";
import { countOutcome, formatBytes, matches, metaParts, newestFirst, pluginsSeen } from "../src/state/activity";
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
    expect(log.filter((e) => matches(e, { plugin: null, outcome: "all" }))).toHaveLength(3);
    expect(log.filter((e) => matches(e, { plugin: null, outcome: "refused" })).map((e) => e.number)).toEqual([1]);
    expect(log.filter((e) => matches(e, { plugin: "files", outcome: "all" })).map((e) => e.number)).toEqual([3, 2]);
    expect(log.filter((e) => matches(e, { plugin: "files", outcome: "refused" }))).toHaveLength(0);
  });

  it("lists the plugins seen and counts outcomes", () => {
    expect(pluginsSeen(log)).toEqual(["demo", "files"]);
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

  it("reads and writes the plugin filter", () => {
    expect(parseActivityPlugin("files")).toBe("files");
    expect(parseActivityPlugin("")).toBeNull();
    expect(parseActivityPlugin("a/b")).toBeNull();
    expect(parseActivityPlugin(null)).toBeNull();
    expect(searchWithActivityPlugin("?rpane=activity", "files")).toBe("?rpane=activity&plugin=files");
    expect(searchWithActivityPlugin("?rpane=activity&plugin=files", null)).toBe("?rpane=activity");
  });
});
