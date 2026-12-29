// The conversation list's sort and own order (state/conversationOrder.ts), and the safe storage
// they are kept in (state/browserStorage.ts).

import type { Conversation } from "@bindings/Conversation";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { readStored, readStoredJson, writeStored } from "../src/state/browserStorage";
import type { ConversationGroup } from "../src/state/conversationGroups";
import {
  CONVERSATION_SORTS, DEFAULT_SORT, ORDER_KEY, SORT_KEY, inOwnOrder, movedOrders, parseOrders, parseSort, seedOrders, shownGroups,
} from "../src/state/conversationOrder";
import { nestConversations } from "../src/state/conversationTree";
import { compareOf, sortItems } from "../src/ui/lib/listOrder";

function conv(id: string, state: Conversation["state"], createdAt: number, updatedAt: number): Conversation {
  return {
    id, workspace: null, title: id, state, agent: "assistant", provider: "anthropic", model: "m", effort: null,
    costMicros: 0, createdAt, updatedAt, tags: [], approvalMode: "ask-large", messageCount: 0, modelChosen: false, effortChosen: false,
  };
}

class MemoryStorage implements Storage {
  private items = new Map<string, string>();
  get length() { return this.items.size; }
  clear() { this.items.clear(); }
  getItem(key: string) { return this.items.get(key) ?? null; }
  key(i: number) { return [...this.items.keys()][i] ?? null; }
  removeItem(key: string) { this.items.delete(key); }
  setItem(key: string, value: string) { this.items.set(key, value); }
}

const ids = (rows: readonly Conversation[]) => rows.map((c) => c.id);
const group = (slug: string | null, rows: Conversation[]): ConversationGroup => ({ slug, name: slug ?? "Outside", rows });
const option = (id: string) => CONVERSATION_SORTS.find((o) => o.id === id);

describe("the sorts", () => {
  const rows = [conv("a", "done", 3, 30), conv("b", "needs-you", 1, 10), conv("c", "your-turn", 2, 40), conv("d", "working", 4, 20), conv("e", "ended", 5, 50)];
  const sorted = (id: string, direction: "ascending" | "descending") => ids(sortItems(rows, option(id)?.compare, direction));

  it("orders State descending as needs you, working, your turn, done, ended, and back ascending", () => {
    expect(sorted("state", "descending")).toEqual(["b", "d", "c", "a", "e"]);
    expect(sorted("state", "ascending")).toEqual(["e", "a", "c", "d", "b"]);
  });

  it("orders Last activity by updatedAt and Created by createdAt", () => {
    expect(sorted("activity", "descending")).toEqual(["e", "c", "a", "d", "b"]);
    expect(sorted("activity", "ascending")).toEqual(["b", "d", "a", "c", "e"]);
    expect(sorted("created", "ascending")).toEqual(["b", "c", "a", "d", "e"]);
  });

  it("keeps the incoming order (newest first) among equal states, in both directions", () => {
    const same = [conv("x", "done", 0, 9), conv("y", "done", 0, 5)];
    expect(ids(sortItems(same, option("state")?.compare, "descending"))).toEqual(["x", "y"]);
  });
});

