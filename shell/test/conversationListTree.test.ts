// @vitest-environment jsdom
// The conversation list's tree (ui/dock/Dock.tsx ConversationList): a started conversation nests
// under its parent, the fold button hides every level below it (aria-expanded, a count of all of
// them), is no tab stop, a folded row leaves the selection, and screen readers get who started it.

import type { Conversation } from "@bindings/Conversation";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { foldedConversations, unfoldConversations } from "../src/state/conversationTree";

const { ConversationList } = await import("../src/ui/dock/Dock");

const make = (id: string, parent?: string): Conversation => ({
  id, workspace: "w", title: `T-${id}`, tags: [], state: "your-turn", agent: "assistant", provider: "demo", model: "demo",
  effort: null, approvalMode: "ask", modelChosen: false, effortChosen: false, costMicros: 0, messageCount: 1, createdAt: 0, updatedAt: 0,
  ...(parent === undefined ? {} : { preparedBy: { conversation: parent, agent: "assistant", sharedFolder: false, started: true } }),
}) as unknown as Conversation;

let dispose: (() => void) | undefined;
beforeAll(() => {
  Object.defineProperty(Element.prototype, "scrollIntoView", { configurable: true, value: () => undefined });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  unfoldConversations([...foldedConversations()]);
});

function mount() {
  const rows = [make("a"), make("b", "a"), make("c", "b"), make("d")];
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(ConversationList, {
    list: { status: "ready", error: null, groups: [{ slug: "w", name: "W", rows }] },
    frame: "w",
    label: "Conversations",
    workspaceName: "W",
    onNew: () => undefined,
  }), host);
  const shown = () => [...host.querySelectorAll<HTMLElement>("[role=option]")].map((el) => el.dataset.key);
  const row = (id: string) => {
    const el = host.querySelector<HTMLElement>(`[role=option][data-key="${id}"]`);
    if (!el) throw new Error(`no row ${id}`);
    return el;
  };
  const fold = (id: string) => row(id).querySelector<HTMLButtonElement>('[data-action="toggle-children"]');
  return { host, shown, row, fold };
}

const settle = () => new Promise((r) => setTimeout(r, 0));

describe("the conversation list's tree", () => {
  it("nests the started conversations and folds every level below a parent", async () => {
    const { shown, fold } = mount();
    expect(shown()).toEqual(["a", "b", "c", "d"]);
    const button = fold("a");
    expect(button?.getAttribute("aria-expanded")).toBe("true");
    expect(button?.tabIndex).toBe(-1);
    button?.click();
    await settle();
    expect(shown()).toEqual(["a", "d"]);
    expect(fold("a")?.getAttribute("aria-expanded")).toBe("false");
    // Two levels hide below a, not one.
    expect(fold("a")?.getAttribute("aria-label") ?? fold("a")?.textContent).toContain("Show 2 nested conversations");
    fold("a")?.click();
    await settle();
    expect(shown()).toEqual(["a", "b", "c", "d"]);
  });

  it("gives every row the chevron's gutter and indents each level one step further", () => {
    const { row } = mount();
    for (const id of ["a", "b", "c", "d"]) {
      const content = row(id).querySelector<HTMLElement>("[data-conversation]");
      // The gutter comes first on every row, a parent's and a childless one's alike, so their faces line up.
      expect(content?.firstElementChild?.getAttribute("data-part")).toBe("tree-gutter");
    }
    expect(row("a").querySelector('[data-part="tree-gutter"] [data-action="toggle-children"]')).not.toBeNull();
    expect(row("d").querySelector('[data-part="tree-gutter"]')?.childElementCount).toBe(0);
    const indent = (id: string) => parseFloat(row(id).querySelector<HTMLElement>("[data-conversation]")?.style.marginInlineStart || "0");
    expect(indent("a")).toBe(0);
    expect(indent("d")).toBe(0);
    expect(indent("b")).toBeGreaterThan(0);
    expect(indent("c")).toBeCloseTo(indent("b") * 2);
  });

  it("tells screen readers who started a row and what it is nested under", () => {
    const { row } = mount();
    const hint = row("b").querySelector('[data-part="conversation-origin"]');
    expect(hint?.className).toContain("sr-only");
    expect(hint?.textContent).toContain("Started by");
    expect(hint?.textContent).toContain("nested under T-a");
    expect(row("a").querySelector('[data-part="conversation-origin"]')).toBeNull();
  });

  it("takes a row a fold hides out of the selection", async () => {
    const { row, fold } = mount();
    row("b").dispatchEvent(new MouseEvent("click", { bubbles: true }));
    await settle();
    expect(row("b").getAttribute("aria-selected")).toBe("true");
    fold("a")?.click();
    await settle();
    fold("a")?.click();
    await settle();
    expect(row("b").getAttribute("aria-selected")).toBe("false");
  });

  it("folds and unfolds a parent with ArrowLeft and ArrowRight, ArrowLeft on a child going to its parent", async () => {
    const { shown, row } = mount();
    const press = (el: Element, key: string) => { el.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true })); };
    row("b").focus();
    press(row("b"), "ArrowLeft");
    await settle();
    expect(shown()).toEqual(["a", "b", "d"]);
    // A folded row with a parent: ArrowLeft goes up to the parent.
    press(row("b"), "ArrowLeft");
    await settle();
    expect(document.activeElement).toBe(row("a"));
    row("b").focus();
    press(row("b"), "ArrowRight");
    await settle();
    expect(shown()).toEqual(["a", "b", "c", "d"]);
    row("c").focus();
    press(row("c"), "ArrowLeft");
    await settle();
    expect(document.activeElement).toBe(row("b"));
  });
});
