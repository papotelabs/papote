// @vitest-environment jsdom
// The header search drawn, second round (ui/keys/Palette*.tsx): the chosen row is scrolled to when
// another row takes its index; a missing kind's Retry is an option the arrows reach and Enter runs,
// never the default; a kind's heading keeps the room of a "Show all" that may come late; the pointer
// moving over the default row stops the list moving, a list drawn under a still pointer does not;
// and a Conversations count that is only a lower bound reads "252+", said "252 or more".

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { answerConversations, answerFiles, conv, h, pending, resetSeen, setHome } from "./paletteMocks";

vi.mock("../src/state/client", async (importOriginal) => (await import("./paletteMocks")).clientMock(await importOriginal<{ connection: object }>()));
vi.mock("../src/state/keymap", async () => (await import("./paletteMocks")).keymapMock());
vi.mock("../src/ui/settings/settingsSearchIndex", async () => (await import("./paletteMocks")).settingsIndexMock());
vi.mock("../src/state/experimental", () => ({ pageGates: () => ({ mcpServers: false, connectedAccounts: false }) }));
vi.mock("../src/state/locale", () => ({ currentLocale: () => null }));
vi.mock("../src/state/serverStorage", () => ({ serverKeyPrefix: (name: string) => `papote.${name}.` }));
vi.mock("../src/state/drafts", async () => (await import("./paletteMocks")).draftsMock());
vi.mock("../src/state/router", async (importOriginal) => (await import("./paletteMocks")).routerMock(await importOriginal<object>()));
vi.mock("../src/state/choices", () => ({ agentsOf: () => undefined, choices: { options: null } }));
vi.mock("../src/state/shellMenu", async () => (await import("./paletteMocks")).shellMenuMock());
vi.mock("../src/state/statusLink", () => ({ statusLinkRoute: (r: string) => (r.startsWith("/") ? r : null) }));
vi.mock("../src/state/toasts", async () => (await import("./paletteMocks")).toastsMock());
vi.mock("../src/ui/dock/Dock", () => ({ StateChip: (p: { state: string }) => p.state }));

/** The elements scrolled into view, in order. */
const scrolled: Element[] = [];
beforeAll(() => {
  vi.useFakeTimers();
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
  Element.prototype.scrollIntoView = function scrollIntoView(this: Element) { scrolled.push(this); };
});
afterAll(() => { vi.useRealTimers(); });

const palette = await import("../src/state/palette");
const { Palette } = await import("../src/ui/keys/Palette");