describe("Last activity over trees", () => {
  const under = (c: Conversation, parent: string): Conversation => ({ ...c, preparedBy: { conversation: parent, agent: "a", sharedFolder: false } });
  /** The ids as the list shows them: sorted as SelectList sorts a group, then nested. */
  const shown = (rows: readonly Conversation[], id: string, direction: "ascending" | "descending") =>
    ids(nestConversations(sortItems(rows, compareOf(option(id), rows), direction), new Set()));

  it("lifts a root above another root when its child is the newer, each row keeping its own time", () => {
    const rows = [conv("a", "done", 1, 10), conv("b", "done", 2, 20), under(conv("k", "done", 3, 30), "a")];
    expect(shown(rows, "activity", "descending")).toEqual(["a", "k", "b"]);
    expect(rows.map((c) => c.updatedAt)).toEqual([10, 20, 30]);
  });

  it("puts the tree with the newest row last when ascending", () => {
    const rows = [conv("a", "done", 1, 10), conv("b", "done", 2, 20), under(conv("k", "done", 3, 30), "a")];
    expect(shown(rows, "activity", "ascending")).toEqual(["b", "a", "k"]);
  });

  it("sorts a subtree among its siblings by its newest row, two levels down", () => {
    const rows = [
      conv("r", "done", 1, 1), conv("s", "done", 2, 40), under(conv("c1", "done", 3, 5), "r"), under(conv("c2", "done", 4, 8), "r"),
      under(conv("g", "done", 5, 50), "c1"), under(conv("h", "done", 6, 2), "c1"),
    ];
    expect(shown(rows, "activity", "descending")).toEqual(["r", "c1", "g", "h", "c2", "s"]);
    expect(shown(rows, "activity", "ascending")).toEqual(["s", "r", "c2", "c1", "h", "g"]);
  });

  it("keeps a row whose parent is not listed a root, sorted by its own tree", () => {
    const rows = [under(conv("x", "done", 1, 30), "gone"), conv("p", "done", 2, 10), under(conv("y", "done", 3, 20), "p"), under(conv("o", "done", 4, 5), "gone")];
    expect(shown(rows, "activity", "descending")).toEqual(["x", "p", "y", "o"]);
    expect(shown(rows, "activity", "ascending")).toEqual(["o", "p", "y", "x"]);
  });

  it("leaves State and Created sorting each row by its own", () => {
    const rows = [conv("a", "done", 1, 10), conv("b", "needs-you", 2, 20), under(conv("k", "needs-you", 3, 30), "a")];
    expect(option("state")?.compareIn).toBeUndefined();
    expect(option("created")?.compareIn).toBeUndefined();
    expect(shown(rows, "created", "descending")).toEqual(["b", "a", "k"]);
    expect(shown(rows, "state", "descending")).toEqual(["b", "a", "k"]);
  });

  it("seeds the own order from the trees' order", () => {
    const rows = [conv("a", "done", 1, 10), conv("b", "done", 2, 20), under(conv("k", "done", 3, 30), "a")];
    const seeded = seedOrders([group(null, rows)], DEFAULT_SORT, new Map()).get("");
    expect(seeded).toEqual(["a", "k", "b"]);
    expect(ids(nestConversations(inOwnOrder(rows, seeded), new Set()))).toEqual(shown(rows, "activity", "descending"));
  });
});

describe("parseSort", () => {
  it("defaults to Last activity, newest first, when absent or not understood", () => {
    expect(DEFAULT_SORT).toEqual({ id: "activity", direction: "descending" });
    for (const bad of [undefined, 3, "state", [], { id: "nope", direction: "ascending" }, { id: "state", direction: "up" }]) {
      expect(parseSort(bad)).toEqual(DEFAULT_SORT);
    }
  });

  it("reads null as the own order and a known sort as it is", () => {
    expect(parseSort(null)).toBeNull();
    expect(parseSort({ id: "created", direction: "ascending" })).toEqual({ id: "created", direction: "ascending" });
  });
});

describe("parseOrders", () => {
  it("keeps each group's text ids and drops the rest", () => {
    const orders = parseOrders(JSON.parse('{"": ["a", 1, "b"], "dev": ["c"], "bad": "x", "__proto__": ["p"]}'));
    expect([...orders]).toEqual([["", ["a", "b"]], ["dev", ["c"]], ["__proto__", ["p"]]]);
  });

  it("answers no orders for what is not an object", () => {
    for (const bad of [undefined, null, 3, "x", ["a"]]) expect(parseOrders(bad).size).toBe(0);
  });
});

