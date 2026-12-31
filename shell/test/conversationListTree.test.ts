// @vitest-environment jsdom
// The conversation list's tree (ui/dock/Dock.tsx ConversationList): a started conversation nests
// under its parent behind guide lines, with no gutter before a top-level row's face; the fold pill
// after a parent's title hides every level below it (aria-expanded, a count of all of them), is a
// tab stop only on the focused row, a folded row leaves the selection, and screen readers get who
// started it.

import type { Conversation } from "@bindings/Conversation";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { foldText } from "../src/state/conversationListStrings";
import { foldedConversations, unfoldConversations } from "../src/state/conversationTree";

const { ConversationList } = await import("../src/ui/dock/Dock");

const make = (id: string, parent?: string, state: Conversation["state"] = "your-turn"): Conversation => ({
  id, workspace: "w", title: `T-${id}`, tags: [], state, agent: "assistant", provider: "demo", model: "demo",
  effort: null, approvalMode: "ask", modelChosen: false, effortChosen: false, costMicros: 0, messageCount: 1, createdAt: 0, updatedAt: 0,
  ...(parent === undefined ? {} : { preparedBy: { conversation: parent, agent: "assistant", sharedFolder: false, started: true } }),
});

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

function mount(rows = [make("a"), make("b", "a"), make("c", "b"), make("d")]) {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(ConversationList, {
    list: { status: "ready", error: null, groups: [{ slug: "w", name: "W", rows }] },
    frame: "w",
    label: "Conversations",
    workspaceName: "W",
    onNew: () => undefined,
  }), host);
  const shown = () => [...host.querySelectorAll<HTMLElement>("[role=row][data-key]")].map((el) => el.dataset.key);
  const row = (id: string) => {
    const el = host.querySelector<HTMLElement>(`[role=row][data-key="${id}"]`);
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
    expect(button?.tagName).toBe("BUTTON");
    expect(button?.getAttribute("aria-expanded")).toBe("true");
    // Two levels hide below a, not one: the pill counts them, and its name says what a press does.
    expect(button?.getAttribute("aria-label")).toBe("Hide 2 sub-conversations");
    expect(button?.textContent).toBe("▾2");
    button?.click();
    await settle();
    expect(shown()).toEqual(["a", "d"]);
    expect(fold("a")?.getAttribute("aria-expanded")).toBe("false");
    expect(fold("a")?.getAttribute("aria-label")).toBe("Show 2 sub-conversations");
    expect(fold("a")?.textContent).toBe("▸2");
    fold("a")?.click();
    await settle();
    expect(shown()).toEqual(["a", "b", "c", "d"]);
    expect(fold("b")?.getAttribute("aria-label")).toBe("Hide 1 sub-conversation");
  });

  it("is a treegrid: rows of one cell, with their level and whether their children show", async () => {
    const { host, row, fold } = mount();
    const grid = host.querySelector<HTMLElement>("#cv-rows");
    expect(grid?.getAttribute("role")).toBe("treegrid");
    expect(grid?.getAttribute("aria-multiselectable")).toBe("true");
    expect(host.querySelector("[role=option], [role=listbox]")).toBeNull();
    expect(["a", "b", "c", "d"].map((id) => row(id).getAttribute("aria-level"))).toEqual(["1", "2", "3", "1"]);
    expect(row("a").getAttribute("aria-expanded")).toBe("true");
    expect(row("d").hasAttribute("aria-expanded")).toBe(false);
    const cells = row("a").querySelectorAll(":scope > [role=gridcell]");
    expect(cells).toHaveLength(1);
    expect(cells[0]?.contains(fold("a") ?? null)).toBe(true);
    fold("a")?.click();
    await settle();
    expect(row("a").getAttribute("aria-expanded")).toBe("false");
  });

  it("words the toggle by what it does and how many rows it holds, and how many of those need an answer", () => {
    expect(foldText(6, false)).toBe("Hide 6 sub-conversations");
    expect(foldText(6, true)).toBe("Show 6 sub-conversations");
    expect(foldText(1, true)).toBe("Show 1 sub-conversation");
    expect(foldText(2, true, 1)).toBe("Show 2 sub-conversations: 1 needs you");
    expect(foldText(3, true, 2)).toBe("Show 3 sub-conversations: 2 need you");
  });

  it("marks a folded toggle, in the needs-you tone, when a row it hides at any level needs an answer", async () => {
    const { fold } = mount([make("a"), make("b", "a", "needs-you"), make("c", "b", "needs-you"), make("d")]);
    // Unfolded, the rows show: the toggle says nothing more.
    expect([fold("a")?.dataset.tone, fold("a")?.dataset.needsYou, fold("a")?.getAttribute("aria-label")]).toEqual(["primary", undefined, "Hide 2 sub-conversations"]);
    fold("a")?.click();
    await settle();
    expect([fold("a")?.dataset.tone, fold("a")?.dataset.needsYou]).toEqual(["danger", "2"]);
    expect(fold("a")?.getAttribute("aria-label")).toBe("Show 2 sub-conversations: 2 need you");
    expect(fold("a")?.title).toBe("Show 2 sub-conversations: 2 need you");
    expect(fold("a")?.textContent).toBe("▸2⏸");
  });

  it("keeps a press of the toggle from selecting or opening its row", async () => {
    const { row, fold } = mount();
    fold("a")?.click();
    fold("a")?.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    await settle();
    expect(row("a").getAttribute("aria-selected")).toBe("false");
    expect(row("a").getAttribute("aria-current")).toBeNull();
    expect(fold("a")?.getAttribute("aria-expanded")).toBe("false");
  });

  it("makes the toggle of the row with the list's focus a tab stop, and no other", async () => {
    const { row, fold } = mount();
    // The first row is the list's tab stop until another takes the focus.
    expect(fold("a")?.tabIndex).toBe(0);
    expect(fold("b")?.tabIndex).toBe(-1);
    row("b").focus();
    await settle();
    expect(fold("a")?.tabIndex).toBe(-1);
    expect(fold("b")?.tabIndex).toBe(0);
  });

  it("reserves no gutter: a parent's face and a childless row's start at the same edge", () => {
    const { row, fold } = mount();
    const content = (id: string) => {
      const el = row(id).querySelector<HTMLElement>("[data-conversation]");
      if (!el) throw new Error(`no content in row ${id}`);
      return el;
    };
    for (const id of ["a", "b", "c", "d"]) expect(content(id).querySelector('[data-part="tree-gutter"]')).toBeNull();
    // Top-level rows start with the face, the parent's as the childless one's; the toggle ends the
    // state's line, before the cost, rather than squeeze the title.
    expect(content("a").firstElementChild?.className).toBe(content("d").firstElementChild?.className);
    expect(content("a").firstElementChild?.contains(fold("a") ?? null)).toBe(false);
    expect(fold("a")?.closest('[data-part="row-line"]')).not.toBeNull();
    expect(fold("a")?.parentElement?.nextElementSibling?.getAttribute("data-part")).toBe("row-cost");
    expect(fold("d")).toBeNull();
    const indent = (id: string) => parseFloat(content(id).style.marginInlineStart || "0");
    expect(indent("a")).toBe(0);
    expect(indent("d")).toBe(0);
    expect(indent("b")).toBeGreaterThan(0);
    expect(indent("c")).toBeCloseTo(indent("b") * 2);
  });

  it("draws a nested row one guide line per level above it, each under that level's face", () => {
    const { row } = mount();
    const guides = (id: string) => [...row(id).querySelectorAll<HTMLElement>('[data-part="tree-guide"]')];
    expect(guides("a")).toHaveLength(0);
    expect(guides("d")).toHaveLength(0);
    expect(guides("b")).toHaveLength(1);
    expect(guides("c")).toHaveLength(2);
    const at = (el: HTMLElement | undefined) => parseFloat(el?.style.getPropertyValue("inset-inline-start") ?? "");
    const step = parseFloat(row("b").querySelector<HTMLElement>("[data-conversation]")?.style.getPropertyValue("margin-inline-start") ?? "");
    // The nearest line stands left of the row's content, inside its parent's face (half a step in).
    expect(at(guides("b")[0])).toBeCloseTo(-step / 2);
    expect(at(guides("c")[0])).toBeCloseTo(-step / 2);
    expect(at(guides("c")[1])).toBeCloseTo(-step * 1.5);
    for (const line of guides("c")) expect(line.getAttribute("aria-hidden")).toBe("true");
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
