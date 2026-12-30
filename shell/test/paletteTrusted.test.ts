// @vitest-environment jsdom
// The header search's presses once plugin code ran in the window (ui/lib/trustedPress.ts): a
// script's click on a row or on Recent's Clear, its Enter and a result's own shortcut run nothing;
// the person's own do, with the document's guard on the palette's dialog, a press zone (typing,
// Enter settling a list still drawn, Recent's Clear). jsdom makes no trusted event:
// `trustEventsForTests` says which dispatched events stand for the person's.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { inPressZone, trustEventsForTests } from "../src/api/trustedInput";
import { notePluginCodeRan, resetPluginCodeRanForTests } from "../src/state/pageViews";
import { guardZonePresses } from "../src/ui/lib/trustedPress";
import { h, pending, resetSeen } from "./paletteMocks";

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
const { Palette } = await import("../src/ui/keys/Palette");

/** The events the person makes; any other dispatched event is a script's. */
const persons = new WeakSet<Event>();
let dispose: (() => void) | undefined;
let guard: AbortController | null = null;

beforeEach(() => {
  palette.closePalette();
  resetSeen();
  localStorage.clear();
  trustEventsForTests((e) => persons.has(e), () => 1000);
});
afterEach(() => {
  guard?.abort();
  guard = null;
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  resetPluginCodeRanForTests();
  trustEventsForTests(null);
});

function mount() {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(Palette, {}), host);
  const field = host.querySelector<HTMLInputElement>("input[role=combobox]");
  if (field === null) throw new Error("no field");
  return { host, field };
}

const wait = async (ms: number) => { await vi.advanceTimersByTimeAsync(ms); };
const theirs = <E extends Event>(e: E): E => { persons.add(e); return e; };
const keyEvent = (key: string, altKey = false) => new KeyboardEvent("keydown", { key, altKey, bubbles: true, cancelable: true });
const click = () => new MouseEvent("click", { bubbles: true, cancelable: true });
const row = (host: Element, name: string) => host.querySelector<HTMLElement>(`[data-row='${name}']`);

/** The person types `text`: a key, then the field's input. */
function typeTheirs(field: HTMLInputElement, text: string) {
  field.dispatchEvent(theirs(keyEvent(text.slice(-1))));
  field.value = text;
  field.dispatchEvent(theirs(new InputEvent("input", { bubbles: true })));
}

/** Files answers a result with its own key (`Alt+Enter`) that opens a route. */
async function answerWithShortcut() {
  await wait(120);
  const a = pending("plugin.search").at(-1);
  a?.resolve({ value: { seq: a.params.seq, results: [{ id: "x", title: "Main x", action: { route: "/w/dev/files" }, shortcut: "Alt+Enter" }] } });
  await wait(0);
}

function noteRecent() {
  recent.recordRecent("dev", {
    key: "commands\npapote.shortcuts", kind: "commands", title: "Keyboard shortcuts", mark: null, rank: 4, detail: null, snippet: null, icon: null,
    state: null, when: null, keys: null, secondary: false, ref: { type: "command", command: "papote.shortcuts" },
  });
}

describe("the header search once plugin code ran", () => {
  it("is a press zone", () => {
    const { host, field } = mount();
    expect(inPressZone(field)).toBe(true);
    expect(host.querySelector("dialog")?.hasAttribute("data-palette")).toBe(true);
  });

  it("runs nothing for a script's click on a row or on Clear, its Enter, or a result's shortcut", async () => {
    noteRecent();
    notePluginCodeRan();
    const { host, field } = mount();
    palette.openPalette();
    row(host, "commands:files.reveal")?.click();
    host.querySelector<HTMLElement>("[data-action=clear-recent]")?.click();
    field.dispatchEvent(keyEvent("Enter"));
    await wait(0);
    expect(h.ran).toEqual([]);
    expect(recent.recentOf("dev")).toHaveLength(1);
    expect(palette.paletteOpen()).toBe(true);
    palette.setPaletteQuery("main");
    await answerWithShortcut();
    expect(row(host, "files.files:x")).not.toBeNull();
    field.dispatchEvent(keyEvent("Enter", true));
    await wait(0);
    expect(h.navigated).toEqual([]);
    expect(palette.paletteOpen()).toBe(true);
  });

  it("asks a missing kind again only on the person's press of its Retry, then gives the field its focus back", async () => {
    notePluginCodeRan();
    const { host, field } = mount();
    palette.openPalette();
    palette.setPaletteQuery("zz");
    await wait(120);
    pending("conversation.search").at(-1)?.resolve({ results: [], total: 0 });
    await wait(1500);
    const retry = host.querySelector<HTMLElement>("[data-action=retry]");
    const before = pending("plugin.search").length;
    retry?.click();
    await wait(0);
    expect(pending("plugin.search")).toHaveLength(before);
    retry?.dispatchEvent(theirs(click()));
    await wait(0);
    expect(pending("plugin.search")).toHaveLength(before + 1);
    expect(document.activeElement).toBe(field);
  });

  it("runs the person's own, the document's guard on: Enter settling a list still drawn, a row's click, a shortcut, Recent's Clear", async () => {
    notePluginCodeRan();
    guard = new AbortController();
    guardZonePresses(guard.signal);
    const { host, field } = mount();
    palette.openPalette();
    // A script's Enter, away from any press of the person's, is dropped before the field hears it.
    field.dispatchEvent(keyEvent("Enter"));
    await wait(0);
    expect(h.ran).toEqual([]);
    expect(palette.paletteOpen()).toBe(true);
    // Typed, then Enter at once: the list is settled as drawn, and its row runs.
    typeTheirs(field, "new conv");
    expect(palette.paletteQuery()).toBe("new conv");
    field.dispatchEvent(theirs(keyEvent("Enter")));
    await wait(0);
    expect(h.ran).toEqual(["papote.conversation.new"]);
    expect(palette.paletteOpen()).toBe(false);
    palette.openPalette();
    row(host, "commands:files.reveal")?.dispatchEvent(theirs(click()));
    await wait(0);
    expect(h.ran.at(-1)).toBe("files.reveal");
    palette.openPalette();
    typeTheirs(field, "main");
    await answerWithShortcut();
    field.dispatchEvent(theirs(keyEvent("Enter", true)));
    await wait(0);
    expect(h.navigated).toEqual(["/w/dev/files"]);
    // Recent holds what ran; its Clear empties it, the search open and the field focused.
    palette.openPalette();
    const clear = host.querySelector<HTMLElement>("[data-action=clear-recent]");
    expect(recent.recentOf("dev").length).toBeGreaterThan(0);
    clear?.focus();
    clear?.dispatchEvent(theirs(click()));
    await wait(0);
    expect(recent.recentOf("dev")).toEqual([]);
    expect(palette.paletteOpen()).toBe(true);
    expect(host.querySelector("[data-section=recent]")).toBeNull();
    expect(document.activeElement).toBe(field);
  });
});
