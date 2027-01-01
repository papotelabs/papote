// @vitest-environment jsdom
// Secret conversations leave nothing in the shell's storage (state/secretConversation.ts): no draft,
// no place with `?c=<id>`, no id in the own order, no Recent entry of the search, and the search
// itself never lists one. The same stores keep what belongs to an ordinary conversation.

import type { Conversation } from "@bindings/Conversation";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Hit } from "../src/keys/searchHits";

class MemoryStorage implements Storage {
  private items = new Map<string, string>();
  get length() { return this.items.size; }
  clear() { this.items.clear(); }
  getItem(key: string) { return this.items.get(key) ?? null; }
  key(i: number) { return [...this.items.keys()][i] ?? null; }
  removeItem(key: string) { this.items.delete(key); }
  setItem(key: string, value: string) { this.items.set(key, value); }
  dump() { return JSON.stringify([...this.items]); }
}

let store: MemoryStorage;
beforeEach(() => {
  store = new MemoryStorage();
  vi.stubGlobal("localStorage", store);
});
afterEach(() => { vi.unstubAllGlobals(); });

const { isSecret, isSecretId, markSecret, setSecretLookup, addressWithoutSecret, withoutSecret } = await import("../src/state/secretConversation");
const { flushDrafts, draftOf, setDraft } = await import("../src/state/drafts");
const { LAST_PLACE_KEY, WORKSPACE_PLACES_KEY, rememberPlace } = await import("../src/state/placeMemory");
const { ORDER_KEY, moveConversations } = await import("../src/state/conversationOrder");
const { entryOf } = await import("../src/state/searchRecent");
const { heldConversations } = await import("../src/state/paletteNameHits");

const conversation = (id: string, secret?: boolean): Conversation => ({ id, title: `T-${id}`, ...(secret ? { secret } : {}) }) as unknown as Conversation;

describe("knowing a conversation is secret", () => {
  it("reads the header, an id marked at creation, and the lists' lookup", () => {
    expect(isSecret(conversation("a", true))).toBe(true);
    expect(isSecret(conversation("a"))).toBe(false);
    expect(isSecret(undefined)).toBe(false);
    expect(isSecretId("c_unknown")).toBe(false);
    markSecret("c_marked");
    expect(isSecretId("c_marked")).toBe(true);
    setSecretLookup((id) => id === "c_listed");
    expect(isSecretId("c_listed")).toBe(true);
    setSecretLookup(() => false);
    expect(withoutSecret([conversation("a", true), conversation("b")]).map((c) => c.id)).toEqual(["b"]);
  });
});

describe("what is kept in storage", () => {
  it("keeps a secret conversation's draft in memory only", () => {
    markSecret("c_sd");
    setDraft("c_sd", "my salary is");
    setDraft("c_plain", "a draft");
    flushDrafts();
    expect(draftOf("c_sd")).toBe("my salary is");
    expect(store.dump()).not.toContain("c_sd");
    expect(store.dump()).not.toContain("salary");
    expect(store.dump()).toContain("c_plain");
  });

  it("remembers a place without the secret conversation it opened", () => {
    markSecret("c_sp");
    rememberPlace("/w/dev/files?c=c_sp#m_1");
    expect(store.getItem(LAST_PLACE_KEY)).toBe("/w/dev/files");
    expect(store.getItem(WORKSPACE_PLACES_KEY)).not.toContain("c_sp");
    rememberPlace("/w/dev/files?c=c_open");
    expect(store.getItem(LAST_PLACE_KEY)).toBe("/w/dev/files?c=c_open");
    expect(addressWithoutSecret("/w/dev/files?tab=1&c=c_sp")).toBe("/w/dev/files?tab=1");
    expect(addressWithoutSecret("/w/dev/files")).toBe("/w/dev/files");
  });

  it("leaves a secret conversation's id out of the stored own order", () => {
    markSecret("c_so");
    const rows = ["a", "c_so", "b"].map((id) => conversation(id));
    moveConversations([{ slug: null, name: "Outside", rows }] as never, ["b"], { group: 0, index: 0, before: "a" });
    const stored = store.getItem(ORDER_KEY) ?? "";
    expect(stored).toContain("\"a\"");
    expect(stored).not.toContain("c_so");
  });

  it("notes no Recent entry for a secret conversation's row", () => {
    markSecret("c_sr");
    const hit = (id: string) => ({ kind: "conversations", key: id, title: `T-${id}`, detail: null, icon: null, ref: { type: "conversation", id, workspace: null } }) as unknown as Hit;
    expect(entryOf(hit("c_sr"), 1)).toBeNull();
    expect(entryOf(hit("c_plain"), 1)?.key).toBe("c_plain");
  });
});

describe("the search", () => {
  it("holds no secret conversation among the titles it finds", () => {
    const topic = { status: "ready", error: null, errorCode: null, data: { conversations: { s: conversation("s", true), p: conversation("p") } } };
    const held = heldConversations(topic as never, null);
    expect(Object.keys(held ?? {})).toEqual(["p"]);
  });
});
