import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

class MemoryStorage {
  data = new Map<string, string>();
  getItem(k: string): string | null { return this.data.get(k) ?? null; }
  setItem(k: string, v: string): void { this.data.set(k, v); }
  removeItem(k: string): void { this.data.delete(k); }
}

let storage: MemoryStorage;

// A fresh module per test is a "reload": the in-memory store starts empty.
async function load() {
  vi.resetModules();
  return import("../src/state/drafts");
}

beforeEach(() => {
  vi.useFakeTimers();
  storage = new MemoryStorage();
  vi.stubGlobal("localStorage", storage);
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe("drafts", () => {
  it("writes after the debounce and reads back after a reload", async () => {
    const a = await load();
    a.setDraft("c1", "hel");
    a.setDraft("c1", "hello");
    expect(storage.getItem("papote.draft.c1")).toBeNull();
    vi.advanceTimersByTime(400);
    expect(storage.getItem("papote.draft.c1")).toBe("hello");
    const b = await load();
    expect(b.draftOf("c1")).toBe("hello");
  });

  it("flushes a pending write", async () => {
    const a = await load();
    a.setDraft("c1", "x");
    a.flushDrafts();
    expect(storage.getItem("papote.draft.c1")).toBe("x");
  });

  it("drops the key when the message is sent (empty draft)", async () => {
    const a = await load();
    a.setDraft("c1", "hi");
    a.flushDrafts();
    a.setDraft("c1", "");
    expect(storage.getItem("papote.draft.c1")).toBeNull();
    vi.advanceTimersByTime(400);
    expect(storage.getItem("papote.draft.c1")).toBeNull();
  });

  it("drops the key and the text when the conversation is deleted", async () => {
    storage.setItem("papote.draft.c2", "keep me");
    const a = await load();
    expect(a.draftOf("c2")).toBe("keep me");
    a.dropDraft("c2");
    expect(storage.getItem("papote.draft.c2")).toBeNull();
    expect(a.draftOf("c2")).toBe("");
  });

  it("answers an empty draft for a missing value", async () => {
    const a = await load();
    expect(a.draftOf("none")).toBe("");
  });

  it("keeps working in memory when storage is absent or throws", async () => {
    vi.stubGlobal("localStorage", {
      getItem: () => { throw new Error("denied"); },
      setItem: () => { throw new Error("full"); },
      removeItem: () => { throw new Error("denied"); },
    });
    const a = await load();
    expect(a.draftOf("c3")).toBe("");
    a.setDraft("c3", "text");
    vi.advanceTimersByTime(400);
    expect(a.draftOf("c3")).toBe("text");
  });

  it("does not mix conversations", async () => {
    const a = await load();
    a.setDraft("c1", "one");
    a.setDraft("c2", "two");
    a.flushDrafts();
    const b = await load();
    expect([b.draftOf("c1"), b.draftOf("c2")]).toEqual(["one", "two"]);
  });
});
