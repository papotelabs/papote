// The window's id for `pty.attach` (terminal/windowId.ts): a reload keeps it, a duplicated tab makes
// its own. The storage and the window are stubs, so the test needs neither a DOM nor the
// `sessionStorage` global that only some versions of Node have.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const KEY = "papote.terminal.window";
const FORM = /^[A-Za-z0-9_-]{1,64}$/;

class MemoryStorage {
  data = new Map<string, string>();
  getItem(k: string): string | null { return this.data.get(k) ?? null; }
  setItem(k: string, v: string): void { this.data.set(k, v); }
  removeItem(k: string): void { this.data.delete(k); }
  /** What a duplicated tab starts with: this storage as it is now. */
  copy(): MemoryStorage {
    const twin = new MemoryStorage();
    twin.data = new Map(this.data);
    return twin;
  }
}

type Storing = Pick<MemoryStorage, "getItem" | "setItem" | "removeItem">;

/** A tab: its storage, kept by a reload, and the page loaded in it. */
interface Tab<S extends Storing = MemoryStorage> {
  storage: S;
  page: EventTarget;
}

/** Loads the page in `storage`'s tab: a fresh module is a new page, with its own window. */
async function load<S extends Storing>(storage: S): Promise<Tab<S> & { id: () => string }> {
  const page = new EventTarget();
  vi.stubGlobal("sessionStorage", storage);
  vi.stubGlobal("window", page);
  vi.resetModules();
  const { windowId } = await import("../src/terminal/windowId");
  return { storage, page, id: windowId };
}

/** An event of `tab`'s page. A page sees its own tab's storage: here one global, set to it first. */
function tell(tab: Tab<Storing>, event: string, persisted?: boolean): void {
  vi.stubGlobal("sessionStorage", tab.storage);
  tab.page.dispatchEvent(Object.assign(new Event(event), persisted === undefined ? {} : { persisted }));
}
const leave = (tab: Tab<Storing>) => { tell(tab, "pagehide"); };
const reload = <S extends Storing>(tab: Tab<S>) => {
  leave(tab);
  return load(tab.storage);
};

describe("the window's id", () => {
  beforeEach(() => {
    // Whatever this Node has, the module reads the stubs: start from no global at all.
    vi.stubGlobal("sessionStorage", undefined);
  });
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("is made once and is the same for the page's life", async () => {
    const tab = await load(new MemoryStorage());
    const first = tab.id();
    expect(first).toMatch(FORM);
    expect(tab.id()).toBe(first);
  });

  it("is kept by a reload, and by the reload after", async () => {
    const first = await load(new MemoryStorage());
    const second = await reload(first);
    expect(second.id()).toBe(first.id());
    expect((await reload(second)).id()).toBe(first.id());
  });

  it("is in the storage only while no page lives, so a copy of a live tab's storage holds none", async () => {
    const tab = await load(new MemoryStorage());
    expect(tab.storage.getItem(KEY)).toBeNull();
    leave(tab);
    expect(tab.storage.getItem(KEY)).toBe(tab.id());
    await load(tab.storage);
    expect(tab.storage.getItem(KEY)).toBeNull();
  });

  it("is not shared with a duplicated tab, whose original keeps its own through a reload", async () => {
    const original = await reload(await load(new MemoryStorage()));
    const duplicate = await load(original.storage.copy());
    expect(duplicate.id()).toMatch(FORM);
    expect(duplicate.id()).not.toBe(original.id());
    expect((await reload(original)).id()).toBe(original.id());
    expect((await reload(duplicate)).id()).toBe(duplicate.id());
  });

  it("leaves the storage again when the page comes back from the page cache", async () => {
    const tab = await load(new MemoryStorage());
    leave(tab);
    tell(tab, "pageshow", true);
    expect(tab.storage.getItem(KEY)).toBeNull();
    expect((await load(tab.storage.copy())).id()).not.toBe(tab.id());
  });

  it("stays in the storage on a first show, which is no return from the page cache", async () => {
    const tab = await load(new MemoryStorage());
    leave(tab);
    tell(tab, "pageshow", false);
    expect(tab.storage.getItem(KEY)).toBe(tab.id());
  });

  it("replaces a stored value the server would refuse", async () => {
    const storage = new MemoryStorage();
    storage.setItem(KEY, "not valid!");
    const tab = await load(storage);
    expect(tab.id()).toMatch(FORM);
    expect(storage.getItem(KEY)).toBeNull();
  });

  it("still gives one id, the same for the page's life, when storage throws", async () => {
    const denied = () => { throw new Error("denied"); };
    const tab = await load({ getItem: denied, setItem: denied, removeItem: denied });
    const id = tab.id();
    expect(id).toMatch(FORM);
    expect(() => { leave(tab); }).not.toThrow();
    expect(() => { tell(tab, "pageshow", true); }).not.toThrow();
    expect(tab.id()).toBe(id);
  });

  it("gives an id where there is neither a window nor a storage", async () => {
    vi.unstubAllGlobals();
    vi.stubGlobal("sessionStorage", undefined);
    vi.resetModules();
    const { windowId } = await import("../src/terminal/windowId");
    expect(windowId()).toMatch(FORM);
    expect(windowId()).toBe(windowId());
  });
});
