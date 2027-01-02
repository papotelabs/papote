// @vitest-environment jsdom
// The conversation list drawn with its tools (ui/dock/Dock.tsx ConversationList, ListTools.tsx,
// TagList.tsx): a row's tags as pills on a line of their own, a click on one picking it in the tag
// filter without selecting the row; the state chips pressed several at once, with their counts;
// the tag picker's check boxes; a pattern typed in the search; and Clear, which resets them all.
// A workspace's list has the same tools with a filter of its own, and stays flat. A plain click
// opens a row; a modified one only selects.

import type { Conversation } from "@bindings/Conversation";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { listFilterOf } from "../src/state/conversationFilter";
import { navigate } from "../src/state/router";

const { ConversationList, StateChip } = await import("../src/ui/dock/Dock");
const { ListTools, SearchToggle } = await import("../src/ui/dock/ListTools");
const { createListSearch } = await import("../src/ui/dock/listSearch");
const { taskUnsent } = await import("../src/ui/dock/suggestion");
const { clear: clearListFilters, appliedQuery: listAppliedQuery, filtered: listFiltered, query: listQuery, states: listStates, tags: listTags } = listFilterOf(null);

const make = (id: string, over: Partial<Conversation>): Conversation => ({
  id, workspace: null, title: `T-${id}`, tags: [], state: "your-turn", agent: "assistant", provider: "demo", model: "demo",
  effort: null, approvalMode: "ask", modelChosen: false, effortChosen: false, costMicros: 0, messageCount: 1, createdAt: 0, updatedAt: 0,
  ...over,
}) as unknown as Conversation;

const rows = [
  make("a", { title: "Tags as a small pill", tags: ["ui", "pill"], state: "working" }),
  make("b", { title: "Weekly report", tags: ["ui"], state: "done" }),
  make("c", { title: "Groceries", tags: ["pill"], state: "needs-you" }),
  make("d", { title: "Untagged", state: "done" }),
];

let dispose: (() => void) | undefined;
beforeAll(() => {
  Object.defineProperty(Element.prototype, "scrollIntoView", { configurable: true, value: () => undefined });
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  clearListFilters();
  listFilterOf("w").clear();
});

function mount(frame: string | null) {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(ConversationList, {
    list: { status: "ready", error: null, groups: [{ slug: frame, name: frame ?? "Outside", rows }] },
    frame,
    label: "Conversations",
    workspaceName: frame,
    onNew: () => undefined,
  }), host);
  const one = (selector: string): HTMLElement => {
    const el = document.querySelector<HTMLElement>(selector);
    if (!el) throw new Error(`nothing matches ${selector}`);
    return el;
  };
  return {
    host,
    one,
    /** The rows drawn, by id (the list's own order is its sort's: conversationOrder.test.ts). */
    shown: () => [...host.querySelectorAll<HTMLElement>("[role=row][data-key]")].map((el) => el.dataset.key).sort(),
    chip: (state: string) => one(`[data-filter="${state}"]`),
    pressed: () => [...host.querySelectorAll<HTMLElement>('[data-filter][aria-pressed="true"]')].map((el) => el.dataset.filter),
    search: (text: string) => {
      // The field shows once the header's magnifying glass opened it.
      if (!document.querySelector('[data-part="conversation-search"]')) one('[data-action="toggle-conversation-search"]').click();
      const field = one('[data-part="conversation-search"]');
      if (!(field instanceof HTMLInputElement)) throw new Error("the search is not an input");
      field.value = text;
      field.dispatchEvent(new InputEvent("input", { bubbles: true }));
    },
  };
}

const settle = () => new Promise((r) => setTimeout(r, 0));

