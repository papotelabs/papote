// The Review's keys (views/reviewKeys.ts): the list's own (its cursor), and the commands of the
// whole review the manifest declares, one per key, each in the focus scope of the review.

import { describe, expect, it } from "vitest";
import manifest from "../plugin.json" with { type: "json" };
import { KEY_EVENTS, REVIEW_KEYS, keyAction } from "../views/reviewKeys.ts";

const plain = { ctrl: false, alt: false, meta: false };

describe("keyAction", () => {
  it.each([
    ["j", "down"],
    ["ArrowDown", "down"],
    ["k", "up"],
    ["ArrowUp", "up"],
  ])("maps %s to %s", (key, action) => {
    expect(keyAction(key, plain)).toBe(action);
  });

  it("gives null for the keys the commands take, Enter (the list's own activate) and a key with no action", () => {
    for (const key of ["v", "n", "/", "Enter", "x", "J", "", " "]) expect(keyAction(key, plain)).toBeNull();
  });

  it("gives null with Ctrl, Alt or ⌘ held", () => {
    for (const mods of [{ ctrl: true }, { alt: true }, { meta: true }]) expect(keyAction("j", { ...plain, ...mods })).toBeNull();
  });

  it("does not read a key off the object's prototype", () => {
    for (const key of ["toString", "constructor", "__proto__", "hasOwnProperty"]) expect(keyAction(key, plain)).toBeNull();
  });

  it("asks the shell for exactly the keys that have an action", () => {
    expect([...REVIEW_KEYS].sort()).toEqual(["ArrowDown", "ArrowUp", "j", "k"]);
  });
});

describe("the review's commands", () => {
  const commands = (manifest.contribute as unknown as Record<string, Record<string, unknown>[]>)["shell.command"] ?? [];

  it("declares one command per key, in the review's focus scope, sending the event the views hear", () => {
    const byEvent = Object.fromEntries(commands.map((c) => [c.event, c]));
    const keys = { viewed: "v", skip: "n", next: "j", previous: "k", filter: "/" };
    for (const [what, event] of Object.entries(KEY_EVENTS)) {
      expect(byEvent[event]).toMatchObject({ id: event, keys: [keys[what as keyof typeof keys]], scope: "git.review", group: "Review" });
    }
    // The pull request pill's command (`show-pr-changes`) has a handler, no key and no event.
    expect(commands.filter((c) => c.scope === "git.review")).toHaveLength(Object.keys(KEY_EVENTS).length);
  });
});
