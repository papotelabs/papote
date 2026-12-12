// What the shell keeps per workspace or per conversation in localStorage, pruned so it does not
// grow without end: the last place of each workspace (capped, a gone one forgotten), the per-
// workspace notification modes (deleted workspaces dropped on write), and the prepared-setup
// notes (empty ones not kept, a deleted conversation's pruned).

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { withWorkspaceMode } from "../src/state/notificationPrefs";
import { MAX_WORKSPACE_PLACES, WORKSPACE_PLACES_KEY, forgetWorkspacePlace, lastWorkspacePlace, rememberPlace } from "../src/state/placeMemory";
import { dropNote, noteOf, pruneNotes, setNote } from "../src/state/preparedNotes";

class MemoryStorage implements Storage {
  private items = new Map<string, string>();
  get length() { return this.items.size; }
  clear() { this.items.clear(); }
  getItem(key: string) { return this.items.get(key) ?? null; }
  key(i: number) { return [...this.items.keys()][i] ?? null; }
  removeItem(key: string) { this.items.delete(key); }
  setItem(key: string, value: string) { this.items.set(key, value); }
}

let store: MemoryStorage;
beforeEach(() => {
  store = new MemoryStorage();
  vi.stubGlobal("localStorage", store);
});
afterEach(() => { vi.unstubAllGlobals(); });

const places = () => JSON.parse(store.getItem(WORKSPACE_PLACES_KEY) ?? "{}") as Record<string, string>;

describe("workspace places", () => {
  it("keeps the most recently left workspaces only, up to the cap", () => {
    for (let i = 0; i <= MAX_WORKSPACE_PLACES; i += 1) rememberPlace(`/w/ws${i}/files`);
    expect(Object.keys(places())).toHaveLength(MAX_WORKSPACE_PLACES);
    expect(lastWorkspacePlace("ws0")).toBeNull();
    expect(lastWorkspacePlace(`ws${MAX_WORKSPACE_PLACES}`)).toBe(`/w/ws${MAX_WORKSPACE_PLACES}/files`);
    // Left again, ws1 becomes the most recent and outlives ws2.
    rememberPlace("/w/ws1/wiki");
    rememberPlace("/w/new/files");
    expect(lastWorkspacePlace("ws1")).toBe("/w/ws1/wiki");
    expect(lastWorkspacePlace("ws2")).toBeNull();
  });

  it("forgets a gone workspace's place", () => {
    rememberPlace("/w/dev/files");
    rememberPlace("/w/old/wiki");
    forgetWorkspacePlace("old");
    expect(places()).toEqual({ dev: "/w/dev/files" });
  });
});

describe("per-workspace notification modes", () => {
  it("drops the default and the workspaces no longer listed when one is set", () => {
    const listed = (s: string) => s !== "deleted";
    expect(withWorkspaceMode({ deleted: "needs-me", dev: "bell-only" }, "mkt", "needs-me", listed)).toEqual({ dev: "bell-only", mkt: "needs-me" });
    expect(withWorkspaceMode({ dev: "bell-only" }, "dev", "everything", listed)).toEqual({});
  });
});

describe("prepared-setup notes", () => {
  const note = [{ field: "model" as const, value: "opus" }];

  it("keeps nothing in storage for a conversation without a note, nor once dropped", () => {
    expect(noteOf("c_none")).toEqual([]);
    setNote("c_1", note);
    expect(noteOf("c_1")).toEqual(note);
    dropNote("c_1");
    expect(noteOf("c_1")).toEqual([]);
    expect(store).toHaveLength(0);
  });

  it("prunes the notes of conversations no longer listed, stored or in memory", () => {
    setNote("c_kept", note);
    setNote("c_gone", note);
    store.setItem("papote.prepared-note.c_stored", JSON.stringify(note));
    pruneNotes((id) => id === "c_kept");
    expect(store.getItem("papote.prepared-note.c_kept")).not.toBeNull();
    expect(store.getItem("papote.prepared-note.c_gone")).toBeNull();
    expect(store.getItem("papote.prepared-note.c_stored")).toBeNull();
    expect(noteOf("c_gone")).toEqual([]);
    expect(noteOf("c_kept")).toEqual(note);
  });
});
