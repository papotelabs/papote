// @vitest-environment jsdom
// The Ctrl K palette finds workspaces and conversations by name (state/paletteNames.ts,
// ui/keys/Palette.tsx): from the lists the shell holds, nothing for an empty query, a few of each,
// the most recently active conversations first; the arrows, the default row and Enter cover them,
// and they lead where the switcher's and the agents menu's rows lead. The shell's own commands say
// no " · Papote" after their title; a plugin's keeps its name.

import type { Conversation } from "@bindings/Conversation";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const h = vi.hoisted(() => ({
  navigated: [] as string[],
  asked: new Set<string | null>(),
  conversations: {},
  workspaces: [{ slug: "diet", name: "Diet" }, { slug: "test", name: "Test bench" }, { slug: "wb", name: "Workbench" }],
}));
const WORKSPACES = h.workspaces;
vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/client")>()),
  workspaces: { status: "ready", error: null, list: h.workspaces },
  useTopic: (name: () => string | null) => () => {
    h.asked.add(name());
    return { status: "ready", error: null, errorCode: null, data: name() === "conversations" ? { conversations: h.conversations } : undefined };
  },
}));
vi.mock("../src/state/router", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/router")>()),
  navigate: (to: string) => { h.navigated.push(to); },
}));

const { setKeyPlace } = await import("../src/state/keymap");
const { closePalette, openPalette, paletteOpen } = await import("../src/state/palette");
const { NAME_LIMIT, nameHref, nameRows } = await import("../src/state/paletteNames");
const { Palette } = await import("../src/ui/keys/Palette");

const conv = (id: string, title: string, workspace: string | null, updatedAt: number) => ({ id, title, workspace, updatedAt }) as Conversation;
const CONVERSATIONS = {
  c_1: conv("c_1", "Bench notes", "test", 10),
  c_2: conv("c_2", "Workbench plan", null, 20),
  c_3: conv("c_3", "", "diet", 5),
  c_4: null,
};

describe("the names the palette finds", () => {
  it("finds nothing for an empty query", () => {
    expect(nameRows("  ", WORKSPACES, CONVERSATIONS)).toEqual({ workspaces: [], conversations: [] });
  });

  it("matches every word, case and accents ignored: workspaces that start with it first, conversations by last activity", () => {
    const found = nameRows("BÉNCH", WORKSPACES, CONVERSATIONS);
    expect(found.workspaces.map((r) => r.title)).toEqual(["Test bench", "Workbench"]);
    expect(nameRows("work", WORKSPACES, undefined).workspaces.map((r) => r.id)).toEqual(["wb"]);
    expect(found.conversations.map((r) => [r.id, r.detail])).toEqual([["c_2", "Outside any workspace"], ["c_1", "Test bench"]]);
    expect(found.conversations[1]?.mark).toEqual({ start: 0, end: 5 });
    // Words apart still match, with nothing to mark; a deleted conversation (null) is never listed.
    expect(nameRows("plan work", WORKSPACES, CONVERSATIONS).conversations).toMatchObject([{ id: "c_2", mark: null }]);
    expect(nameRows("untitled", WORKSPACES, CONVERSATIONS).conversations).toMatchObject([{ id: "c_3", title: "Untitled conversation", detail: "Diet" }]);
  });

  it("keeps a few of each", () => {
    const many = Object.fromEntries(Array.from({ length: 20 }, (_, i) => [`c_${String(i)}`, conv(`c_${String(i)}`, `Note ${String(i)}`, null, i)]));
    const spaces = Array.from({ length: 20 }, (_, i) => ({ slug: `n${String(i)}`, name: `Notes ${String(i)}` }));
    const found = nameRows("note", spaces, many);
    expect(found.workspaces).toHaveLength(NAME_LIMIT);
    expect(found.conversations.map((r) => r.id)).toEqual(["c_19", "c_18", "c_17", "c_16", "c_15", "c_14"]);
  });

  it("leads where the switcher's row and the agents menu's row lead", () => {
    expect(nameHref({ kind: "workspace", id: "test", workspace: "test" }, "/", null)).toBe("/w/test");
    expect(nameHref({ kind: "conversation", id: "c_2", workspace: null }, "/w/test/files", null)).toBe("/?c=c_2");
    // In the workspace on screen: in place, on the tab shown.
    expect(nameHref({ kind: "conversation", id: "c_1", workspace: "test" }, "/w/test/files?rpane=activity", null)).toBe("/w/test/files?c=c_1");
  });
});

