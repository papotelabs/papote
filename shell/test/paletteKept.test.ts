// @vitest-environment jsdom
// What the header search keeps for the person (state/palette.ts, paletteResults.ts): Enter during a
// new text's settle runs only the row they saw selected, its default included; and a Recent
// conversation is drawn as it is now, its words for one without a title and the workspace it moved to.

import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { Hit } from "../src/keys/searchHits";
import { titleOrUntitled } from "../src/state/conversationStrings";
import { answerConversations, answerFiles, conv, h, resetSeen, setHome } from "./paletteMocks";

vi.mock("../src/state/client", async () => (await import("./paletteMocks")).clientMock());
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

beforeAll(() => { vi.useFakeTimers(); });
afterAll(() => { vi.useRealTimers(); });

const palette = await import("../src/state/palette");
const run = await import("../src/state/paletteRun");
const recent = await import("../src/state/searchRecent");

const wait = async (ms: number) => { await vi.advanceTimersByTimeAsync(ms); };

beforeEach(() => {
  palette.closePalette();
  resetSeen();
  localStorage.clear();
  recent.clearRecent("dev");
});

async function shown(text: string, conversations: { id: string; title: string }[] = []) {
  palette.openPalette();
  palette.setPaletteQuery(text);
  await wait(120);
  answerFiles(["main.rs"]);
  answerConversations(conversations);
  await wait(0);
  expect(palette.paletteLayout().query).toBe(text);
}

describe("Enter while a new text settles, nothing chosen", () => {
  it("runs nothing when the default row shown is not in the new list, and the new list's own on the next Enter", async () => {
    await shown("main");
    const seen = palette.paletteSelected()?.key;
    expect(seen).toBeDefined();
    palette.setPaletteQuery("keyboard");
    // Held: the list of "main" stays on screen, its default row drawn selected.
    expect(palette.paletteLayout().query).toBe("main");
    expect(palette.paletteSelected()?.key).toBe(seen);
    expect(palette.settleForEnter()).toBeNull();
    expect(palette.paletteLayout().query).toBe("keyboard");
    // Now the person sees the new list and its default: Enter runs it.
    const next = palette.paletteSelected();
    expect(next).not.toBeNull();
    expect(palette.settleForEnter()?.key).toBe(next?.key);
    expect(h.ran).toEqual([]);
  });

  it("runs the default row shown when the new list holds it, though another would come first there", async () => {
    // The conversation found by its title comes first; asked again, its title stands in at once.
    await shown("main", [{ id: "c1", title: "Main thing" }]);
    const seen = palette.paletteSelected()?.key;
    expect(seen).toBe("conversations\nc1");
    palette.setPaletteQuery("in");
    expect(palette.paletteLayout().query).toBe("main");
    expect(palette.settleForEnter()?.key).toBe(seen);
    expect(palette.paletteLayout().query).toBe("in");
    expect(palette.paletteRows()[0]?.key).not.toBe(seen);
    expect(palette.paletteSelected()?.key).toBe(seen);
  });
});

describe("a Recent conversation", () => {
  const opened = (over: Partial<Hit> = {}): Hit => ({
    key: "conversations\nc2", kind: "conversations", title: "First words", mark: null, rank: 1, detail: "Home", snippet: null, icon: null,
    state: "done", when: null, keys: null, secondary: false, ref: { type: "conversation", id: "c2", workspace: null }, ...over,
  });
  const recentRow = () => palette.paletteRows().find((r) => r.key === "conversations\nc2");

  it("keeps its words for an untitled one, as the search by name does", async () => {
    await run.runHit(opened({ ref: { type: "conversation", id: "c2", workspace: "dev" } }));
    setHome({ status: "ready", conversations: { c2: conv("c2", "", "dev") } });
    palette.openPalette();
    expect(recentRow()?.title).toBe(titleOrUntitled(""));
    expect(recentRow()?.title).not.toBe("");
  });

  it("opens where it is now when it moved, and where it was saved while its list is not read", async () => {
    await run.runHit(opened());
    expect(h.navigated.at(-1)).toBe("/?c=c2");
    // Not read yet: as saved.
    setHome({ status: "loading", conversations: {} });
    palette.openPalette();
    expect(recentRow()?.ref).toEqual({ type: "conversation", id: "c2", workspace: null });
    palette.closePalette();
    // Moved from Home into another workspace: its place and its address follow.
    setHome({ status: "ready", conversations: { c2: conv("c2", "First words", "other") } });
    palette.openPalette();
    expect(recentRow()?.ref).toEqual({ type: "conversation", id: "c2", workspace: "other" });
    expect(recentRow()?.detail).toBe("Other place");
    const row = recentRow();
    if (row) await run.runHit(row);
    expect(h.navigated.at(-1)).toMatch(/^\/w\/other/);
    // Noted again where it is now.
    expect(recent.recentOf("dev")[0]?.ref).toEqual({ type: "conversation", id: "c2", workspace: "other" });
  });
});