describe("the own order", () => {
  const rows = [conv("new", "done", 9, 9), conv("a", "done", 1, 1), conv("b", "done", 2, 2)];

  it("puts what the stored order does not hold first, then the stored order, ignoring gone ids", () => {
    expect(ids(inOwnOrder(rows, ["b", "gone", "a"]))).toEqual(["new", "b", "a"]);
    expect(ids(inOwnOrder(rows, undefined))).toEqual(["new", "a", "b"]);
  });

  it("leaves the groups as they come under a sort, and orders each by its own key without one", () => {
    const groups = [group(null, rows), group("dev", [conv("d1", "done", 0, 0), conv("d2", "done", 0, 0)])];
    expect(shownGroups(groups, DEFAULT_SORT, new Map())).toBe(groups);
    const shown = shownGroups(groups, null, new Map([["", ["b", "a"]], ["dev", ["d2", "d1"]]]));
    expect(shown.map((g) => ids(g.rows))).toEqual([["new", "b", "a"], ["d2", "d1"]]);
  });

  it("starts a group without an order from the order the previous sort showed, and keeps one it has", () => {
    const groups = [group(null, rows), group("dev", [conv("d1", "done", 1, 1), conv("d2", "done", 2, 2)])];
    const seeded = seedOrders(groups, { id: "created", direction: "ascending" }, new Map([["dev", ["d2", "d1"]]]));
    expect(seeded.get("")).toEqual(["a", "b", "new"]);
    expect(seeded.get("dev")).toEqual(["d2", "d1"]);
    const orders = new Map([["", ["x"]]]);
    expect(seedOrders(groups, null, orders)).toBe(orders);
  });

  it("writes a move into its group, without the ids no longer listed", () => {
    const shown = shownGroups([group(null, rows), group("dev", [conv("d1", "done", 0, 0)])], null, new Map([["", ["gone", "a", "b"]]]));
    const after = movedOrders(shown, ["b"], { group: 0, index: 0, before: "new" }, new Map([["", ["gone", "a", "b"]], ["dev", ["d1"]]]));
    expect(after.get("")).toEqual(["b", "new", "a"]);
    expect(after.get("dev")).toEqual(["d1"]);
  });
});

describe("browserStorage", () => {
  it("reads and writes, and removes on null", () => {
    const store = new MemoryStorage();
    expect(writeStored("k", "[1]", store)).toBe(true);
    expect(readStoredJson("k", store)).toEqual([1]);
    expect(writeStored("k", null, store)).toBe(true);
    expect(readStored("k", store)).toBeNull();
  });

  it("never throws: no storage, bad JSON, a refusing storage", () => {
    expect(readStored("k", null)).toBeNull();
    expect(writeStored("k", "v", null)).toBe(false);
    const store = new MemoryStorage();
    store.setItem("k", "{not json");
    expect(readStoredJson("k", store)).toBeUndefined();
    const refusing = new MemoryStorage();
    refusing.getItem = () => { throw new Error("denied"); };
    refusing.setItem = () => { throw new Error("full"); };
    expect(readStored("k", refusing)).toBeNull();
    expect(writeStored("k", "v", refusing)).toBe(false);
  });
});

describe("the stored choice", () => {
  let store: MemoryStorage;
  beforeEach(() => {
    store = new MemoryStorage();
    vi.stubGlobal("localStorage", store);
    vi.resetModules();
  });
  afterEach(() => { vi.unstubAllGlobals(); });

  const load = () => import("../src/state/conversationOrder");
  const rows = [conv("a", "done", 1, 20), conv("b", "needs-you", 2, 10)];

  it("starts on the default, then remembers the own order, seeded from what was shown", async () => {
    const m = await load();
    expect(m.conversationSort()).toEqual(DEFAULT_SORT);
    m.chooseConversationSort(null, [group(null, rows)]);
    expect(m.conversationSort()).toBeNull();
    expect(store.getItem(SORT_KEY)).toBe("null");
    expect(JSON.parse(store.getItem(ORDER_KEY) ?? "")).toEqual({ "": ["a", "b"] });
    m.moveConversations(m.shownGroups([group(null, rows)], null, m.conversationOrders()), ["b"], { group: 0, index: 0, before: "a" });
    expect(JSON.parse(store.getItem(ORDER_KEY) ?? "")).toEqual({ "": ["b", "a"] });
  });

  it("reads back what was stored, and survives bad JSON", async () => {
    store.setItem(SORT_KEY, JSON.stringify({ id: "state", direction: "ascending" }));
    store.setItem(ORDER_KEY, "{oops");
    const m = await load();
    expect(m.conversationSort()).toEqual({ id: "state", direction: "ascending" });
    expect(m.conversationOrders().size).toBe(0);
  });
});
