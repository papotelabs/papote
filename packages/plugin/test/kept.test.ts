// A view's kept state (view/kept.ts) over `viewState`: one read of the declared keys, synchronous
// reads after it, writes at once or debounced, nothing written after a failed read, bounded maps,
// and the last writes posted when the view is disposed.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createKeptState, KEPT_TYPED_MS, type KeptHost } from "../src/view/kept";
import { createView } from "../src/view/view";
import { fakePort } from "./fakePort";

/** A store the test fills and reads; `fail.read` / `fail.write` make the next calls reject. */
function fakeHost(kept: Record<string, unknown> = {}) {
  const store = { ...kept };
  const writes: [string, unknown][] = [];
  const reads: (readonly string[] | undefined)[] = [];
  const fail = { read: null as Error | null, write: null as Error | null };
  const host: KeptHost = {
    state: {
      get: (key) => Promise.resolve(store[key] as never),
      getAll: (keys) => {
        reads.push(keys);
        if (fail.read !== null) return Promise.reject(fail.read);
        return Promise.resolve(Object.fromEntries((keys ?? []).filter((k) => k in store).map((k) => [k, store[k]])));
      },
      set: (key, value) => {
        if (fail.write !== null) return Promise.reject(fail.write);
        writes.push([key, value]);
        if (value === null) Reflect.deleteProperty(store, key);
        else store[key] = value;
        return Promise.resolve();
      },
    },
    onDispose: () => undefined,
  };
  return { host, store, writes, reads, fail };
}

/** Lets the chained writes run (each takes a few microtasks); works under fake timers too. */
const settle = async () => { for (let i = 0; i < 200; i++) await Promise.resolve(); };
const sortOf = (v: unknown) => (v === "name" || v === "date" ? v : undefined);
const textOf = (v: unknown) => (typeof v === "string" ? v : undefined);
const lineOf = (v: unknown) => (typeof v === "number" ? v : undefined);

let warn: ReturnType<typeof vi.spyOn>;
beforeEach(() => { warn = vi.spyOn(console, "warn").mockImplementation(() => undefined); });
afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe("keptState fields", () => {
  it("reads every declared key in one getAll, validated, and answers synchronously after", async () => {
    const f = fakeHost({ "tree.sort": "date", "note.draft": 42 });
    const kept = createKeptState(f.host);
    const sort = kept.field("tree.sort", "name", sortOf);
    const note = kept.field("note.draft", "", textOf, { typed: true });
    expect(kept.status()).toBe("new");
    await kept.load();
    expect(f.reads).toEqual([["tree.sort", "note.draft"]]);
    expect(kept.status()).toBe("ready");
    expect(sort.get()).toBe("date");
    expect(note.get()).toBe("");
    await kept.load();
    expect(f.reads).toHaveLength(1);
  });

  it("writes a choice at once, and removes the key at the default", async () => {
    const f = fakeHost();
    const kept = createKeptState(f.host);
    const sort = kept.field("tree.sort", "name", sortOf);
    await kept.load();
    sort.set("date");
    expect(sort.get()).toBe("date");
    await settle();
    sort.set("name");
    await settle();
    expect(f.writes).toEqual([["tree.sort", "date"], ["tree.sort", null]]);
  });

  it("writes typed text after the debounce, at flush, and clears it at once", async () => {
    vi.useFakeTimers();
    const f = fakeHost();
    const kept = createKeptState(f.host);
    const note = kept.field("note.draft", "", textOf, { typed: true });
    await kept.load();
    note.set("hel");
    note.set("hello");
    await vi.advanceTimersByTimeAsync(KEPT_TYPED_MS - 1);
    expect(f.writes).toEqual([]);
    await vi.advanceTimersByTimeAsync(1);
    expect(f.writes).toEqual([["note.draft", "hello"]]);
    note.set("hello there");
    kept.flush();
    await settle();
    note.set("more");
    note.clear();
    await vi.advanceTimersByTimeAsync(KEPT_TYPED_MS);
    expect(f.writes).toEqual([["note.draft", "hello"], ["note.draft", "hello there"], ["note.draft", null]]);
  });

  it("keeps what was set before the read answered, and writes it then", async () => {
    const f = fakeHost({ "tree.sort": "date", other: "x" });
    const kept = createKeptState(f.host);
    const sort = kept.field("tree.sort", "name", sortOf);
    const other = kept.field("other", "", textOf);
    const loading = kept.load();
    sort.set("name");
    expect(kept.status()).toBe("loading");
    await loading;
    await settle();
    expect(sort.get()).toBe("name");
    expect(other.get()).toBe("x");
    expect(f.writes).toEqual([["tree.sort", null]]);
  });

  it("after a failed read: defaults, nothing written, and the next change reads again", async () => {
    const f = fakeHost({ "tree.sort": "date", other: "x" });
    const kept = createKeptState(f.host);
    const sort = kept.field("tree.sort", "name", sortOf);
    const other = kept.field("other", "", textOf);
    f.fail.read = new Error("offline");
    await kept.load();
    expect(kept.status()).toBe("unreadable");
    expect(sort.get()).toBe("name");
    sort.set("date");
    await settle();
    expect(f.writes).toEqual([]);
    f.fail.read = null;
    sort.set("name");
    await settle();
    expect(kept.status()).toBe("ready");
    // Shown already: the field left alone keeps what the view drew, and nothing overwrites the store.
    expect(other.get()).toBe("");
    expect(f.writes).toEqual([["tree.sort", null]]);
    expect(f.store).toEqual({ other: "x" });
  });

  it("never reads again without a workspace, and logs nothing for it", async () => {
    const f = fakeHost();
    const kept = createKeptState(f.host);
    const sort = kept.field("tree.sort", "name", sortOf);
    f.fail.read = Object.assign(new Error("no workspace"), { code: "no-workspace" });
    await kept.load();
    sort.set("date");
    await settle();
    expect(f.reads).toHaveLength(1);
    expect(sort.get()).toBe("date");
    expect(warn).not.toHaveBeenCalled();
  });

  it("logs a failed write without throwing, and the next change writes again", async () => {
    const f = fakeHost();
    const kept = createKeptState(f.host);
    const sort = kept.field("tree.sort", "name", sortOf);
    await kept.load();
    f.fail.write = new Error("full");
    sort.set("date");
    await settle();
    expect(warn).toHaveBeenCalledWith(expect.stringContaining('"tree.sort" was not kept'), expect.any(Error));
    f.fail.write = null;
    sort.set("date");
    await settle();
    expect(f.writes).toEqual([["tree.sort", "date"]]);
  });

  it("refuses a key declared twice, or that is no viewState key", () => {
    const kept = createKeptState(fakeHost().host);
    kept.field("a", 0, lineOf);
    expect(() => kept.field("a", 0, lineOf)).toThrow(/twice/);
    expect(() => kept.map("not a key", lineOf)).toThrow(/no viewState key/);
  });

  it("reads a value declared after load at the next load, and only it", async () => {
    const f = fakeHost({ a: 1, b: 2 });
    const kept = createKeptState(f.host);
    const a = kept.field("a", 0, lineOf);
    await kept.load();
    const b = kept.field("b", 0, lineOf);
    expect(b.get()).toBe(0);
    b.set(5);
    await settle();
    expect(f.writes).toEqual([]);
    await kept.load();
    expect(f.reads).toEqual([["a"], ["b"]]);
    expect(a.get()).toBe(1);
    expect(b.get()).toBe(5);
    await settle();
    expect(f.writes).toEqual([["b", 5]]);
    await kept.load();
    expect(f.reads).toHaveLength(2);
  });

  it("reads what was declared while a read ran before answering", async () => {
    const f = fakeHost({ a: 1, b: 2 });
    const kept = createKeptState(f.host);
    kept.field("a", 0, lineOf);
    const loading = kept.load();
    const b = kept.field("b", 0, lineOf);
    await loading;
    expect(b.get()).toBe(2);
    expect(kept.status()).toBe("ready");
  });
});

