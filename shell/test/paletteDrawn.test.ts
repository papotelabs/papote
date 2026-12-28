// @vitest-environment jsdom
// The header search drawn (ui/keys/Palette.tsx, PaletteKinds, PaletteList, PaletteRow,
// PaletteNotes, PaletteOpener): the opener opens it, the kinds are toggle buttons named with their
// count, the field drives the listbox (↑↓, Enter, Tab and Shift+Tab, Backspace, Esc), "Show all"
// narrows, and the notes say nothing found, a kind that did not answer (with Try again), and not
// connected.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { answerConversations, answerFiles, h, pending, resetSeen } from "./paletteMocks";

vi.mock("../src/state/client", async (importOriginal) => (await import("./paletteMocks")).clientMock(await importOriginal<{ connection: object }>()));
vi.mock("../src/state/keymap", async () => (await import("./paletteMocks")).keymapMock());
vi.mock("../src/ui/settings/settingsSearchIndex", async () => (await import("./paletteMocks")).settingsIndexMock());
vi.mock("../src/state/experimental", () => ({ pageGates: () => ({ mcpServers: false, connectedAccounts: false }) }));
vi.mock("../src/state/locale", () => ({ currentLocale: () => null }));
vi.mock("../src/state/serverStorage", () => ({ serverKeyPrefix: (name: string) => `papote.${name}.` }));
vi.mock("../src/state/drafts", async () => (await import("./paletteMocks")).draftsMock());
vi.mock("../src/state/router", async (importOriginal) => (await import("./paletteMocks")).routerMock(await importOriginal<object>()));
vi.mock("../src/state/choices", () => ({ agentsOf: () => undefined }));
vi.mock("../src/state/shellMenu", async () => (await import("./paletteMocks")).shellMenuMock());
vi.mock("../src/state/statusLink", () => ({ statusLinkRoute: (r: string) => (r.startsWith("/") ? r : null) }));
vi.mock("../src/state/toasts", async () => (await import("./paletteMocks")).toastsMock());
vi.mock("../src/ui/dock/Dock", () => ({ StateChip: (p: { state: string }) => p.state }));

beforeAll(() => {
  vi.useFakeTimers();
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
  Element.prototype.scrollIntoView = () => undefined;
});
afterAll(() => { vi.useRealTimers(); });

const palette = await import("../src/state/palette");
const client = (await import("../src/state/client")) as unknown as { setStatus: (s: { kind: string }) => void };
const { Palette } = await import("../src/ui/keys/Palette");
const { PaletteOpener } = await import("../src/ui/keys/PaletteOpener");