let dispose: (() => void) | undefined;
beforeEach(() => {
  palette.closePalette();
  resetSeen();
  localStorage.clear();
  scrolled.length = 0;
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

function mount() {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(Palette, {}), host);
  const field = host.querySelector<HTMLInputElement>("input[role=combobox]");
  if (field === null) throw new Error("no field");
  palette.openPalette();
  return { host, field };
}

const wait = async (ms: number) => { await vi.advanceTimersByTimeAsync(ms); };
const type = (field: HTMLInputElement, text: string) => {
  field.value = text;
  field.dispatchEvent(new InputEvent("input", { bubbles: true }));
};
const key = (el: Element, name: string) => el.dispatchEvent(new KeyboardEvent("keydown", { key: name, bubbles: true, cancelable: true }));
const point = (el: Element | null, x: number, y: number) => el?.dispatchEvent(new MouseEvent("pointermove", { bubbles: true, clientX: x, clientY: y }));
/** What is seen: the text without what only screen readers get. */
function seen(el: Element | null): string {
  const c = el?.cloneNode(true) as Element | undefined;
  c?.querySelectorAll(".sr-only").forEach((x) => { x.remove(); });
  return c?.textContent ?? "";
}
/** What is said: the text without what is hidden from screen readers. */
function said(el: Element | null): string {
  const c = el?.cloneNode(true) as Element | undefined;
  c?.querySelectorAll("[aria-hidden=true]").forEach((x) => { x.remove(); });
  return c?.textContent.replace(/\s+/g, " ").trim() ?? "";
}

describe("the header search's options and counts", () => {
  it("scrolls to the chosen row when another row takes its index, a new list replacing the one shown", async () => {
    const { field } = mount();
    const first = palette.paletteSelected()?.key;
    scrolled.length = 0;
    type(field, "main");
    await wait(120);
    answerFiles(["main.rs"]);
    answerConversations([]);
    await wait(0);
    expect(palette.paletteSelected()?.key).not.toBe(first);
    expect(field.getAttribute("aria-activedescendant")).toBe("palette-row-0");
    expect(scrolled.at(-1)?.id).toBe("palette-row-0");
    // A late copy of the same row scrolls nothing more.
    const count = scrolled.length;
    await wait(palette.SETTLE_MS);
    expect(scrolled).toHaveLength(count);
  });

  it("reaches a missing kind's Retry with the arrows and runs it with Enter, never as the default nor as a result", async () => {
    const { host, field } = mount();
    type(field, "zz");
    await wait(120);
    answerConversations([]);
    await wait(1500);
    const retry = host.querySelector<HTMLElement>("#palette-list [data-note=missing] [data-action=retry]");
    expect(retry?.getAttribute("role")).toBe("option");
    // In a group of the listbox, named by what is missing.
    const group = retry?.closest("[role=group]");
    expect(group?.parentElement?.id).toBe("palette-list");
    expect(document.getElementById(group?.getAttribute("aria-labelledby") ?? "")?.textContent).toContain("Files did not answer in time");
    expect(palette.paletteSelected()?.ref.type).not.toBe("retry");
    expect(host.querySelector("[data-part=foot] output")?.textContent).toBe("0 results, without Files");
    key(field, "ArrowUp");
    expect(field.getAttribute("aria-activedescendant")).toBe(retry?.id);
    expect(retry?.getAttribute("aria-selected")).toBe("true");
    const before = pending("plugin.search").length;
    key(field, "Enter");
    await wait(0);
    expect(pending("plugin.search")).toHaveLength(before + 1);
    expect(palette.paletteOpen()).toBe(true);
    expect([h.ran, h.navigated, h.drafts]).toEqual([[], [], []]);
    // Asked again: its note and Retry go; the selection goes back to the default.
    expect(host.querySelector("[data-action=retry]")).toBeNull();
    expect(palette.paletteSelected()?.ref.type).not.toBe("retry");
  });

  it("keeps the room of a “Show all” in a kind's heading, the same button's box, until it comes", async () => {
    // Five titles of another workspace found at once: three go to Best match, two under Conversations.
    setHome({ status: "ready", conversations: Object.fromEntries(["a", "b", "c", "d", "e"].map((n) => [n, conv(n, `Main ${n}`, "other")])) });
    const { host, field } = mount();
    type(field, "main");
    await wait(120);
    const kind = () => host.querySelector("[data-section=kind][data-kind=conversations]");
    const room = kind()?.querySelector<HTMLElement>("[data-part=show-all-room]");
    expect(room?.getAttribute("aria-hidden")).toBe("true");
    expect(room?.className).toContain("invisible");
    expect(kind()?.querySelector("[data-action=show-all]")).toBeNull();
    // Best match never has one.
    expect(host.querySelector("[data-section=best] [data-part=show-all-room]")).toBeNull();
    // The server finds more of them: "Show all" comes, in the room kept for it.
    answerFiles([]);
    answerConversations([{ id: "x", title: "Main x" }], 40);
    await wait(0);
    const all = kind()?.querySelector<HTMLElement>("[data-action=show-all]");
    expect(all).not.toBeNull();
    expect(kind()?.querySelector("[data-part=show-all-room]")).toBeNull();
    // The room is drawn with every class of the button (its padding, border, 44 px on a phone).
    const roomClasses = new Set(room?.classList);
    expect([...(all?.classList ?? [])].filter((c) => !roomClasses.has(c))).toEqual([]);
  });

  it("stops the list moving when the pointer moves over the default row, not when it appears under a still pointer", async () => {
    const { host, field } = mount();
    type(field, "main");
    await wait(120);
    answerFiles(["domain.rs"]);
    await wait(0);
    const shown = palette.paletteSelected()?.key;
    expect(shown).toBe("conversations\nc1");
    const row = host.querySelector("[data-row='conversations:c1']");
    // Drawn under a still pointer: the browser's move at the same place chooses nothing.
    point(row, 5, 5);
    expect(palette.paletteChosen()).toBeNull();
    point(row, 5, 5);
    expect(palette.paletteChosen()).toBeNull();
    // It moves: the default row is chosen, and the list stops being built again whole.
    point(row, 6, 5);
    expect(palette.paletteChosen()).toBe(shown);
    const before = palette.paletteRows().map((r) => r.key);
    answerConversations([{ id: "c7", title: "main" }, { id: "c1", title: "Main thing" }]);
    await wait(0);
    expect(palette.paletteRows().map((r) => r.key).slice(0, before.length)).toEqual(before);
    expect(palette.paletteSelected()?.key).toBe(shown);
  });

  it("while it does not move, a late better match still enters Best match", async () => {
    const { host, field } = mount();
    type(field, "main");
    await wait(120);
    answerFiles(["domain.rs"]);
    await wait(0);
    point(host.querySelector("[data-row='conversations:c1']"), 5, 5);
    answerConversations([{ id: "c7", title: "main" }, { id: "c1", title: "Main thing" }]);
    await wait(0);
    expect(palette.paletteSelected()?.key).toBe("conversations\nc7");
  });

  it("shows a Conversations count that is only a lower bound as “252+”, said “252 or more”, everywhere", async () => {
    const { host, field } = mount();
    type(field, "main");
    await wait(120);
    answerFiles([]);
    const hits = ["c4", "c5", "c6", "c8"].map((id) => ({ id, title: `Other ${id}`, state: "working", lastActivity: 1, snippet: { text: "the main one", start: 4, end: 8 } }));
    pending("conversation.search").at(-1)?.resolve({ results: hits, total: 252, partial: true });
    await wait(0);
    const chip = host.querySelector("[data-part=kinds] [data-kind=conversations]");
    expect(seen(chip?.querySelector("[data-part=count]") ?? null)).toBe("252+");
    // Its parts are flex items, so spaced, as a screen reader says them.
    expect([...(chip?.children ?? [])].map(said).filter((t) => t !== "").join(" ")).toBe("Conversations 252 or more found");
    expect(seen(host.querySelector("[data-part=kinds] [data-kind=all] [data-part=count]"))).toMatch(/^\d+\+$/);
    expect(host.querySelector("[data-section=kind][data-kind=conversations] [data-action=show-all]")?.textContent).toBe("Show all 252+ ›");
    const foot = host.querySelector("[data-part=foot] output");
    expect(seen(foot)).toMatch(/^\d+\+ results$/);
    expect(said(foot)).toMatch(/^\d+ or more results$/);
    // Other counts are exact.
    expect(seen(host.querySelector("[data-part=kinds] [data-kind=commands] [data-part=count]"))).toBe("1");
    // Narrowed to it: the first N of M, and what the kind's change says.
    host.querySelector<HTMLButtonElement>("[data-part=kinds] [data-kind=conversations]")?.click();
    await wait(0);
    pending("conversation.search").at(-1)?.resolve({ results: hits, total: 252, partial: true });
    await wait(0);
    const listed = host.querySelector("[data-note=listed]");
    expect(seen(listed)).toBe("Showing the first 4 of 252+. Type more to narrow the list.");
    expect(said(listed)).toBe("Showing the first 4 of 252 or more. Type more to narrow the list.");
    expect(host.querySelector("[data-part=kind-news]")?.textContent).toBe("Conversations 252 or more found");
  });
});
