// @vitest-environment jsdom
// The conversation list's State-first rows and head (mockup conversations/list-redo/1;
// ui/dock/ConversationRow.tsx, Dock.tsx, ListTools.tsx): line 2 reads the state, who, the working
// folder's icon, then the fold toggle and the cost, in that order in the DOM as on screen; line 3
// holds the tags only when there are some; the effort, approval level and cost are in the row's
// tooltip, the cost leaving the line under 22rem by CSS alone. The head draws the sort after its
// title, and under 22rem an icon tag picker and an icon sort, which SelectList no longer draws.

import type { Conversation } from "@bindings/Conversation";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { listFilterOf } from "../src/state/conversationFilter";
import { needsYouBelow } from "../src/state/conversationTree";
import type { SortState } from "../src/ui/lib/listOrder";

const { ConversationList } = await import("../src/ui/dock/Dock");
const { FolderMark, folderTitle } = await import("../src/ui/dock/WorkingFolderChip");
const { SortMenu } = await import("../src/ui/lib");
const { MultiPicker } = await import("../src/ui/lib/MultiPicker");

const make = (id: string, over: Partial<Conversation> = {}): Conversation => ({
  id, workspace: null, title: `T-${id}`, tags: [], state: "your-turn", agent: "assistant", provider: "demo", model: "demo",
  effort: null, approvalMode: "ask", modelChosen: false, effortChosen: false, costMicros: 1_500_000, messageCount: 1, createdAt: 0, updatedAt: 0,
  ...over,
}) as unknown as Conversation;

const folder = { plugin: "git", path: ".papote/work/feature-x", label: "worktree feature/x" };

let dispose: (() => void) | undefined;
beforeAll(() => {
  Object.defineProperty(Element.prototype, "scrollIntoView", { configurable: true, value: () => undefined });
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  listFilterOf(null).clear();
});

function mount(rows: Conversation[]) {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(ConversationList, {
    list: { status: "ready", error: null, groups: [{ slug: null, name: "Outside", rows }] },
    frame: null,
    label: "Conversations",
    workspaceName: null,
    onNew: () => undefined,
  }), host);
  const row = (id: string) => {
    const el = host.querySelector<HTMLElement>(`[role=row][data-key="${id}"] [data-conversation]`);
    if (!el) throw new Error(`no row ${id}`);
    return el;
  };
  return { host, row };
}

describe("a State-first row", () => {
  it("reads the title and time, then the state, who, the folder, the fold toggle and the cost, in that order", () => {
    const { row } = mount([make("a", { workingFolder: folder, ownWorkingFolder: true }), make("b", { preparedBy: { conversation: "a", agent: "assistant", sharedFolder: false, started: true } })]);
    const top = row("a").querySelector('[data-part="row-line"]')?.previousElementSibling;
    expect(top?.textContent).toContain("T-a");
    const line = [...(row("a").querySelector('[data-part="row-line"]')?.children ?? [])];
    expect(line.map((el) => (el instanceof HTMLElement ? el.dataset.part ?? (el.hasAttribute("data-state") ? "state" : el.firstElementChild?.getAttribute("data-action") ?? "gap") : ""))).toEqual([
      "state", "row-who", "row-folder", "gap", "toggle-children", "row-cost",
    ]);
    // The state spells its words at every width (no narrow rule hides them in the list).
    expect(row("a").querySelector("[data-state] .st-l")?.textContent).toBe(" Your turn");
    expect(row("b").querySelector('[data-part="row-folder"]')).toBeNull();
  });

  it("names its working folder by the header chip's tooltip, the branch included", () => {
    const { row } = mount([make("a", { workingFolder: folder, ownWorkingFolder: true }), make("s", { workingFolder: folder })]);
    const mark = row("a").querySelector<HTMLElement>('[data-part="row-folder"]');
    expect([mark?.getAttribute("role"), mark?.getAttribute("aria-label"), mark?.title]).toEqual(["img", folderTitle(folder, false), folderTitle(folder, false)]);
    expect(mark?.title).toBe("Works in its own folder: worktree feature/x\n.papote/work/feature-x");
    expect(mark?.querySelector('[data-icon="folder-git-2"]')).not.toBeNull();
    // One it shares says so, as the chip does.
    expect(row("s").querySelector<HTMLElement>('[data-part="row-folder"]')?.title).toBe(folderTitle(folder, true));
  });

  it("puts the effort, the approval level and the cost in its tooltip, the cost leaving the line under 22rem by CSS", () => {
    const { row } = mount([make("a")]);
    const tip = row("a").title.split("\n");
    expect(tip).toHaveLength(2);
    expect(tip[0]).toMatch(/^Assistant · /);
    expect(tip[1]).toBe("Cost $1.50");
    const cost = row("a").querySelector<HTMLElement>('[data-part="row-cost"]');
    expect(cost?.textContent).toBe("$1.50");
    expect(cost?.className).toContain("@max-[22rem]/dock:sr-only");
  });

  it("says \"prepared: name\" in the agent's place for one started from a preset, and in its tooltip", () => {
    const { row } = mount([make("p", { presetTitle: "Review ticket" }), make("q", { presetTitle: " " })]);
    const who = row("p").querySelector('[data-part="row-who"]');
    expect(who?.querySelector('[data-part="row-prepared"]')?.textContent).toBe("prepared: Review ticket");
    expect(who?.querySelector('[data-part="row-agent"]')).toBeNull();
    const tip = row("p").title.split("\n");
    expect(tip[0]).toBe("prepared: Review ticket");
    expect(tip[1]).toMatch(/^Assistant · /);
    // A blank title is none: the agent stays.
    expect(row("q").querySelector('[data-part="row-agent"]')).not.toBeNull();
  });

  it("has a third line only for its tags", () => {
    const { row } = mount([make("a", { tags: ["ui"] }), make("b")]);
    expect(row("a").querySelector('[data-part="row-pills"] [data-tag="ui"]')).not.toBeNull();
    expect(row("b").querySelector('[data-part="row-pills"]')).toBeNull();
  });
});