describe("a row's tags", () => {
  it("are pills on a line of their own, named whole in its tooltip", () => {
    const { host } = mount(null);
    const line = host.querySelector<HTMLElement>('[data-key="a"] [data-tags]');
    expect(line?.title).toBe("#ui #pill");
    expect(line?.closest('[data-part="row-pills"]')).not.toBeNull();
    const pills = [...(line?.querySelectorAll<HTMLElement>("[data-tag]") ?? [])];
    expect(pills.map((p) => p.dataset.tag)).toEqual(["ui", "pill"]);
    expect(pills.map((p) => p.textContent)).toEqual(["#ui", "#pill"]);
    expect(pills.every((p) => p.classList.contains("ui-tag") && p.classList.contains("rounded-pill"))).toBe(true);
    expect(pills[0]?.querySelector(".truncate")?.textContent).toBe("#ui");
    expect(host.querySelector('[data-key="d"] [data-tags]')).toBeNull();
  });

  it("pick their tag in the filter on a click, which neither selects nor opens the row", async () => {
    const { host, shown, one } = mount(null);
    const pill = one('[data-key="a"] [data-tag="pill"]');
    expect(pill.title).toBe("Show only the conversations tagged #pill");
    pill.click();
    await settle();
    expect(listTags()).toEqual(["pill"]);
    expect(shown()).toEqual(["a", "c"]);
    expect(host.querySelector('[role=row][aria-selected="true"]')).toBeNull();
    // A second click, and a double click, pick nothing more.
    one('[data-key="a"] [data-tag="pill"]').click();
    one('[data-key="a"] [data-tag="pill"]').dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    one('[data-key="a"] [data-tag="ui"]').click();
    await settle();
    expect(listTags()).toEqual(["pill", "ui"]);
    expect(shown()).toEqual(["a"]);
  });

  it("are buttons the keyboard picks with Enter or Space, which neither select nor open the row", async () => {
    const { host, shown, one } = mount(null);
    const pill = one('[data-key="a"] [data-tag="pill"]');
    expect(pill.getAttribute("role")).toBe("button");
    expect(pill.tabIndex).toBe(0);
    pill.dispatchEvent(new KeyboardEvent("keydown", { key: "x", bubbles: true, cancelable: true }));
    expect(listTags()).toEqual([]);
    const enter = new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true });
    pill.dispatchEvent(enter);
    expect(enter.defaultPrevented).toBe(true);
    one('[data-key="a"] [data-tag="ui"]').dispatchEvent(new KeyboardEvent("keydown", { key: " ", bubbles: true, cancelable: true }));
    await settle();
    expect(listTags()).toEqual(["pill", "ui"]);
    expect(shown()).toEqual(["a"]);
    expect(host.querySelector('[role=row][aria-selected="true"]')).toBeNull();
  });

  it("filter a workspace's list by its own filter, which leaves Home's alone; the list stays flat", async () => {
    const { host, shown, one } = mount("w");
    expect(host.querySelector('[data-action="full-view"]')?.textContent).toBe("All conversations");
    // No group of rows: the split ＋ New button is a group of its own.
    expect(host.querySelector('[role=group]:not([data-part="new-split"])')).toBeNull();
    one('[data-key="a"] [data-tag="pill"]').click();
    await settle();
    expect(listFilterOf("w").tags()).toEqual(["pill"]);
    expect(listTags()).toEqual([]);
    expect(shown()).toEqual(["a", "c"]);
  });
});

describe("a row", () => {
  afterEach(() => { navigate("/"); });

  it("opens on a plain click, once; a click with Ctrl only selects", () => {
    const { host, one } = mount(null);
    const open = () => new URLSearchParams(location.search).get("c");
    expect(host.querySelector('[data-action="full-view"]')?.textContent).toBe("Open in full view");
    one('[data-key="b"]').click();
    expect(open()).toBe("b");
    one('[data-key="c"]').dispatchEvent(new MouseEvent("click", { bubbles: true, ctrlKey: true }));
    expect(open()).toBe("b");
    expect(host.querySelector('[data-key="c"]')?.getAttribute("aria-selected")).toBe("true");
    // A double-click's second click and its dblclick open nothing more.
    one('[data-key="d"]').dispatchEvent(new MouseEvent("click", { bubbles: true, detail: 2 }));
    one('[data-key="d"]').dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    expect(open()).toBe("b");
  });

  it("says Not sent while a prepared task waits, in Your turn's state, and Ended always in words", () => {
    const prepared = make("p", { messageCount: 0, nextMessage: "Do it", preparedBy: { conversation: "c_x", agent: "rust.writer" } } as Partial<Conversation>);
    expect([taskUnsent(prepared), taskUnsent({ ...prepared, state: "done" })]).toEqual([true, false]);
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => [createComponent(StateChip, { state: "your-turn", unsent: true }), createComponent(StateChip, { state: "ended" })], host);
    const [unsent, ended] = [...host.querySelectorAll<HTMLElement>("[data-state]")];
    expect([unsent?.dataset.state, unsent?.textContent, unsent?.title]).toEqual(["your-turn", "✎ Not sent", "Its task waits to be sent"]);
    expect([ended?.querySelector(".st-l"), ended?.textContent]).toEqual([null, "– Ended"]);
  });
});

