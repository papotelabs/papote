import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { WORKSPACE_PLACES_KEY, keptAddress, parseWorkspacePlaces, workspaceCardHref, workspaceOfAddress } from "../src/state/placeMemory";

class MemoryStorage implements Storage {
  private items = new Map<string, string>();
  get length() { return this.items.size; }
  clear() { this.items.clear(); }
  getItem(key: string) { return this.items.get(key) ?? null; }
  key(i: number) { return [...this.items.keys()][i] ?? null; }
  removeItem(key: string) { this.items.delete(key); }
  setItem(key: string, value: string) { this.items.set(key, value); }
}

describe("placeMemory", () => {
  it("keeps only in-app addresses", () => {
    expect(keptAddress("/w/dev/files?c=c_1")).toBe("/w/dev/files?c=c_1");
    expect(keptAddress("//evil.example/x")).toBeNull();
    expect(keptAddress("https://evil.example/")).toBeNull();
    expect(keptAddress("/a\\b")).toBeNull();
    expect(keptAddress(42)).toBeNull();
    expect(keptAddress(`/${"x".repeat(5000)}`)).toBeNull();
  });

  it("reads the workspace of an address", () => {
    expect(workspaceOfAddress("/w/dev")).toBe("dev");
    expect(workspaceOfAddress("/w/dev/wiki?c=c_1")).toBe("dev");
    expect(workspaceOfAddress("/settings/general?ws=dev")).toBeNull();
    expect(workspaceOfAddress("/")).toBeNull();
  });

  it("drops stored places that do not belong to their workspace", () => {
    expect(parseWorkspacePlaces({ dev: "/w/dev/wiki", mkt: "/w/dev/files", x: 3, ops: "//evil" })).toEqual({ dev: "/w/dev/wiki" });
    expect(parseWorkspacePlaces("nope")).toEqual({});
  });
});

describe("a Home workspace card's address", () => {
  let store: MemoryStorage;
  beforeEach(() => {
    store = new MemoryStorage();
    vi.stubGlobal("localStorage", store);
  });
  afterEach(() => { vi.unstubAllGlobals(); });

  const left = (places: Record<string, string>) => { store.setItem(WORKSPACE_PLACES_KEY, JSON.stringify(places)); };

  it("opens where the workspace was left", () => {
    left({ dev: "/w/dev/wiki?c=c_1&rpane=activity" });
    expect(workspaceCardHref("dev", null)).toBe("/w/dev/wiki?c=c_1&rpane=activity");
  });

  it("opens the bare workspace when it was never visited", () => {
    expect(workspaceCardHref("dev", null)).toBe("/w/dev");
  });

  it("puts the open conversation on the tab where the workspace was left", () => {
    left({ dev: "/w/dev/wiki?c=c_1&foo=1" });
    const href = workspaceCardHref("dev", "c_9");
    expect(href.startsWith("/w/dev/wiki?")).toBe(true);
    const params = new URLSearchParams(href.slice(href.indexOf("?")));
    expect(params.get("c")).toBe("c_9");
    expect(params.get("foo")).toBe("1");
  });

  it("falls back to the bare workspace with the conversation when never visited", () => {
    expect(workspaceCardHref("dev", "c_9")).toBe("/w/dev?c=c_9");
  });
});