describe("the palette, drawn", () => {
  let dispose: (() => void) | undefined;
  beforeAll(() => {
    Element.prototype.scrollIntoView = () => undefined;
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  });
  afterEach(() => { closePalette(); dispose?.(); dispose = undefined; document.body.innerHTML = ""; h.navigated.length = 0; });

  const command = (owner: string, ownerName: string, id: string, title: string) =>
    ({ def: { owner, ownerName, id, title, scope: "global", defaults: [], locked: false, palette: true }, run: () => undefined });
  /** The palette open over Home, with one command of the shell's and one of a plugin's. */
  function opened(): { input: HTMLInputElement; type: (text: string) => void; rows: () => string[] } {
    h.conversations = CONVERSATIONS;
    setKeyPlace({ workspace: null, commands: [command("papote", "Papote", "settings", "Open Settings"), command("files", "Files", "find", "Find in files")], providers: [] });
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(Palette, {}), host);
    openPalette();
    const input = host.querySelector<HTMLInputElement>('[role="combobox"]');
    if (!input) throw new Error("no palette field");
    return {
      input,
      type: (text) => { input.value = text; input.dispatchEvent(new InputEvent("input", { bubbles: true })); },
      rows: () => Array.from(host.querySelectorAll<HTMLElement>('[role="option"]'), (r) => `${r.dataset.row ?? ""} | ${r.textContent}`),
    };
  }
  const key = (el: Element, k: string) => { el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true })); };
  const chosen = (input: HTMLInputElement) => document.getElementById(input.getAttribute("aria-activedescendant") ?? "")?.dataset.row;

  it("lists the commands alone for an empty query, the shell's own without “ · Papote”", () => {
    const { rows } = opened();
    expect(rows()).toEqual(["papote.settings | Open Settings↵", "files.find | Find in files · Files"]);
    expect(document.querySelector("[data-group]")).toBeNull();
    // The conversations' list is read while the palette is open, and given up with it.
    expect(h.asked.has("conversations")).toBe(true);
    closePalette();
    expect(h.asked.has(null)).toBe(true);
  });

  it("adds the Workspaces and Conversations groups for what is typed; the arrows and Enter cover their rows", () => {
    const { input, type, rows } = opened();
    type("bench");
    expect(Array.from(document.querySelectorAll("[data-group]"), (g) => g.querySelector(".pal-group")?.textContent)).toEqual(["Workspaces", "Conversations"]);
    expect(rows()).toEqual([
      "workspace:test | Test bench↵",
      "workspace:wb | Workbench",
      "conversation:c_2 | Workbench plan · Outside any workspace",
      "conversation:c_1 | Bench notes · Test bench",
    ]);
    expect(chosen(input)).toBe("workspace:test");
    key(input, "ArrowUp");
    expect(chosen(input)).toBe("conversation:c_1");
    expect(document.querySelector('[data-row="conversation:c_1"]')?.getAttribute("aria-selected")).toBe("true");
    key(input, "Enter");
    expect(h.navigated).toEqual(["/w/test?c=c_1"]);
    expect(paletteOpen()).toBe(false);
  });

  it("opens a workspace on a click of its row", () => {
    const { type } = opened();
    type("diet");
    document.querySelector<HTMLElement>('[data-row="workspace:diet"]')?.click();
    expect(h.navigated).toEqual(["/w/diet"]);
    expect(paletteOpen()).toBe(false);
  });
});
