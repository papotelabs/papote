// @vitest-environment jsdom
// The header search's state (state/palette.ts, paletteSources.ts, paletteResults.ts, paletteRun.ts):
// a text asks the providers and the conversations after the pause; the list waits for them, or the
// settle time, then a late answer goes below; narrowing asks only that kind, with 100 rows; a kind
// that did not answer is asked again; not connected, Papote's own things still answer; and running
// a row opens it and notes it in Recent.

import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { Hit } from "../src/keys/searchHits";
import { answerConversations, answerFiles, h, pending, resetSeen } from "./paletteMocks";

vi.mock("../src/state/client", async () => (await import("./paletteMocks")).clientMock());
vi.mock("../src/state/keymap", async () => (await import("./paletteMocks")).keymapMock());
vi.mock("../src/ui/settings/settingsSearchIndex", async () => (await import("./paletteMocks")).settingsIndexMock());
vi.mock("../src/state/experimental", () => ({ pageGates: () => ({ mcpServers: false, connectedAccounts: false }) }));
vi.mock("../src/state/locale", () => ({ currentLocale: () => null }));
vi.mock("../src/state/serverStorage", () => ({ serverKeyPrefix: (name: string) => `papote.${name}.` }));
vi.mock("../src/state/drafts", async () => (await import("./paletteMocks")).draftsMock());
vi.mock("../src/state/router", async () => (await import("./paletteMocks")).routerMock());
vi.mock("../src/state/shellMenu", async () => (await import("./paletteMocks")).shellMenuMock());
vi.mock("../src/state/statusLink", () => ({ statusLinkRoute: (r: string) => (r.startsWith("/") ? r : null) }));
vi.mock("../src/state/toasts", async () => (await import("./paletteMocks")).toastsMock());

beforeAll(() => { vi.useFakeTimers(); });
afterAll(() => { vi.useRealTimers(); });

const palette = await import("../src/state/palette");
const run = await import("../src/state/paletteRun");
const recent = await import("../src/state/searchRecent");
const client = (await import("../src/state/client")) as unknown as { setStatus: (s: { kind: string }) => void };
const keymap = (await import("../src/state/keymap")) as unknown as { keyPlace: () => { workspace: string | null }; setKeyPlace: (p: unknown) => void };

const wait = async (ms: number) => { await vi.advanceTimersByTimeAsync(ms); };
const shownKeys = () => palette.paletteLayout().sections.map((s) => [s.type, s.hits.map((x) => x.key.split("\n")[1])]);

beforeEach(() => {
  palette.closePalette();
  client.setStatus({ kind: "ready" });
  resetSeen();
  localStorage.clear();
  recent.clearRecent("dev");
});

describe("the header search", () => {
  it("asks the providers and the conversations after the pause, and ranks Best match across kinds", async () => {
    palette.openPalette();
    palette.setPaletteQuery("main");
    expect(h.asks).toEqual([]);
    await wait(120);
    expect(pending("plugin.search")[0]?.params).toMatchObject({ workspace: "dev", plugin: "files", provider: "files", query: "main", limit: 8 });
    expect(pending("conversation.search")[0]?.params).toEqual({ workspace: "dev", query: "main", limit: 8 });
    answerFiles(["main.rs", "domain.rs"], 4);
    answerConversations([{ id: "c1", title: "Main thing" }, { id: "c2", title: "Other", snippet: { text: "the main one", start: 4, end: 8 } }], 2);
    await wait(0);
    // Title matches of every kind by how well they match; then the rest of each kind, in kind order.
    expect(shownKeys()).toEqual([
      ["best", ["c1", "main.rs", "workspace/folder#own-folder"]],
      ["kind", ["files.reveal"]],
      ["kind", ["c2"]],
      ["kind", ["domain.rs"]],
    ]);
    expect(palette.paletteLayout().sections.find((s) => s.kind === "files.files")?.showAll).toBe(6);
    expect(palette.paletteFound().get("files.files")?.total).toBe(6);
    expect(palette.paletteSelected()?.key).toBe("conversations\nc1");
  });

  it("keeps the list until all answered or the settle time, then puts a late answer below without moving the selection", async () => {
    palette.openPalette();
    palette.setPaletteQuery("main");
    await wait(120);
    answerConversations([{ id: "c1", title: "Main thing" }]);
    await wait(0);
    expect(palette.paletteLayout().query).toBe("");
    await wait(palette.SETTLE_MS);
    expect(palette.paletteLayout().query).toBe("main");
    expect(palette.paletteFound().get("files.files")?.status).toBe("waiting");
    palette.movePaletteSelection(1);
    const chosen = palette.paletteSelected()?.key;
    answerFiles(["main.rs"]);
    await wait(0);
    expect(shownKeys().at(-1)).toEqual(["kind", ["main.rs"]]);
    expect(palette.paletteSelected()?.key).toBe(chosen);
  });

  it("narrows to a kind asking only it, with 100 rows and no pause; Tab goes round through All", async () => {
    palette.openPalette();
    palette.setPaletteQuery("main");
    await wait(120);
    answerFiles(["main.rs"]);
    answerConversations([]);
    await wait(0);
    h.asks.length = 0;
    palette.narrowPalette("files.files");
    expect(h.asks.map((a) => [a.method, a.params.limit])).toEqual([["plugin.search", 100]]);
    palette.narrowPalette(null);
    expect(h.asks).toHaveLength(1);
    expect(palette.paletteNarrowed()).toBeNull();
    palette.narrowPaletteBy(1);
    expect(palette.paletteNarrowed()).toBe("commands");
    palette.narrowPaletteBy(-1);
    palette.narrowPaletteBy(-1);
    expect(palette.paletteNarrowed()).toBe("settings");
  });

  it("says which kind did not answer in time, and asks it again", async () => {
    palette.openPalette();
    palette.setPaletteQuery("zz");
    await wait(120);
    answerConversations([]);
    await wait(1500);
    expect(palette.paletteFound().get("files.files")?.status).toBe("timeout");
    const before = pending("plugin.search").length;
    palette.retryPaletteKind("files.files");
    expect(pending("plugin.search")).toHaveLength(before + 1);
    answerFiles(["zz.rs"]);
    await wait(0);
    expect(palette.paletteFound().get("files.files")?.status).toBe("ready");
  });

  it("not connected, searches Papote's own commands, the titles this window holds and Settings, and asks nothing", async () => {
    client.setStatus({ kind: "closed" });
    h.held = { c1: { id: "c1", title: "Main thing", state: "done", updatedAt: 5, agent: "a" }, c2: null };
    palette.openPalette();
    palette.setPaletteQuery("main");
    await wait(palette.SETTLE_MS);
    expect(h.asks).toEqual([]);
    expect(palette.paletteFound().get("files.files")?.status).toBe("offline");
    expect(palette.paletteFound().get("commands")?.hits).toEqual([]);
    expect(shownKeys()).toEqual([["best", ["c1", "workspace/folder#own-folder"]]]);
  });

  it("shows one row when a command and the Settings page it opens both match", () => {
    palette.openPalette();
    palette.setPaletteQuery("keyboard");
    expect(palette.paletteFound().get("commands")?.hits.map((x) => x.title)).toEqual(["Keyboard shortcuts"]);
    expect(palette.paletteFound().get("settings")?.hits).toEqual([]);
  });

  it("starts over when the workspace changes", async () => {
    palette.openPalette();
    palette.setPaletteQuery("main");
    palette.narrowPalette("commands");
    keymap.setKeyPlace({ ...keymap.keyPlace(), workspace: "other" });
    await wait(0);
    expect(palette.paletteNarrowed()).toBeNull();
    keymap.setKeyPlace({ ...keymap.keyPlace(), workspace: "dev" });
  });

  it("ignores a search.update of another workspace", async () => {
    palette.openPalette();
    palette.setPaletteQuery("x");
    await wait(120);
    answerFiles(["x.rs"]);
    await wait(0);
    const seq = pending("plugin.search").at(-1)?.params.seq;
    for (const fn of h.events) fn({ name: "search.update", workspace: "other", plugin: "files", data: { seq, id: "x.rs", detail: "elsewhere" } });
    expect(palette.paletteFound().get("files.files")?.hits[0]?.detail).toBeNull();
    for (const fn of h.events) fn({ name: "search.update", workspace: "dev", plugin: "files", data: { seq, id: "x.rs", detail: "here" } });
    expect(palette.paletteFound().get("files.files")?.hits[0]?.detail).toBe("here");
  });
});