describe("keptState maps", () => {
  it("keeps one value per item, the least recently set dropped past max, read back validated", async () => {
    const f = fakeHost({ places: [["a.md", 3], ["b.md", "bad"], "junk", ["c.md", 9]] });
    const kept = createKeptState(f.host);
    const places = kept.map("places", lineOf, { max: 3 });
    await kept.load();
    expect(places.ids()).toEqual(["a.md", "c.md"]);
    places.set("d.md", 1);
    places.set("a.md", 4);
    places.set("e.md", 2);
    expect(places.ids()).toEqual(["d.md", "a.md", "e.md"]);
    expect(places.get("c.md")).toBeUndefined();
    places.prune((id) => id !== "d.md");
    await settle();
    expect(f.store.places).toEqual([["a.md", 4], ["e.md", 2]]);
    places.delete("a.md");
    places.delete("e.md");
    await settle();
    expect(f.store).toEqual({});
  });

  it("drops its oldest items when the value would pass 16 KiB", async () => {
    const f = fakeHost();
    const kept = createKeptState(f.host);
    const notes = kept.map("notes", textOf, { max: 100 });
    await kept.load();
    for (let i = 0; i < 20; i++) notes.set(`n${i}`, "x".repeat(1000));
    await settle();
    const written = f.store.notes as [string, string][];
    expect(new TextEncoder().encode(JSON.stringify(written)).length).toBeLessThanOrEqual(16 * 1024);
    expect(written.at(-1)?.[0]).toBe("n19");
    expect(notes.ids()).toEqual(written.map(([id]) => id));
  });

  it("merges what the view set before the read over what is kept, and forgets what it deleted", async () => {
    const f = fakeHost({ places: [["a", 1], ["b", 2]] });
    const kept = createKeptState(f.host);
    const places = kept.map("places", lineOf);
    const loading = kept.load();
    places.set("c", 3);
    places.delete("a");
    await loading;
    await settle();
    expect(places.ids()).toEqual(["b", "c"]);
    expect(f.store.places).toEqual([["b", 2], ["c", 3]]);
  });
});

describe("keptState at dispose", () => {
  const init = { t: "init", api: 1, slot: "shell.tab", context: { tab: "t", path: [], query: {} }, theme: { mode: "light", tokens: {} }, locale: "en", size: "regular" } as const;

  it("posts the typed text still waiting once dispose handlers run, unanswered", async () => {
    const { port, posted, shell } = fakePort();
    const v = createView(port);
    shell(init);
    const kept = createKeptState(v);
    const note = kept.field("note.draft", "", textOf, { typed: true });
    const loading = kept.load();
    shell({ t: "result", id: 1, ok: true, value: { values: {} } });
    await loading;
    note.set("half typed");
    shell({ t: "dispose" });
    await settle();
    expect(posted.filter((m) => m.t === "state-set")).toEqual([{ t: "state-set", id: 2, key: "note.draft", value: "half typed" }]);
    await expect(v.state.set("other", 1)).resolves.toBeUndefined();
    await expect(v.state.get("other")).rejects.toMatchObject({ code: "disposed" });
  });
});
