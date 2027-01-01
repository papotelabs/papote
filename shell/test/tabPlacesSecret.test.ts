// @vitest-environment jsdom
// A tab's place that names a conversation whose status no list tells yet (state/tabPlaces.ts): kept
// for the session only, the stored place left as it was; stored once the conversation is known
// not secret; a known secret one forgets the stored place.

import { afterEach, describe, expect, it } from "vitest";
import { setSecretLookup } from "../src/state/secretConversation";
import { rememberTabPlace, tabPlaceHref } from "../src/state/tabPlaces";

/** Whether any stored key or value holds `text`. */
function storedHolds(text: string): boolean {
  for (let i = 0; i < localStorage.length; i++) {
    const key = localStorage.key(i) ?? "";
    if (key.includes(text) || (localStorage.getItem(key) ?? "").includes(text)) return true;
  }
  return false;
}

/** Lists that hold `known` (with its secret flag) and no other header. */
function listsHold(known: Record<string, boolean>): void {
  setSecretLookup((id) => (Object.hasOwn(known, id) ? known[id] : undefined));
}

afterEach(() => {
  setSecretLookup(() => false);
});

describe("tab places and conversations whose status comes later", () => {
  it("writes nothing of a conversation no list holds, keeping the older stored place", () => {
    listsHold({});
    rememberTabPlace("dev", "claude", ["older"], {});
    rememberTabPlace("dev", "claude", ["chat", "c_pending1"], {});
    expect(tabPlaceHref("dev", "claude", null)).toBe("/w/dev/claude/chat/c_pending1");
    expect(storedHolds("c_pending1")).toBe(false);
    expect(storedHolds("older")).toBe(true);
  });

  it("stores it once the conversation is known not secret", () => {
    listsHold({});
    rememberTabPlace("dev", "claude", ["chat", "c_pending2"], {});
    expect(storedHolds("c_pending2")).toBe(false);
    listsHold({ c_pending2: false });
    rememberTabPlace("dev", "claude", ["chat", "c_pending2"], {});
    expect(storedHolds("c_pending2")).toBe(true);
  });

  it("forgets the stored place when the conversation is known secret", () => {
    listsHold({ c_secret7: true });
    rememberTabPlace("dev", "claude", ["older"], {});
    rememberTabPlace("dev", "claude", ["chat", "c_secret7"], {});
    expect(storedHolds("c_secret7")).toBe(false);
    expect(storedHolds("older")).toBe(false);
  });
});
