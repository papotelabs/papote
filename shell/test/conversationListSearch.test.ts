// @vitest-environment jsdom
// The conversation list's search field behind the header's magnifying glass (ui/dock/listSearch.ts,
// ListTools.tsx's SearchToggle, Dock.tsx's ConversationList): closed at first while the chips show;
// the button opens it and focuses it, and closes it with its query emptied at once, the states and
// tags kept; Escape empties it, then closes it back to the button; Clear sends the focus to the
// button when the field is closed; a place with a query shows its field open.

import type { Conversation } from "@bindings/Conversation";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { listFilterOf } from "../src/state/conversationFilter";

const { ConversationList } = await import("../src/ui/dock/Dock");
const home = listFilterOf(null);

const row = (id: string, title: string, state: string): Conversation => ({
  id, workspace: null, title, tags: [], state, agent: "assistant", provider: "demo", model: "demo",
  effort: null, approvalMode: "ask", modelChosen: false, effortChosen: false, costMicros: 0, messageCount: 1, createdAt: 0, updatedAt: 0,
}) as unknown as Conversation;

const rows = [row("a", "Weekly report", "done"), row("b", "Groceries", "working")];

let dispose: (() => void) | undefined;
beforeAll(() => {
  Object.defineProperty(Element.prototype, "scrollIntoView", { configurable: true, value: () => undefined });
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});
afterEach(() => {
  vi.useRealTimers();
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  home.clear();
  listFilterOf("w").clear();
});

/** The list of `place()`, which the test may change. */
function mount(place: () => string | null = () => null) {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(ConversationList, {
    list: { status: "ready", error: null, groups: [{ slug: null, name: "Outside", rows }] },
    get frame() { return place(); },
    label: "Conversations",
    workspaceName: null,
    onNew: () => undefined,
  }), host);
  const button = () => host.querySelector<HTMLButtonElement>('[data-action="toggle-conversation-search"]');
  const field = () => host.querySelector<HTMLInputElement>('[data-part="conversation-search"]');
  const key = (key: string) => {
    const e = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true });
    field()?.dispatchEvent(e);
    return e;
  };
  const type = (text: string) => {
    const el = field();
    if (!el) throw new Error("the search field is closed");
    el.value = text;
    el.dispatchEvent(new InputEvent("input", { bubbles: true }));
  };
  return { host, button, field, key, type };
}

describe("the magnifying glass", () => {
  it("sits before New, the field closed while the chips show; a click opens the field and focuses it", () => {
    const { host, button, field } = mount();
    const head = button()?.parentElement;
    // The sort with its words after the title, its icon form (shown under 22rem) after the spacer.
    expect([...(head?.querySelectorAll("button") ?? [])].map((b) => b.dataset.action ?? (b.dataset.sort === undefined ? "" : "sort"))).toEqual([
      "sort", "sort", "toggle-conversation-search", "new-conversation", "new-from-prepared",
    ]);
    expect([button()?.getAttribute("aria-label"), button()?.title, button()?.getAttribute("aria-expanded")]).toEqual(["Search conversations", "Search conversations", "false"]);
    expect(button()?.querySelector('[data-icon="search"]')).not.toBeNull();
    expect(field()).toBeNull();
    expect(host.querySelector('[data-filter="all"]')).not.toBeNull();
    button()?.click();
    expect(button()?.getAttribute("aria-expanded")).toBe("true");
    expect(document.activeElement).toBe(field());
    const box = button()?.getAttribute("aria-controls") ?? "";
    expect(box).not.toBe("");
    expect(document.getElementById(box)?.contains(field())).toBe(true);
  });

  it("closes the field on a second click, its query emptied at once and the states kept", () => {
    vi.useFakeTimers();
    const { host, button, field, type } = mount();
    host.querySelector<HTMLElement>('[data-filter="done"]')?.click();
    button()?.click();
    type("groc");
    vi.advanceTimersByTime(1000);
    expect(home.appliedQuery()).toBe("groc");
    type("grocer");
    button()?.click();
    expect([field(), button()?.getAttribute("aria-expanded"), home.query(), home.appliedQuery()]).toEqual([null, "false", "", ""]);
    // The pause still running when it closed brings nothing back.
    vi.advanceTimersByTime(1000);
    expect([home.query(), home.appliedQuery(), home.states()]).toEqual(["", "", ["done"]]);
  });
});

describe("the search field's keys", () => {
  it("Escape empties a field with text, then closes the empty one back to the button; ↓ goes to the list", () => {
    const { host, button, field, key, type } = mount();
    button()?.click();
    expect(key("ArrowDown").defaultPrevented).toBe(true);
    expect(document.activeElement?.closest("#cv-rows")).not.toBeNull();
    button()?.click();
    button()?.click();
    type("week");
    expect(key("Escape").defaultPrevented).toBe(true);
    expect([field()?.value, home.query(), home.appliedQuery()]).toEqual(["", "", ""]);
    key("Escape");
    expect(field()).toBeNull();
    expect(document.activeElement).toBe(button());
    expect(host.querySelector('[data-filter="all"]')).not.toBeNull();
  });
});

describe("Clear and the places", () => {
  it("Clear sends the focus to the button when the field is closed, to the field when open", () => {
    const { host, button, field } = mount();
    const clear = () => host.querySelector<HTMLElement>('[data-action="clear-list-filters"]');
    host.querySelector<HTMLElement>('[data-filter="done"]')?.click();
    clear()?.click();
    expect(document.activeElement).toBe(button());
    host.querySelector<HTMLElement>('[data-filter="done"]')?.click();
    button()?.click();
    clear()?.click();
    expect(document.activeElement).toBe(field());
  });

  it("shows a place's field open when its query is not empty, closed otherwise", () => {
    const [place, setPlace] = createSignal<string | null>(null);
    const { button, field, type } = mount(place);
    button()?.click();
    type("week");
    setPlace("w");
    expect(field()).toBeNull();
    expect(button()?.getAttribute("aria-expanded")).toBe("false");
    setPlace(null);
    expect(field()?.value).toBe("week");
    expect(button()?.getAttribute("aria-expanded")).toBe("true");
  });
});