describe("running a row", () => {
  const row = (over: Partial<Hit>): Hit => ({
    key: "conversations\nc1", kind: "conversations", title: "Main thing", mark: null, rank: 1, detail: null, snippet: null, icon: null, state: "done",
    when: null, keys: null, secondary: false, ref: { type: "conversation", id: "c1" }, ...over,
  });

  it("opens a conversation and a Settings page, and notes both in Recent, newest first", async () => {
    palette.openPalette();
    await run.runHit(row({}));
    expect(h.navigated).toEqual(["/w/dev?c=c1"]);
    expect(palette.paletteOpen()).toBe(false);
    await run.runHit(row({ key: "settings\nf", kind: "settings", title: "Folder", ref: { type: "settings", page: "workspace/folder", plugin: null, anchor: "own folder" } }));
    expect(h.navigated.at(-1)).toBe("/settings/workspace/folder?ws=dev#own%20folder");
    expect(recent.recentOf("dev").map((e) => e.key)).toEqual(["settings\nf", "conversations\nc1"]);
    palette.openPalette();
    expect(shownKeys()[0]).toEqual(["recent", ["f", "c1"]]);
  });

  it("drops a Recent conversation that was deleted", async () => {
    await run.runHit(row({}));
    h.held = { c1: null };
    palette.openPalette();
    expect(recent.recentOf("dev")).toEqual([]);
  });

  it("runs a command, and Ask puts the text in a new conversation's draft without sending it", async () => {
    palette.openPalette();
    await run.runHit(row({ key: "commands\npapote.conversation.new", kind: "commands", ref: { type: "command", command: "papote.conversation.new" } }));
    expect(h.ran).toEqual(["papote.conversation.new"]);
    await run.runHit(row({ key: "ask\n", kind: "ask", secondary: true, ref: { type: "ask", text: "how do I" } }));
    expect(h.drafts).toEqual([["c9", "how do I"]]);
    expect(h.navigated.at(-1)).toBe("/w/dev?c=c9");
    expect(pending("conversation.send")).toEqual([]);
  });

  it("runs a result's route or command, and says what it cannot run", async () => {
    const base = { key: "files.files\nr", id: "r", provider: "files.files", plugin: "files", group: "Files", title: "r", detail: null, icon: null, target: null, score: 0, secondary: false, shortcut: null };
    expect(await run.runResult({ ...base, action: { route: "/w/dev/wiki" } })).toBe(true);
    expect(h.navigated).toEqual(["/w/dev/wiki"]);
    await run.runResult({ ...base, action: { command: "open", args: {} } });
    expect(h.ran).toEqual(["files.open"]);
    expect(await run.runResult({ ...base, action: { command: "nope", args: {} } })).toBe(false);
    await run.runResult({ ...base, action: { route: "https://evil.example" } });
    expect(h.toasts).toEqual(["Files has no command “nope”.", "Files gave an address Papote cannot open."]);
  });
});