let dispose: (() => void) | undefined;
beforeEach(() => {
  palette.closePalette();
  client.setStatus({ kind: "ready" });
  resetSeen();
  localStorage.clear();
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

function mount() {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => [createComponent(PaletteOpener, {}), createComponent(Palette, {})], host);
  const opener = host.querySelector<HTMLButtonElement>("[data-action=open-palette]");
  const dialog = host.querySelector<HTMLDialogElement>("dialog[data-palette]");
  const field = host.querySelector<HTMLInputElement>("input[role=combobox]");
  if (opener === null || dialog === null || field === null) throw new Error("no opener, dialog or field");
  return { host, opener, dialog, field };
}

const wait = async (ms: number) => { await vi.advanceTimersByTimeAsync(ms); };
const type = (field: HTMLInputElement, text: string) => {
  field.value = text;
  field.dispatchEvent(new InputEvent("input", { bubbles: true }));
};
const key = (el: Element, name: string, shiftKey = false) =>
  el.dispatchEvent(new KeyboardEvent("keydown", { key: name, shiftKey, bubbles: true, cancelable: true }));
const chip = (host: Element, kind: string) => host.querySelector<HTMLButtonElement>(`[data-part=kinds] [data-kind="${kind}"]`);
const rows = (host: Element) => [...host.querySelectorAll<HTMLElement>("[role=option]")];
const note = (host: Element, name: string) => host.querySelector<HTMLElement>(`[data-note=${name}]`);

async function typeAndAnswer(field: HTMLInputElement, text: string) {
  type(field, text);
  await wait(120);
  answerFiles(["main.rs", "domain.rs"], 4);
  answerConversations([{ id: "c1", title: "Main thing" }]);
  await wait(0);
}

describe("the header search drawn", () => {
  it("opens from the field-shaped opener, named and titled as before, with the field focused", () => {
    const { opener, dialog, field } = mount();
    expect(opener.getAttribute("aria-label") ?? opener.textContent).toContain("Search or run a command");
    expect(opener.title).toMatch(/^Search or run a command \(.+K\)$/);
    expect(opener.getAttribute("aria-expanded")).toBe("false");
    opener.click();
    expect(dialog.open).toBe(true);
    expect(opener.getAttribute("aria-expanded")).toBe("true");
    expect(document.activeElement).toBe(field);
  });

  it("shows a few commands for an empty field, the kinds as toggle buttons with All pressed", () => {
    const { host, opener } = mount();
    opener.click();
    expect(host.querySelector("[data-section=commands]")).not.toBeNull();
    expect(rows(host).length).toBeGreaterThan(0);
    expect(chip(host, "all")?.getAttribute("aria-pressed")).toBe("true");
    expect(chip(host, "files.files")?.getAttribute("aria-pressed")).toBe("false");
    expect(host.querySelector("[data-part=kinds]")?.getAttribute("role")).toBe("group");
  });

  it("draws Best match, names each kind with its count, and points the field at the chosen row", async () => {
    const { host, opener, field } = mount();
    opener.click();
    await typeAndAnswer(field, "main");
    expect(host.querySelector("[data-section=best]")).not.toBeNull();
    // Each chip's name starts with the words it shows: "Files 6".
    expect(chip(host, "files.files")?.getAttribute("aria-label")).toBe("Files 6 found");
    expect(chip(host, "all")?.getAttribute("aria-label")).toMatch(/^All \d+ found$/);
    const chosen = rows(host).find((r) => r.getAttribute("aria-selected") === "true");
    expect(chosen?.id).toBe(field.getAttribute("aria-activedescendant"));
    key(field, "ArrowDown");
    const next = rows(host).find((r) => r.getAttribute("aria-selected") === "true");
    expect(next?.id).not.toBe(chosen?.id);
    expect(field.getAttribute("aria-activedescendant")).toBe(next?.id);
    expect(host.querySelector("[data-part=foot] output")?.textContent).toMatch(/results$/);
    chip(host, "files.files")?.click();
    // Narrowed, All shows no count: it would be Files' alone.
    expect(chip(host, "all")?.getAttribute("aria-label")).toBe("All");
    expect(chip(host, "all")?.querySelector("span[aria-hidden]")).toBeNull();
  });

  it("runs the chosen row on Enter, and a row on a click", async () => {
    const { host, opener, field } = mount();
    opener.click();
    type(field, "new conv");
    await wait(120);
    answerFiles([]);
    answerConversations([]);
    await wait(0);
    key(field, "Enter");
    await wait(0);
    expect(h.ran).toEqual(["papote.conversation.new"]);
    expect(palette.paletteOpen()).toBe(false);
    opener.click();
    const reveal = rows(host).find((r) => r.dataset.row === "commands:files.reveal");
    reveal?.click();
    await wait(0);
    expect(h.ran.at(-1)).toBe("files.reveal");
  });

  it("goes to the next and previous kind with Tab and Shift+Tab, back to All with Backspace, and closes on Esc", () => {
    const { host, opener, field, dialog } = mount();
    opener.focus();
    opener.click();
    key(field, "Tab");
    expect(chip(host, "commands")?.getAttribute("aria-pressed")).toBe("true");
    expect(host.querySelector("[data-part=kind-token]")?.textContent).toContain("Commands");
    key(field, "Tab", true);
    expect(chip(host, "all")?.getAttribute("aria-pressed")).toBe("true");
    chip(host, "settings")?.click();
    expect(palette.paletteNarrowed()).toBe("settings");
    expect(document.activeElement).toBe(field);
    key(field, "Backspace");
    expect(palette.paletteNarrowed()).toBeNull();
    dialog.dispatchEvent(new Event("cancel", { cancelable: true }));
    expect(dialog.open).toBe(false);
    expect(document.activeElement).toBe(opener);
  });

  it("narrows to a kind from its Show all, kept when Best match took all its rows", async () => {
    const { host, opener, field } = mount();
    opener.click();
    await typeAndAnswer(field, "rs");
    const all = host.querySelector<HTMLButtonElement>("[data-section=kind][data-kind='files.files'] [data-action=show-all]");
    expect(all?.textContent).toBe("Show all 6");
    all?.click();
    expect(palette.paletteNarrowed()).toBe("files.files");
    expect(pending("plugin.search").at(-1)?.params.limit).toBe(100);
  });

  it("says nothing was found, and what was searched", async () => {
    const { host, opener, field } = mount();
    opener.click();
    type(field, "qqq");
    await wait(120);
    answerFiles([]);
    answerConversations([]);
    await wait(0);
    expect(note(host, "nothing")?.textContent).toContain("Nothing matches “qqq”.");
    // The workspace by its name, not its slug; the field says it too.
    expect(note(host, "nothing")?.textContent).toContain("in Dev bench.");
    expect(field.placeholder).toBe("Search Dev bench, or run a command");
  });

  it("says which kind did not answer in time, and Try again asks it again", async () => {
    const { host, opener, field } = mount();
    opener.click();
    type(field, "zz");
    await wait(120);
    expect(note(host, "searching")).not.toBeNull();
    // Still searched: "…" shown, and said; the count so far, then "…".
    expect(chip(host, "files.files")?.getAttribute("aria-label")).toBe("Files … still searching");
    expect(chip(host, "all")?.textContent).toMatch(/^All\d+…$/);
    expect(chip(host, "all")?.getAttribute("aria-label")).toMatch(/^All \d+… found so far, still searching$/);
    answerConversations([]);
    await wait(1500);
    expect(chip(host, "files.files")?.getAttribute("aria-label")).toBe("Files, nothing found");
    const missing = note(host, "missing");
    expect(missing?.textContent).toContain("Files did not answer in time");
    const before = pending("plugin.search").length;
    missing?.querySelector<HTMLButtonElement>("[data-action=retry]")?.click();
    expect(pending("plugin.search")).toHaveLength(before + 1);
  });

  it("says when it is not connected", () => {
    client.setStatus({ kind: "closed" });
    const { host, opener } = mount();
    opener.click();
    expect(note(host, "offline")?.textContent).toContain("Not connected.");
  });
});
