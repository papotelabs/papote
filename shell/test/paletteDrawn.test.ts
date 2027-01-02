// @vitest-environment jsdom
// The header search drawn (ui/keys/Palette.tsx, PaletteKinds, PaletteList, PaletteRow,
// PaletteNotes, PaletteOpener): the opener opens it, the kinds are toggle buttons named with their
// count, the field drives the listbox (↑↓, Enter, Tab and Shift+Tab, Backspace, Esc), "Show all"
// narrows, and the notes say nothing found, a kind that did not answer (with Retry), and not
// connected; a press that removes what was pressed gives the field its focus back; rows that
// come late for a section shown are drawn in one continuing it, at the end.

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
const recent = await import("../src/state/searchRecent");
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
/** A chip's name as a screen reader gets it: no aria-label, its words in order (flex items, so spaced). */
const chipName = (host: Element, kind: string) => {
  const c = chip(host, kind);
  if (c?.hasAttribute("aria-label") !== false) return null;
  return [...c.children].map((x) => x.textContent.trim()).filter((t) => t !== "").join(" ");
};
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
  it("opens from the search icon, named and titled as before, with the field focused", () => {
    const { opener, dialog, field } = mount();
    expect(opener.getAttribute("aria-label")).toBe("Search or run a command");
    expect(opener.title).toMatch(/^Search or run a command \(.+K\)$/);
    // The icon alone: no word nor key cap beside it, at any width.
    expect(opener.textContent.trim()).toBe("");
    expect(opener.querySelector("kbd")).toBeNull();
    expect(opener.querySelector("svg")).not.toBeNull();
    expect(opener.getAttribute("aria-haspopup")).toBe("dialog");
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
    // Each chip is named by its own words, the visible ones first: "Files 6", then "found" for screen readers.
    expect(chipName(host, "files.files")).toBe("Files 6 found");
    expect(chipName(host, "all")).toMatch(/^All \d+ found$/);
    // A kind with nothing: no "0", dimmed by its colour, said.
    expect(chipName(host, "workspaces")).toBe("Workspaces nothing found");
    expect(chip(host, "workspaces")?.querySelector("[data-part=count]")).toBeNull();
    expect(chip(host, "workspaces")?.className).toContain("text-muted");
    expect(chip(host, "workspaces")?.className).not.toContain("opacity-55");
    const chosen = rows(host).find((r) => r.getAttribute("aria-selected") === "true");
    expect(chosen?.id).toBe(field.getAttribute("aria-activedescendant"));
    key(field, "ArrowDown");
    const next = rows(host).find((r) => r.getAttribute("aria-selected") === "true");
    expect(next?.id).not.toBe(chosen?.id);
    expect(field.getAttribute("aria-activedescendant")).toBe(next?.id);
    expect(host.querySelector("[data-part=foot] output")?.textContent).toMatch(/results$/);
    chip(host, "files.files")?.click();
    // Narrowed, All shows no count: it would be Files' alone.
    expect(chipName(host, "all")).toBe("All");
    expect(chip(host, "all")?.querySelector("[data-part=count]")).toBeNull();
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
    expect(all?.textContent).toBe("Show all 6 ›");
    // The pointer's way to the kind: out of the listbox's tree (Tab and the chips are the keys' way).
    expect(all?.getAttribute("aria-hidden")).toBe("true");
    expect(all?.getAttribute("tabindex")).toBe("-1");
    // A press may focus it; it goes as the list narrows, and the field has the focus back.
    all?.focus();
    all?.click();
    expect(palette.paletteNarrowed()).toBe("files.files");
    await wait(palette.SETTLE_MS);
    expect(all?.isConnected).toBe(false);
    expect(document.activeElement).toBe(field);
    expect(pending("plugin.search").at(-1)?.params.limit).toBe(50);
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

  it("says which kind did not answer in time, and Retry asks it again", async () => {
    const { host, opener, field } = mount();
    opener.click();
    type(field, "zz");
    await wait(120);
    expect(note(host, "searching")).not.toBeNull();
    // Still searched: "…" shown, and said; the count so far, then "…".
    expect(chipName(host, "files.files")).toBe("Files … still searching");
    expect(chipName(host, "all")).toMatch(/^All \d+… found so far, still searching$/);
    expect(note(host, "searching")?.textContent).toContain("Conversations");
    answerConversations([]);
    await wait(0);
    // The note follows what is still searched (the spinner's label is not drawn once).
    expect(note(host, "searching")?.textContent).toBe("Still searching Files…");
    await wait(1500);
    // Not answered is not "nothing found".
    expect(chipName(host, "files.files")).toBe("Files did not answer in time");
    const missing = note(host, "missing");
    expect(missing?.textContent).toContain("Files did not answer in time");
    // Narrowed to it: only that it is missing, never that nothing matches; ↵ runs nothing, so no ↵ hint.
    chip(host, "files.files")?.click();
    await wait(1500);
    expect(note(host, "nothing")).toBeNull();
    expect(note(host, "missing")).not.toBeNull();
    expect(host.querySelector("[data-part=foot]")?.textContent).not.toContain("open");
    expect(chipName(host, "files.files")).toBe("Files did not answer in time");
    const before = pending("plugin.search").length;
    const retry = note(host, "missing")?.querySelector<HTMLButtonElement>("[data-action=retry]");
    expect(retry?.textContent).toBe("Retry");
    retry?.focus();
    retry?.click();
    expect(pending("plugin.search")).toHaveLength(before + 1);
    // Asked again, its note goes with the button pressed: the field has the focus back.
    expect(retry?.isConnected).toBe(false);
    expect(document.activeElement).toBe(field);
  });

  it("draws rows that come late for a section shown in one continuing it, at the end, so no row moves", async () => {
    // Conversations of another workspace, found by their titles at once; Best match takes three.
    setHome({ status: "ready", conversations: Object.fromEntries(["one", "two", "three", "four"].map((n) => [n, conv(n, `Main ${n}`, "other")])) });
    const { host, opener, field } = mount();
    opener.click();
    type(field, "main");
    await wait(120);
    answerFiles(["main.rs"]);
    expect(host.querySelector("[data-section=kind][data-kind=conversations]")).not.toBeNull();
    // The settle time passes before the server's search answers: the list shown stays in place.
    await wait(palette.SETTLE_MS);
    const before = rows(host).map((r) => r.dataset.row);
    answerConversations([{ id: "c5", title: "Other", snippet: { text: "the main one", start: 4, end: 8 } }]);
    await wait(0);
    expect(rows(host).map((r) => r.dataset.row).slice(0, before.length)).toEqual(before);
    const more = host.querySelector<HTMLElement>("[data-continues]");
    expect(more?.dataset.continues).toBe("kind:conversations");
    expect(more?.querySelector("[id^=palette-head]")?.textContent).toBe("Conversations, continued");
    expect(more?.querySelector("[data-row='conversations:c5']")).not.toBeNull();
    // The last group of the list, labelled by its heading.
    expect(host.querySelector("#palette-list")?.lastElementChild).toBe(more);
    expect(more?.getAttribute("aria-labelledby")).toBe(more?.querySelector("[id^=palette-head]")?.id);
  });

  it("holds only options in the listbox: Recent's Clear is one, reached with the arrows and run with Enter", async () => {
    recent.recordRecent("dev", {
      key: "settings\nappearance", kind: "settings", title: "Theme", mark: null, rank: 4, detail: "Settings › Papote › Appearance", snippet: null, icon: "settings",
      state: null, when: null, keys: null, secondary: false, ref: { type: "settings", page: "papote/appearance", plugin: null, anchor: null },
    });
    // A command in Recent is in the empty field's Commands too: Clear must not leave it under Recent.
    recent.recordRecent("dev", {
      key: "commands\npapote.shortcuts", kind: "commands", title: "Keyboard shortcuts", mark: null, rank: 4, detail: null, snippet: null, icon: null,
      state: null, when: null, keys: null, secondary: false, ref: { type: "command", command: "papote.shortcuts" },
    }, 0);
    const { host, opener, field } = mount();
    opener.click();
    const list = host.querySelector("#palette-list");
    // A Settings row's place already says Settings: no "Settings ·" before it.
    expect(list?.querySelector("[data-row='settings:appearance']")?.textContent).toContain("ThemeSettings › Papote › Appearance");
    expect(list?.querySelector("[data-row='settings:appearance']")?.textContent).not.toContain("Settings ·");
    // What may be pressed in the listbox is an option, or hidden from assistive software.
    expect([...(list?.querySelectorAll("button") ?? [])].every((b) => b.getAttribute("aria-hidden") === "true")).toBe(true);
    const clear = list?.querySelector<HTMLElement>("[data-action=clear-recent]");
    expect(clear?.getAttribute("role")).toBe("option");
    expect(clear?.closest("[role=group]")?.getAttribute("data-section")).toBe("recent");
    key(field, "ArrowUp");
    expect(field.getAttribute("aria-activedescendant")).toBe(clear?.id);
    expect(clear?.getAttribute("aria-selected")).toBe("true");
    key(field, "Enter");
    await wait(0);
    expect(recent.recentOf("dev")).toEqual([]);
    expect(palette.paletteOpen()).toBe(true);
    expect(host.querySelector("[data-section=recent]")).toBeNull();
  });

  it("marks the query in a provider row's detail, and shows ↵ only when Enter runs something", async () => {
    const { host, opener, field } = mount();
    opener.click();
    type(field, "main");
    await wait(120);
    const a = pending("plugin.search").at(-1);
    a?.resolve({ value: { seq: a.params.seq, results: [{ id: "n", title: "Notes", detail: "docs · where the main file is", target: "file:n" }] } });
    answerConversations([]);
    await wait(0);
    const marked = host.querySelector("[data-row='files.files:n'] mark");
    expect(marked?.textContent).toBe("main");
    expect(marked?.parentElement?.textContent).toBe("docs · where the main file is");
    type(field, "qqq");
    await wait(120);
    answerFiles([]);
    answerConversations([]);
    await wait(0);
    // Only "Ask in a new conversation" to look further: Enter runs nothing, so no ↵ hint.
    expect(host.querySelector("[data-section=further]")?.textContent).toContain("Ask in a new conversation");
    expect(palette.paletteSelected()).toBeNull();
    expect(host.querySelector("[data-part=foot]")?.textContent).not.toContain("↵");
  });

  it("narrowed to a kind that did not answer but shows rows kept from All, counts them in the footer, never “without” it", async () => {
    const { host, opener, field } = mount();
    opener.click();
    type(field, "main");
    await wait(120);
    answerFiles(["main.rs", "domain.rs"], 30);
    answerConversations([]);
    await wait(0);
    chip(host, "files.files")?.click();
    await wait(1500);
    // The rows, then Files' Retry, an option of the list too.
    expect(rows(host).map((r) => r.dataset.row ?? r.dataset.action)).toEqual(["files.files:main.rs", "files.files:domain.rs", "retry"]);
    expect(note(host, "listed")?.textContent).toContain("Showing the first 2 of 32");
    expect(note(host, "missing")?.textContent).toContain("Files did not answer in time");
    expect(host.querySelector("[data-part=foot] output")?.textContent).toBe("32 results");
  });

  it("draws a command run from the search once on the empty field: under Recent with its time, not again under Commands", async () => {
    const { host, opener, field } = mount();
    opener.click();
    rows(host).find((r) => r.dataset.row === "commands:files.reveal")?.click();
    await wait(0);
    opener.click();
    const drawn = rows(host);
    expect(drawn.filter((r) => r.dataset.row === "commands:files.reveal")).toHaveLength(1);
    expect(host.querySelector("[data-section=commands] [data-row='commands:files.reveal']")).toBeNull();
    // The row drawn is Recent's, with its time.
    expect(palette.paletteRows().find((r) => r.key === "commands\nfiles.reveal")?.when).not.toBeNull();
    expect(new Set(drawn.map((r) => r.id)).size).toBe(drawn.length);
    expect(drawn.filter((r) => r.getAttribute("aria-selected") === "true")).toHaveLength(1);
    // The arrows walk every option once (Recent's Clear included) and come back.
    const options = host.querySelectorAll("#palette-list [role=option]").length;
    const seen = new Set<string | null>();
    for (let i = 0; i < options; i += 1) {
      key(field, "ArrowDown");
      seen.add(field.getAttribute("aria-activedescendant"));
    }
    expect(seen.size).toBe(options);
  });

  it("says when it is not connected", () => {
    client.setStatus({ kind: "closed" });
    const { host, opener } = mount();
    opener.click();
    expect(note(host, "offline")?.textContent).toContain("Not connected.");
  });
});
