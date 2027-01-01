// @vitest-environment jsdom
// The header search open with a text when the page went comes back open with it as the module
// loads (state/palette.ts over paletteDraft.ts), and closing it removes the draft at once.

import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";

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

const KEY = "papote.ui.frame.palette.draft";

beforeAll(() => { vi.useFakeTimers(); });
afterAll(() => {
  vi.useRealTimers();
  localStorage.clear();
});

describe("the header search's draft at load", () => {
  it("opens the palette with its text and kind, then goes when it closes", async () => {
    localStorage.setItem(KEY, JSON.stringify({ text: "main", kind: "files", row: null, workspace: null }));
    const palette = await import("../src/state/palette");
    expect(palette.paletteOpen()).toBe(true);
    expect(palette.paletteQuery()).toBe("main");
    expect(palette.paletteNarrowed()).toBe("files");
    palette.closePalette();
    expect(localStorage.getItem(KEY)).toBeNull();
  });
});