describe("the state chips", () => {
  it("show every state with its count, and keep the ones pressed", async () => {
    const { host, shown, chip, pressed } = mount(null);
    // Each a mark and its count; its word is read to a screen reader, and shown once it is pressed.
    expect([...host.querySelectorAll<HTMLElement>("[data-filter]")].map((el) => el.textContent)).toEqual([
      "All 4", "⏸ Needs you 1", "↩ Your turn 0", "◐ Working 1", "✓ Done 2", "– Ended 0",
    ]);
    expect([...host.querySelectorAll<HTMLElement>("[data-filter]")].map((el) => el.title)).toEqual([
      "All: 4", "Needs you: 1", "Your turn: 0", "Working: 1", "Done: 2", "Ended: 0",
    ]);
    const word = (state: string) => chip(state).querySelector('[data-part="filter-word"]');
    expect(word("done")?.classList.contains("sr-only")).toBe(true);
    // One that needs an answer is in the bad tone.
    expect([chip("needs-you").dataset.tone, chip("done").dataset.tone]).toEqual(["danger", "neutral"]);
    expect(pressed()).toEqual(["all"]);
    expect(host.querySelector('[data-part="conversation-filtered"]')).toBeNull();
    chip("done").click();
    chip("working").click();
    await settle();
    expect(listStates()).toEqual(["working", "done"]);
    expect(pressed()).toEqual(["working", "done"]);
    expect(word("done")?.classList.contains("sr-only")).toBe(false);
    expect(shown()).toEqual(["a", "b", "d"]);
    expect(host.querySelector('[data-part="conversation-filtered"]')?.textContent).toContain("3 of 4 shown");
    expect(host.querySelector('[data-part="conversation-results"]')?.textContent).toBe("3 conversations shown of 4");
    chip("done").click();
    await settle();
    expect(shown()).toEqual(["a"]);
    chip("all").click();
    await settle();
    expect(pressed()).toEqual(["all"]);
    expect(shown()).toEqual(["a", "b", "c", "d"]);
  });

  it("count what the search and the tags picked leave", async () => {
    const { chip, one } = mount(null);
    one('[data-key="b"] [data-tag="ui"]').click();
    await settle();
    expect(chip("all").textContent).toBe("All 2");
    expect(chip("done").textContent).toBe("✓ Done 1");
    expect(chip("needs-you").textContent).toBe("⏸ Needs you 0");
    // With none left to answer, the mark is no longer in the bad tone.
    expect(chip("needs-you").dataset.tone).toBe("neutral");
  });
});

describe("the tag picker", () => {
  it("lists the tags the conversations carry with their counts, and keeps the rows that carry every one checked", async () => {
    const { host, shown, one } = mount(null);
    const trigger = one('[data-part="conversation-tag-filter"] button');
    expect(trigger.textContent).toContain("Tags");
    expect(trigger.getAttribute("aria-label")).toContain("Tags");
    trigger.click();
    await settle();
    const boxes = () => [...document.querySelectorAll<HTMLInputElement>('.ui-multi-picker-list input[type="checkbox"]')];
    expect(boxes().map((b) => b.closest("label")?.textContent)).toEqual(["pill · 2", "ui · 2"]);
    one('.ui-multi-picker-list input[data-value="ui"]').click();
    await settle();
    expect(listTags()).toEqual(["ui"]);
    expect(shown()).toEqual(["a", "b"]);
    // With ui checked, pill counts the one row that carries both.
    expect(boxes().map((b) => b.closest("label")?.textContent)).toEqual(["pill · 1", "ui · 2"]);
    one('.ui-multi-picker-list input[data-value="pill"]').click();
    await settle();
    expect(listTags()).toEqual(["pill", "ui"]);
    expect(shown()).toEqual(["a"]);
    expect(host.querySelector('[data-part="conversation-tag-filter"] button')?.textContent).toContain("Tags · 2");
    one('.ui-multi-picker-list input[data-value="ui"]').click();
    await settle();
    expect(shown()).toEqual(["a", "c"]);
  });
});

