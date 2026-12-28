// @vitest-environment jsdom
// The conversations list's stable groups (state/stableGroups.ts): one object per group key, kept
// across the source's recomputes, so a conversation's update does not rebuild the list's rows.

import type { Conversation } from "@bindings/Conversation";
import { createComponent, createRoot, createSignal } from "solid-js";
import { createStore, reconcile } from "solid-js/store";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import type { ConversationGroup } from "../src/state/conversationGroups";
import { createStableGroups } from "../src/state/stableGroups";

const { ConversationList } = await import("../src/ui/dock/Dock");

const make = (id: string, workspace: string | null, extra: Partial<Conversation> = {}): Conversation => ({
  id, workspace, title: `T-${id}`, tags: [], state: "your-turn", agent: "assistant", provider: "demo", model: "demo",
  effort: null, approvalMode: "ask", modelChosen: false, effortChosen: false, costMicros: 0, messageCount: 1, createdAt: 0, updatedAt: 0,
  ...extra,
}) as unknown as Conversation;

describe("createStableGroups", () => {
  it("keeps one object per slug, follows the source and forgets a removed group", () => {
    createRoot((dispose) => {
      const a = make("a", "x");
      const b = make("b", "y");
      const [source, setSource] = createSignal<ConversationGroup[]>([
        { slug: "x", name: "X", rows: [a] },
        { slug: "y", name: "Y", rows: [b] },
      ]);
      const stable = createStableGroups(source);
      const [x, y] = stable();
      expect(x?.slug).toBe("x");
      const a2 = make("a2", "x");
      setSource([{ slug: "y", name: "Y2", rows: [b] }, { slug: "x", name: "X", rows: [a, a2] }]);
      expect(stable().map((g) => g.slug)).toEqual(["y", "x"]);
      expect(stable()[0]).toBe(y);
      expect(stable()[1]).toBe(x);
      expect(y?.name).toBe("Y2");
      expect(x?.rows).toEqual([a, a2]);
      // Nothing changed in the order: the same array.
      const before = stable();
      setSource([{ slug: "y", name: "Y2", rows: [b] }, { slug: "x", name: "X", rows: [a, a2] }]);
      expect(stable()).toBe(before);
      setSource([{ slug: "y", name: "Y2", rows: [b] }]);
      expect(stable()).toEqual([y]);
      setSource([{ slug: "x", name: "X", rows: [a] }, { slug: "y", name: "Y2", rows: [b] }]);
      expect(stable()[0]).not.toBe(x);
      expect(stable()[1]).toBe(y);
      dispose();
    });
  });
});

let dispose: (() => void) | undefined;
beforeAll(() => {
  Object.defineProperty(Element.prototype, "scrollIntoView", { configurable: true, value: () => undefined });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

describe("ConversationList on Home", () => {
  it("keeps its rows when a conversation updates, and its group count follows", async () => {
    const a = make("a", "x");
    const b = make("b", "x");
    const c = make("c", "y");
    const [state, setState] = createStore<{ rows: Conversation[] }>({ rows: [a, b, c] });
    // As the app's source does: new group objects at every change, the same conversation objects.
    const rowsOf = (slug: string) => state.rows.filter((r) => r.workspace === slug).sort((p, q) => q.updatedAt - p.updatedAt);
    const groups = (): ConversationGroup[] => [
      { slug: "x", name: "X", rows: rowsOf("x") },
      { slug: "y", name: "Y", rows: rowsOf("y") },
    ];
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(ConversationList, {
      list: { status: "ready", get error() { return null; }, get groups() { return groups(); } },
      frame: null,
      label: "Conversations",
      workspaceName: null,
      onNew: () => undefined,
    }), host);
    const rowEls = () => [...host.querySelectorAll<HTMLElement>("[role=row][data-key]")];
    const labels = () => [...host.querySelectorAll<HTMLElement>(".ui-select-group-label")].map((el) => el.textContent);
    const before = rowEls();
    const groupBefore = host.querySelector('[role="rowgroup"]');
    expect(groupBefore).not.toBeNull();
    expect(before.map((el) => el.dataset.key)).toEqual(["a", "b", "c"]);
    expect(labels()[0]).toContain("· 2");

    // Only `b` changes: the store keeps the objects of `a` and `c`.
    setState("rows", reconcile([a, make("b", "x", { updatedAt: 5, costMicros: 7 }), c], { key: "id", merge: true }));
    await Promise.resolve();
    const after = rowEls();
    expect(after.length).toBe(3);
    // The list may reorder (b is now the most recent): compare each row's node by its key.
    for (const el of after) expect(el).toBe(before.find((o) => o.dataset.key === el.dataset.key));
    expect(host.querySelector('[role="rowgroup"]')).toBe(groupBefore);

    // A row added to the first group: its label counts it, the rows already there stay.
    setState("rows", (rows) => [...rows, make("d", "x", { updatedAt: 9 })]);
    await Promise.resolve();
    expect(labels()[0]).toContain("· 3");
    expect(rowEls().map((el) => el.dataset.key).sort()).toEqual(["a", "b", "c", "d"]);
    expect(host.querySelector('[role="rowgroup"]')).toBe(groupBefore);
    for (const el of before) expect(el.isConnected).toBe(true);
  });
});