describe("needsYouBelow", () => {
  it("counts, for each row, the rows nested below it at any level that need an answer, an interrupted one too", () => {
    const by = (parent: string) => ({ preparedBy: { conversation: parent, agent: "assistant", sharedFolder: false, started: true } });
    const rows = [make("a"), make("b", { ...by("a"), state: "needs-you" }), make("c", { ...by("b"), state: "interrupted" }), make("d", { state: "needs-you" }), make("e", by("d"))];
    expect([...needsYouBelow(rows)]).toEqual([["b", 1], ["a", 2]]);
  });
});

describe("the list's head", () => {
  it("draws the sort after the title, and the icon tag picker and icon sort for a narrow panel, in screen order", () => {
    const { host } = mount([make("a", { tags: ["ui"] })]);
    // The New button is a split one, whose group sits in the head.
    const head = host.querySelector<HTMLElement>('[data-part="new-split"]')?.parentElement;
    const names = [...(head?.querySelectorAll<HTMLButtonElement>("button") ?? [])].map((b) => b.getAttribute("aria-label") ?? b.textContent);
    expect(names).toEqual(["Sort: Last activity, Descending", "Tags: Nothing chosen", "Sort: Last activity, Descending", "Search conversations", "＋ New", "New conversation menu"]);
    const icon = head?.querySelector<HTMLElement>('[data-part="conversation-tag-filter-icon"] button');
    expect(icon?.querySelector('[data-icon="hash"]')).not.toBeNull();
    // Only one of each shows at a width: the narrow ones under 22rem, the wide ones from there.
    expect(icon?.closest(".hidden")?.className).toContain("@max-[22rem]/dock:contents");
    expect(host.querySelector('[data-part="conversation-tag-filter"]')?.parentElement?.className).toContain("@max-[22rem]/dock:hidden");
    // SelectList draws no sort of its own above the rows.
    expect(host.querySelector("#cv-rows")?.parentElement?.querySelector(":scope > .ui-select-list-bar")).toBeNull();
  });
});

describe("SortMenu as an icon", () => {
  it("is an icon button named by the sort, opening the same menu", () => {
    const host = document.createElement("div");
    document.body.append(host);
    const [sort, setSort] = createSignal<SortState | null>({ id: "when", direction: "descending" });
    dispose = render(() => createComponent(SortMenu<string>, {
      options: [{ id: "when", label: "When", compare: (a: string, b: string) => a.localeCompare(b) }],
      get sort() { return sort(); },
      onChange: setSort,
      controls: "list",
      iconOnly: true,
    }), host);
    const button = host.querySelector<HTMLButtonElement>("button[data-sort]");
    expect([button?.classList.contains("ui-icon-button"), button?.getAttribute("aria-label"), button?.textContent]).toEqual([true, "Sort: When, Descending", ""]);
    expect(button?.querySelector('[data-icon="arrow-down"]')).not.toBeNull();
    button?.click();
    const items = [...document.querySelectorAll<HTMLElement>('[role="menuitemcheckbox"], [role="menuitemradio"], [role="menuitem"]')];
    expect(items.map((i) => i.textContent.trim())).toContain("Ascending");
    items.find((i) => i.textContent.trim() === "Ascending")?.click();
    expect(sort()).toEqual({ id: "when", direction: "ascending" });
  });
});

describe("MultiPicker as an icon", () => {
  it("opens from an icon button named by its label and its choice", () => {
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(MultiPicker, { label: "Tags", icon: "hash", value: ["ui"], options: [{ value: "ui", label: "ui" }] }), host);
    const button = host.querySelector<HTMLButtonElement>("button");
    expect([button?.classList.contains("ui-icon-button"), button?.getAttribute("aria-label"), button?.title]).toEqual([true, "Tags: ui", "Tags: ui"]);
    button?.click();
    expect(document.querySelector('.ui-multi-picker-list input[data-value="ui"]')).not.toBeNull();
    button?.click();
    expect(document.querySelector(".ui-multi-picker-list")).toBeNull();
  });
});

describe("the folder mark alone", () => {
  it("draws the chip's icon with a class that places it", () => {
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(FolderMark, { folder, shared: false, class: "place" }), host);
    expect(host.querySelector('[data-part="row-folder"]')?.className).toBe("place");
  });
});