describe("the search and Clear", () => {
  it("filters by a pattern after the pause, and Clear resets the search, the states and the tags", async () => {
    const { host, shown, chip, search, one } = mount(null);
    search("*pill*");
    expect(listQuery()).toBe("*pill*");
    await vi.waitFor(() => { expect(listAppliedQuery()).toBe("*pill*"); });
    // Groceries carries the tag pill, which a pattern does not look at.
    expect(shown()).toEqual(["a"]);
    chip("working").click();
    one('[data-key="a"] [data-tag="ui"]').click();
    await settle();
    expect(listFiltered()).toBe(true);
    const clear = one('[data-action="clear-list-filters"]');
    expect(clear.getAttribute("aria-label")).toBe("Clear the search, the states and the tags");
    clear.click();
    await settle();
    expect([listQuery(), listAppliedQuery(), listStates(), listTags(), listFiltered()]).toEqual(["", "", [], [], false]);
    expect(shown()).toEqual(["a", "b", "c", "d"]);
    expect(host.querySelector('[data-action="clear-list-filters"]')).toBeNull();
    expect(document.activeElement).toBe(one('[data-part="conversation-search"]'));
  });

  it("says so when nothing is left, by the search or by the filters, and Show all brings every row back", async () => {
    const { host, shown, chip, search, one } = mount(null);
    chip("ended").click();
    await settle();
    expect(shown()).toEqual([]);
    expect(host.textContent).toContain("None is in the states picked and carries every tag picked.");
    search("title:nothing-like-it");
    await vi.waitFor(() => { expect(host.textContent).toContain("Nothing matches “title:nothing-like-it”."); });
    // Clear, pressed while a typed query still waits for its pause, is not undone by it.
    vi.useFakeTimers();
    try {
      search("zzz");
      one('[data-action="clear-list-filters"]').click();
      vi.advanceTimersByTime(5000);
      expect([listQuery(), listAppliedQuery()]).toEqual(["", ""]);
    } finally {
      vi.useRealTimers();
    }
    chip("ended").click();
    await settle();
    one('[data-action="clear-conversation-filters"]').click();
    await settle();
    expect(shown()).toEqual(["a", "b", "c", "d"]);
  });

  it("draws a clear button in the search while it has text; it brings every row back at once and focuses the field", async () => {
    const { host, shown, search, one } = mount(null);
    search("groceries");
    await vi.waitFor(() => { expect(shown()).toEqual(["c"]); });
    one('button[aria-label="Clear search"]').click();
    expect(listAppliedQuery()).toBe("");
    expect(shown()).toEqual(["a", "b", "c", "d"]);
    expect(document.activeElement).toBe(one('[data-part="conversation-search"]'));
    expect(host.querySelector('button[aria-label="Clear search"]')).toBeNull();
  });

  it("applies a query still waiting for its pause to the place it was typed in, never the next one", () => {
    const [place, setPlace] = createSignal<string | null>("w");
    const host = document.createElement("div");
    document.body.append(host);
    vi.useFakeTimers();
    try {
      dispose = render(() => {
        const search = createListSearch(() => listFilterOf(place()));
        return [createComponent(SearchToggle, { search }), createComponent(ListTools, {
          get filter() { return listFilterOf(place()); },
          search,
          counts: { all: 0, "needs-you": 0, "your-turn": 0, working: 0, done: 0, ended: 0 }, tags: [], shown: 0, total: 0, onFocusList: () => undefined,
        })];
      }, host);
      const toggle = host.querySelector<HTMLElement>('[data-action="toggle-conversation-search"]');
      const field = () => host.querySelector<HTMLInputElement>('[data-part="conversation-search"]');
      const type = (text: string) => { const el = field(); if (el) el.value = text; el?.dispatchEvent(new InputEvent("input", { bubbles: true })); };
      toggle?.click();
      type("diet");
      // Home's query is empty: its field is closed, "w"'s open state not carried over.
      setPlace(null);
      expect(field()).toBeNull();
      toggle?.click();
      expect(field()?.value).toBe("");
      type("pill");
      // The place changed while "diet" waited: it was applied to "w" at once, before "pill" was typed here.
      expect(listFilterOf("w").appliedQuery()).toBe("diet");
      vi.advanceTimersByTime(5000);
      expect([listFilterOf("w").appliedQuery(), listAppliedQuery()]).toEqual(["diet", "pill"]);
    } finally {
      vi.useRealTimers();
    }
  });
});
