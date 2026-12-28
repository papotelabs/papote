// Unsent drafts and prepared notes across the servers the desktop app is set to (state/
// serverStorage.ts, drafts.ts, preparedNotes.ts): the app has one localStorage, and each server's
// list of conversations prunes its own drafts only. Each "page" below is a fresh load of the
// modules, as the app's restart between two servers is; the storage is the one they share.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

/** Where the page's server is, as api/launch.ts and state/remoteServer.ts would say. */
const place = vi.hoisted(() => ({ address: null as string | null, remote: false, browser: false }));
vi.mock("../src/api/launch", () => ({ isBrowserMode: () => place.browser, launchAddress: () => place.address }));
vi.mock("../src/state/remoteServer", () => ({ serverIsRemote: () => place.remote }));

class MemoryStorage implements Storage {
  private readonly items = new Map<string, string>();
  get length() { return this.items.size; }
  clear() { this.items.clear(); }
  getItem(key: string) { return this.items.get(key) ?? null; }
  key(i: number) { return [...this.items.keys()][i] ?? null; }
  removeItem(key: string) { this.items.delete(key); }
  setItem(key: string, value: string) { this.items.set(key, value); }
  keys() { return [...this.items.keys()].sort(); }
}

const LOCAL = { address: "127.0.0.1:7420", remote: false, browser: false };
const REMOTE = { address: "papote.example.com:8443", remote: true, browser: false };
const OTHER_REMOTE = { address: "papote.example.com", remote: true, browser: false };
const NOTE = [{ field: "model" as const, value: "opus" }];

let store: MemoryStorage;
beforeEach(() => {
  store = new MemoryStorage();
  vi.stubGlobal("localStorage", store);
});
afterEach(() => {
  vi.unstubAllGlobals();
  Object.assign(place, { address: null, remote: false, browser: false });
});

/** A page loaded while the app is set to `server`: fresh modules, nothing in memory. */
async function page(server: typeof place) {
  Object.assign(place, server);
  vi.resetModules();
  const drafts = await import("../src/state/drafts");
  const notes = await import("../src/state/preparedNotes");
  const { serverKeyPrefix } = await import("../src/state/serverStorage");
  /** The first `conversations` snapshot of the page, as state/client.ts runs it. */
  const prune = (listed: readonly string[]): void => {
    drafts.pruneDrafts((id) => listed.includes(id));
    notes.pruneNotes((id) => listed.includes(id));
  };
  /** Types a draft and lets it reach the storage, and leaves a note. */
  const type = (conversation: string, text: string): void => {
    drafts.setDraft(conversation, text);
    drafts.flushDrafts();
    notes.setNote(conversation, NOTE);
  };
  return { drafts, notes, prune, type, serverKeyPrefix };
}

describe("the storage keys of a server", () => {
  it("are the ones they always were for this machine's own server, before and after its launch", async () => {
    const before = await page({ address: null, remote: false, browser: false });
    expect(before.serverKeyPrefix("draft")).toBe("papote.draft.");
    const local = await page(LOCAL);
    expect(local.serverKeyPrefix("draft")).toBe("papote.draft.");
    expect(local.serverKeyPrefix("prepared-note")).toBe("papote.prepared-note.");
    local.type("c_1", "hello");
    expect(store.keys()).toEqual(["papote.draft.c_1", "papote.prepared-note.c_1"]);
  });

  it("name the remote backend's address in the desktop app, so no server's prefix begins another's", async () => {
    const remote = await page(REMOTE);
    expect(remote.serverKeyPrefix("draft")).toBe("papote.@papote.example.com:8443/draft.");
    const other = await page(OTHER_REMOTE);
    expect(other.serverKeyPrefix("draft")).toBe("papote.@papote.example.com/draft.");
    expect("papote.@papote.example.com:8443/draft.c_1".startsWith(other.serverKeyPrefix("draft"))).toBe(false);
    expect(remote.serverKeyPrefix("draft").startsWith("papote.draft.")).toBe(false);
  });

  it("stay the plain ones in a browser tab, whose storage is its server's origin's already", async () => {
    const tab = await page({ address: "papote.example.com", remote: true, browser: true });
    expect(tab.serverKeyPrefix("draft")).toBe("papote.draft.");
  });
});

describe("drafts and notes when the app goes from one server to another", () => {
  it("keeps this machine's drafts and notes through a visit to a remote server, whose list holds none of them", async () => {
    const local = await page(LOCAL);
    local.type("c_local", "half a thought");
    const remote = await page(REMOTE);
    // The remote server's first snapshot: it lists its own conversations only.
    remote.prune(["c_remote"]);
    expect(store.getItem("papote.draft.c_local")).toBe("half a thought");
    expect(store.getItem("papote.prepared-note.c_local")).not.toBeNull();
    // Back on this machine's server: both are there, and its own pruning still keeps them.
    const back = await page(LOCAL);
    back.prune(["c_local"]);
    expect(back.drafts.draftOf("c_local")).toBe("half a thought");
    expect(back.notes.noteOf("c_local")).toEqual(NOTE);
  });

  it("keeps a remote server's drafts and notes through a visit to this machine's server, and to another remote one", async () => {
    const remote = await page(REMOTE);
    remote.type("c_remote", "typed on the server");
    const local = await page(LOCAL);
    local.prune(["c_local"]);
    const other = await page(OTHER_REMOTE);
    other.prune([]);
    const back = await page(REMOTE);
    back.prune(["c_remote"]);
    expect(back.drafts.draftOf("c_remote")).toBe("typed on the server");
    expect(back.notes.noteOf("c_remote")).toEqual(NOTE);
  });

  it("shows no server the draft of another's conversation", async () => {
    const local = await page(LOCAL);
    local.type("c_same", "local words");
    const remote = await page(REMOTE);
    expect(remote.drafts.draftOf("c_same")).toBe("");
    expect(remote.notes.noteOf("c_same")).toEqual([]);
    remote.type("c_same", "remote words");
    expect((await page(LOCAL)).drafts.draftOf("c_same")).toBe("local words");
    expect((await page(REMOTE)).drafts.draftOf("c_same")).toBe("remote words");
  });

  it("still prunes, on each server, the drafts and notes of its own conversations that are gone", async () => {
    const local = await page(LOCAL);
    local.type("c_kept", "a");
    local.type("c_gone", "b");
    const remote = await page(REMOTE);
    remote.type("c_kept", "c");
    remote.type("c_gone", "d");
    remote.prune(["c_kept"]);
    expect(store.keys()).toEqual([
      "papote.@papote.example.com:8443/draft.c_kept",
      "papote.@papote.example.com:8443/prepared-note.c_kept",
      "papote.draft.c_gone",
      "papote.draft.c_kept",
      "papote.prepared-note.c_gone",
      "papote.prepared-note.c_kept",
    ]);
    (await page(LOCAL)).prune(["c_kept"]);
    expect(store.keys()).toEqual([
      "papote.@papote.example.com:8443/draft.c_kept",
      "papote.@papote.example.com:8443/prepared-note.c_kept",
      "papote.draft.c_kept",
      "papote.prepared-note.c_kept",
    ]);
  });
});
