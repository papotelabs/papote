// The `finish` card's view (views/finishCard.ts) against a stand-in shell, on the edges: data that is
// not a card or is half one, action ids that would smuggle a route, a conversation id that would add
// query keys, the button tones, an unknown locale, and environment changes that must not redraw.

import { describe, expect, it, vi } from "vitest";
import { FakeShell } from "./fakeShell.ts";

// The module starts its view when imported: a shell must be in place first.
new FakeShell().install();
const { asCardData, endRoute } = await import("../views/finishCard.ts");

const SLOT = "shell.card";

function initMessage(data: unknown, locale = "en", size = "regular") {
  return { t: "init", api: 1, slot: SLOT, context: { id: "c_1", kind: "finish", data }, theme: { mode: "light", tokens: {} }, locale, size };
}

async function start(data: unknown, locale = "en"): Promise<FakeShell> {
  const shell = new FakeShell();
  shell.install();
  vi.resetModules();
  await import("../views/finishCard.ts");
  shell.post(initMessage(data, locale));
  await shell.settle();
  expect(shell.refused).toEqual([]);
  return shell;
}

const action = (id: string, extra: Record<string, unknown> = {}) => ({ id, title: `Do ${id}`, icon: "git-merge", danger: false, ...extra });
const card = (extra: Record<string, unknown> = {}) => ({ conversation: "c_42", branch: "papote/x", details: "**2** commits", actions: [action("merge")], ...extra });

describe("asCardData", () => {
  it("refuses what is not an object, and an object missing any field", () => {
    for (const value of [null, undefined, "card", 7, true, [card()]]) expect(asCardData(value)).toBeNull();
    for (const field of ["conversation", "branch", "details", "actions"]) {
      const rest: Record<string, unknown> = card();
      delete rest[field];
      expect(asCardData(rest), field).toBeNull();
    }
  });

  it("refuses an empty conversation and fields of the wrong type", () => {
    expect(asCardData(card({ conversation: "" }))).toBeNull();
    expect(asCardData(card({ conversation: 42 }))).toBeNull();
    expect(asCardData(card({ branch: null }))).toBeNull();
    expect(asCardData(card({ details: ["x"] }))).toBeNull();
    expect(asCardData(card({ actions: { 0: action("merge") } }))).toBeNull();
  });

  it("refuses a card whose actions are all unreadable, or that has none", () => {
    expect(asCardData(card({ actions: [] }))).toBeNull();
    expect(asCardData(card({ actions: [null, 1, "merge", { id: "merge" }, { title: "Merge" }] }))).toBeNull();
  });

  it("drops action ids that are not a plain lower-case word, keeping the rest", () => {
    const bad = ["", "Merge", "1merge", "-merge", "merge now", "../merge", "merge&c=other", "merge?x", "a".repeat(33), "mérge", "merge\n"];
    const parsed = asCardData(card({ actions: [...bad.map((id) => action(id)), action("discard"), action("a".repeat(32))] }));
    expect(parsed?.actions.map((a) => a.id)).toEqual(["discard", "a".repeat(32)]);
  });

  it("reads a missing or odd icon as none, and only `true` as danger", () => {
    const parsed = asCardData(card({ actions: [
      { id: "a", title: "A" },
      { id: "b", title: "B", icon: 3, danger: "true" },
      { id: "c", title: "C", icon: "trash", danger: 1 },
      { id: "d", title: "D", danger: true },
    ] }));
    expect(parsed?.actions).toEqual([
      { id: "a", title: "A", icon: "", danger: false },
      { id: "b", title: "B", icon: "", danger: false },
      { id: "c", title: "C", icon: "trash", danger: false },
      { id: "d", title: "D", icon: "", danger: true },
    ]);
  });

  it("keeps an empty title and empty details as given", () => {
    const parsed = asCardData(card({ details: "", actions: [action("merge", { title: "" })] }));
    expect(parsed?.details).toBe("");
    expect(parsed?.actions[0]?.title).toBe("");
  });
});

describe("endRoute", () => {
  it("encodes a conversation id that would add or override query keys", () => {
    const route = endRoute("c_1&end=discard#x y", "merge");
    expect(route.startsWith("papote:?")).toBe(true);
    const query = new URLSearchParams(route.slice("papote:?".length));
    expect([...query.keys()]).toEqual(["c", "end"]);
    expect(query.get("c")).toBe("c_1&end=discard#x y");
    expect(query.get("end")).toBe("merge");
  });

  it("keeps an empty conversation and unicode as values", () => {
    const query = new URLSearchParams(endRoute("", "push").slice("papote:?".length));
    expect(query.get("c")).toBe("");
    expect(new URLSearchParams(endRoute("c_é✓", "push").slice("papote:?".length)).get("c")).toBe("c_é✓");
  });
});

describe("the finish card", () => {
  it("says it cannot be read for data that is not a card, with no button", async () => {
    for (const data of [null, "x", card({ actions: [action("Bad Id")] })]) {
      const shell = await start(data);
      expect(shell.text()).toContain("This card cannot be read");
      expect(shell.all("ui-button")).toHaveLength(0);
    }
  });

  it("makes the first action primary unless it is dangerous, the rest neutral, a danger one danger", async () => {
    const shell = await start(card({ actions: [action("discard", { danger: true }), action("merge"), action("push", { icon: "" })] }));
    expect(shell.all("ui-button").map((b) => b.props.tone)).toEqual(["danger", "neutral", "neutral"]);
    expect(shell.byText("ui-button", "Do push").props.icon ?? "").toBe("");
    const safe = await start(card({ actions: [action("merge"), action("discard", { danger: true })] }));
    expect(safe.all("ui-button").map((b) => b.props.tone)).toEqual(["primary", "danger"]);
  });

  it("navigates to the end dialog of the pressed action, never another", async () => {
    const shell = await start(card({ conversation: "c_9&end=discard", actions: [action("merge"), action("discard", { danger: true })] }));
    shell.event(shell.byText("ui-button", "Do merge"), "press");
    await shell.settle();
    const sent = shell.sent("navigate");
    expect(sent).toHaveLength(1);
    const route = String(sent[0]?.route);
    expect(route).toBe(endRoute("c_9&end=discard", "merge"));
    expect(new URLSearchParams(route.slice("papote:?".length)).getAll("end")).toEqual(["merge"]);
  });

  it("falls back to English for a locale it has no words for", async () => {
    const shell = await start(card(), "xx-YY");
    expect(shell.text()).toContain("How should this worktree end?");
  });

  it("draws again on a locale change, and not on a size change", async () => {
    const shell = await start(card());
    const drawn = shell.records.length;
    shell.post(initMessage(card(), "en", "wide"));
    await shell.settle();
    expect(shell.records.length).toBe(drawn);
    shell.post(initMessage(card(), "fr"));
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.records.length).toBeGreaterThan(drawn);
    // The old card is replaced, never drawn beside the new one.
    expect(shell.nodes.get("~")?.children).toHaveLength(1);
    const live = new Set([...shell.walk("~")]);
    expect(shell.all("ui-button").filter((b) => live.has(b))).toHaveLength(1);
    expect(shell.sent("navigate")).toHaveLength(0);
  });

  it("keeps the details' Markdown as text for the shell to render, never as nodes", async () => {
    const details = "<img src=x onerror=alert(1)> [link](javascript:alert(1))";
    const shell = await start(card({ details }));
    expect(shell.one("ui-markdown").props.text).toBe(details);
    expect(shell.all("img")).toHaveLength(0);
  });
});
