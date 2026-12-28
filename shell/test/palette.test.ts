// @vitest-environment jsdom
// The header search's state (state/palette.ts, paletteSources.ts, paletteResults.ts, paletteRun.ts):
// a text asks the providers and the conversations after the pause; a first text shows what Papote
// finds itself at once, a new one waits for them, or the settle time, then a late answer goes
// below; narrowing asks only that kind, with 50 rows, keeping what All found while it waits or
// when it fails; a kind that did not answer is asked again; not connected, Papote's own things
// still answer; and running a row opens it and notes it in Recent.

import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { Hit } from "../src/keys/searchHits";
import { answerConversations, answerFiles, conv, h, pending, resetSeen, setHome, setSpaces } from "./paletteMocks";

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
const client = (await import("../src/state/client")) as unknown as { setStatus: (s: { kind: string }) => void };
const keymap = (await import("../src/state/keymap")) as unknown as { keyPlace: () => { workspace: string | null }; setKeyPlace: (p: unknown) => void };

const wait = async (ms: number) => { await vi.advanceTimersByTimeAsync(ms); };
const shownKeys = () => palette.paletteLayout().sections.map((s) => [s.type, s.hits.map((x) => x.key.split("\n")[1])]);

beforeEach(() => {
  palette.closePalette();
  client.setStatus({ kind: "ready" });
  keymap.setKeyPlace({ ...keymap.keyPlace(), workspace: "dev" });
  resetSeen();
  localStorage.clear();
  recent.clearRecent("dev");
});

describe("the header search", () => {
  it("asks the providers and the conversations after the pause, and ranks Best match across kinds", async () => {
    palette.openPalette();
    // A first text is drawn at once; the next one waits for every kind, so Best match is chosen across them.
    palette.setPaletteQuery("ma");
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

  it("never keeps the empty field's list under a first text: what Papote finds itself shows at once, rebuilt whole as kinds answer within the settle time", async () => {
    recent.recordRecent("dev", { key: "commands\npapote.shortcuts", kind: "commands", title: "Keyboard shortcuts", mark: null, rank: 4, detail: null, snippet: null, icon: null, state: null, when: null, keys: null, secondary: false, ref: { type: "command", command: "papote.shortcuts" } });
    palette.openPalette();
    expect(shownKeys().map(([type]) => type)).toEqual(["recent", "commands"]);
    palette.setPaletteQuery("main");
    // The conversation titles this window holds stand in while the server is asked.
    expect(shownKeys()).toEqual([["best", ["c1", "workspace/folder#own-folder", "files.reveal"]]]);
    expect(palette.paletteSelected()?.key).toBe("conversations\nc1");
    await wait(120);
    // A plugin's better title match, within the settle time, enters Best match.
    answerFiles(["main.rs"]);
    await wait(0);
    expect(shownKeys()[0]).toEqual(["best", ["c1", "main.rs", "workspace/folder#own-folder"]]);
    answerConversations([{ id: "c1", title: "Main thing" }]);
    await wait(0);
    expect(shownKeys()).toEqual([["best", ["c1", "main.rs", "workspace/folder#own-folder"]], ["kind", ["files.reveal"]]]);
    expect(palette.paletteSelected()?.key).toBe("conversations\nc1");
  });

  it("after the settle time, puts a plugin's late answer under its kind, Best match kept", async () => {
    palette.openPalette();
    palette.setPaletteQuery("main");
    await wait(120);
    answerConversations([{ id: "c1", title: "Main thing" }]);
    await wait(palette.SETTLE_MS);
    answerFiles(["main.rs"]);
    await wait(0);
    expect(shownKeys()[0]).toEqual(["best", ["c1", "workspace/folder#own-folder", "files.reveal"]]);
    expect(shownKeys().at(-1)).toEqual(["kind", ["main.rs"]]);
  });

  it("settles at once when the person moves the selection or chooses a row", async () => {
    palette.openPalette();
    palette.setPaletteQuery("main");
    palette.movePaletteSelection(1);
    expect(palette.paletteSelected()?.key).toBe("settings\nworkspace/folder#own-folder");
    await wait(120);
    answerFiles(["main.rs"]);
    await wait(0);
    expect(shownKeys()[0]).toEqual(["best", ["c1", "workspace/folder#own-folder", "files.reveal"]]);
    expect(palette.paletteSelected()?.key).toBe("settings\nworkspace/folder#own-folder");
    palette.closePalette();
    palette.openPalette();
    palette.setPaletteQuery("main");
    palette.choosePaletteRow("commands\nfiles.reveal");
    await wait(120);
    answerFiles(["main.rs"]);
    await wait(0);
    expect(shownKeys()[0]?.[1]).not.toContain("main.rs");
  });

  it("keeps the list of a text until all answered or the settle time, then puts a late answer below without moving the selection", async () => {
    palette.openPalette();
    palette.setPaletteQuery("mai");
    await wait(120);
    answerConversations([]);
    answerFiles([]);
    await wait(0);
    palette.setPaletteQuery("main");
    await wait(120);
    answerConversations([{ id: "c1", title: "Main thing" }]);
    await wait(0);
    expect(palette.paletteLayout().query).toBe("mai");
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

  it("narrows to a kind asking only it, with 50 rows (the most plugin.search takes) and no pause; Tab goes round through All", async () => {
    palette.openPalette();
    palette.setPaletteQuery("main");
    await wait(120);
    answerFiles(["main.rs"]);
    answerConversations([]);
    await wait(0);
    h.asks.length = 0;
    palette.narrowPalette("files.files");
    expect(h.asks.map((a) => [a.method, a.params.limit])).toEqual([["plugin.search", 50]]);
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

  it("keeps what All found while narrowed asks again, and when that ask fails", async () => {
    palette.openPalette();
    palette.setPaletteQuery("main");
    await wait(120);
    answerFiles(["main.rs", "domain.rs"], 30);
    answerConversations([]);
    await wait(0);
    palette.narrowPalette("files.files");
    expect(palette.paletteFound().get("files.files")).toMatchObject({ status: "waiting", total: 32 });
    pending("plugin.search").at(-1)?.reject(new Error("limit 100 is not 1 to 50"));
    await wait(0);
    expect(palette.paletteFound().get("files.files")).toMatchObject({ status: "failed", total: 32 });
    expect(palette.paletteFound().get("files.files")?.hits.map((x) => x.title)).toEqual(["main.rs", "domain.rs"]);
    await wait(palette.SETTLE_MS);
    expect(shownKeys()).toEqual([["kind", ["main.rs", "domain.rs"]]]);
  });

  it("shows one row in All when a command and the Settings page it opens both match; narrowed to Settings, the page", () => {
    palette.openPalette();
    palette.setPaletteQuery("keyboard");
    expect(palette.paletteFound().get("commands")?.hits.map((x) => x.title)).toEqual(["Keyboard shortcuts"]);
    // Not listed, still counted: the chip does not say nothing when narrowing finds it.
    expect(palette.paletteFound().get("settings")).toMatchObject({ hits: [], total: 1 });
    palette.narrowPalette("settings");
    expect(palette.paletteFound().get("settings")?.hits.map((x) => x.title)).toEqual(["Keyboard shortcuts"]);
    expect(shownKeys()).toEqual([["kind", ["papote/keyboard-shortcuts#"]]]);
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

describe("Enter while a new text settles", () => {
  async function shownMain() {
    palette.openPalette();
    palette.setPaletteQuery("main");
    await wait(120);
    answerFiles(["main.rs"]);
    answerConversations([]);
    await wait(0);
    expect(palette.paletteLayout().query).toBe("main");
  }

  it("does not run the new list's first row when the row chosen on the old one is not in it", async () => {
    await shownMain();
    palette.setPaletteQuery("keyboard");
    expect(palette.paletteLayout().query).toBe("main");
    palette.movePaletteSelection(1);
    expect(palette.settleForEnter()).toBeNull();
    expect(palette.paletteLayout().query).toBe("keyboard");
    expect(h.ran).toEqual([]);
  });

  it("runs the row chosen on the old list when the new list holds it", async () => {
    await shownMain();
    palette.choosePaletteRow("commands\nfiles.reveal");
    palette.setPaletteQuery("reveal");
    expect(palette.settleForEnter()?.key).toBe("commands\nfiles.reveal");
    expect(palette.paletteSelected()?.key).toBe("commands\nfiles.reveal");
  });
});

describe("workspaces and conversations by name", () => {
  const found = (kind: string) => palette.paletteFound().get(kind);
  const ids = (kind: string) => found(kind)?.hits.map((x) => [x.key.split("\n")[1], x.detail]);
  const home = (n = 0) => ({ c1: conv("c1", "Main thing", "dev"), c5: conv("c5", "Main plan", "other", 9), c6: conv("c6", "Main notes", null, 7), ...Object.fromEntries(Array.from({ length: n }, (_, i) => [`m${String(i)}`, conv(`m${String(i)}`, `Main ${String(i)}`, null, 1)])) });

  it("finds them on Home, without a workspace: Workspaces after Commands, conversations by title with where each is", () => {
    keymap.setKeyPlace({ ...keymap.keyPlace(), workspace: null });
    setHome({ status: "ready", conversations: home() });
    palette.openPalette();
    expect(h.topics.at(-1)).toBe("conversations");
    expect(palette.paletteKinds().map((k) => k.id).slice(0, 3)).toEqual(["commands", "workspaces", "conversations"]);
    palette.setPaletteQuery("place");
    expect(ids("workspaces")).toEqual([["other", null]]);
    palette.setPaletteQuery("main");
    expect(ids("conversations")).toEqual([["c5", "Other place"], ["c6", "Outside any workspace"], ["c1", "Dev bench"]]);
    expect(h.asks).toEqual([]);
    palette.closePalette();
    expect(h.topics.at(-1)).toBeNull();
    keymap.setKeyPlace({ ...keymap.keyPlace(), workspace: "dev" });
  });

  it("in a workspace, puts the server's hits first, then the other workspaces' titles, no row twice, and counts them all", async () => {
    setHome({ status: "ready", conversations: home(10) });
    palette.openPalette();
    palette.setPaletteQuery("main");
    await wait(120);
    answerFiles([]);
    answerConversations([{ id: "c1", title: "Main thing" }, { id: "c2", title: "Other", snippet: { text: "the main one", start: 4, end: 8 } }], 2);
    await wait(0);
    expect(ids("conversations")?.slice(0, 4)).toEqual([["c1", "Rust engineer · Anthropic"], ["c2", null], ["c5", "Other place"], ["c6", "Outside any workspace"]]);
    // 2 from the server, 12 elsewhere; 8 of these listed in All.
    expect(found("conversations")?.total).toBe(14);
    expect(found("conversations")?.hits).toHaveLength(10);
    palette.narrowPalette("conversations");
    expect(pending("conversation.search").at(-1)?.params.limit).toBe(50);
    answerConversations([{ id: "c1", title: "Main thing" }, { id: "c2", title: "Other", snippet: { text: "the main one", start: 4, end: 8 } }], 2);
    await wait(0);
    expect(found("conversations")?.hits.length).toBe(14);
  });

  it("waits while a list loads, and says a list that failed is missing, with no Try again", async () => {
    setHome({ status: "loading", conversations: {} });
    setSpaces({ status: "loading", list: [] });
    keymap.setKeyPlace({ ...keymap.keyPlace(), workspace: null });
    palette.openPalette();
    palette.setPaletteQuery("zzz");
    expect([found("workspaces")?.status, found("conversations")?.status]).toEqual(["waiting", "waiting"]);
    // The text's own list at once, never the empty field's: nothing is known found yet, nor said.
    expect(palette.paletteLayout()).toMatchObject({ query: "zzz", sections: [], settled: false });
    setHome({ status: "error", conversations: {} });
    setSpaces({ status: "error", list: [] });
    expect([found("workspaces")?.status, found("conversations")?.status]).toEqual(["failed", "failed"]);
    expect([found("workspaces")?.noRetry, found("conversations")?.noRetry]).toEqual([true, true]);
    // In a workspace, the server's rows stay; only the other workspaces' titles are missing.
    keymap.setKeyPlace({ ...keymap.keyPlace(), workspace: "dev" });
    await wait(0);
    palette.setPaletteQuery("main");
    await wait(120);
    answerConversations([{ id: "c1", title: "Main thing" }]);
    await wait(0);
    expect(found("conversations")).toMatchObject({ status: "failed", noRetry: true, total: 1 });
  });

  it("says no “Papote” after Papote's own commands; a plugin's keeps its name", () => {
    palette.openPalette();
    expect(found("commands")?.hits.map((x) => x.detail)).toEqual([null, null, "Files"]);
  });
});

describe("running a row", () => {
  const row = (over: Partial<Hit>): Hit => ({
    key: "conversations\nc1", kind: "conversations", title: "Main thing", mark: null, rank: 1, detail: null, snippet: null, icon: null, state: "done",
    when: null, keys: null, secondary: false, ref: { type: "conversation", id: "c1", workspace: "dev" }, ...over,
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
    // Recent's Clear first, an option of its own.
    expect(shownKeys()[0]).toEqual(["recent", ["clear", "f", "c1"]]);
    // A conversation of this workspace says who it is with, by the agent's label and its provider's.
    expect(palette.paletteLayout().sections[0]?.hits[2]?.detail).toBe("Rust engineer · Anthropic");
  });

  it("clears Recent from its Clear, reached with the arrows, and stays open", async () => {
    await run.runHit(row({}));
    palette.openPalette();
    // The first row is chosen; Clear, in Recent's heading, is the option above it.
    expect(palette.paletteSelected()?.key).toBe("conversations\nc1");
    palette.movePaletteSelection(-1);
    const clear = palette.paletteSelected();
    expect(clear?.ref.type).toBe("clear-recent");
    if (clear) await run.runHit(clear);
    expect(palette.paletteOpen()).toBe(true);
    expect(recent.recentOf("dev")).toEqual([]);
    expect(shownKeys().map(([type]) => type)).toEqual(["commands"]);
    // Never noted in Recent itself.
    expect(recent.entryOf(clear ?? row({}), 1)).toBeNull();
  });

  it("opens a workspace, and a conversation of another workspace or of none, where the switcher and the agents menu lead", async () => {
    await run.runHit(row({ key: "workspaces\nother", kind: "workspaces", ref: { type: "workspace", slug: "other" } }));
    expect(h.navigated.at(-1)).toMatch(/^\/w\/other/);
    await run.runHit(row({ key: "conversations\nc6", ref: { type: "conversation", id: "c6", workspace: null } }));
    expect(h.navigated.at(-1)).toBe("/?c=c6");
    expect(recent.recentOf("dev").map((e) => e.ref)).toEqual([{ type: "conversation", id: "c6", workspace: null }, { type: "workspace", slug: "other" }]);
  });

  it("forgets a Recent conversation or workspace that was deleted, only once its list was read", async () => {
    await run.runHit(row({}));
    await run.runHit(row({ key: "workspaces\nother", kind: "workspaces", ref: { type: "workspace", slug: "other" } }));
    setHome({ status: "loading", conversations: {} });
    setSpaces({ status: "loading", list: [] });
    palette.openPalette();
    expect(recent.recentOf("dev")).toHaveLength(2);
    setHome({ status: "ready", conversations: { c1: null } });
    setSpaces({ status: "ready", list: [{ slug: "dev", name: "Dev bench" }] });
    expect(recent.recentOf("dev")).toEqual([]);
  });

  it("reads an older Recent conversation, stored without its workspace, as of the list's own", () => {
    localStorage.setItem("papote.search-recent.older", JSON.stringify([{ kind: "conversations", key: "conversations\nc7", title: "Old", at: 1, ref: { type: "conversation", id: "c7" } }]));
    expect(recent.recentOf("older")[0]?.ref).toEqual({ type: "conversation", id: "c7", workspace: "older" });
    expect(recent.readRecent([{ kind: "x", key: "x", title: "X", at: 1, ref: { type: "conversation", id: "c", workspace: 3 } }], "w")).toEqual([]);
  });

  it("keeps a result in Recent when it failed for want of the connection", async () => {
    const result = { key: "files.files\nr", id: "r", provider: "files.files", plugin: "files", group: "Files", title: "r", detail: null, icon: null, target: null, score: 0, secondary: false, shortcut: null, action: { command: "nope", args: {} } };
    client.setStatus({ kind: "closed" });
    await run.runHit(row({ key: "files.files\nr", kind: "files.files", ref: { type: "result", result } }));
    expect(recent.recentOf("dev").map((e) => e.key)).toEqual(["files.files\nr"]);
    client.setStatus({ kind: "ready" });
    await run.runHit(row({ key: "files.files\nr", kind: "files.files", ref: { type: "result", result } }));
    expect(recent.recentOf("dev")).toEqual([]);
  });

  it("says a Recent command that is gone, and forgets it", async () => {
    palette.openPalette();
    await run.runHit(row({ key: "commands\nfiles.gone", kind: "commands", title: "Gone one", ref: { type: "command", command: "files.gone" } }));
    expect(h.ran).toEqual([]);
    expect(h.toasts).toEqual(["“Gone one” is no longer available here."]);
    expect(recent.recentOf("dev")).toEqual([]);
  });

  it("offers no Recent Settings page that Papote no longer has", () => {
    recent.recordRecent("dev", row({ key: "settings\nold", kind: "settings", title: "Old page", ref: { type: "settings", page: "papote/old-page", plugin: null, anchor: null } }));
    recent.recordRecent("dev", row({ key: "settings\nf", kind: "settings", title: "Folder", ref: { type: "settings", page: "workspace/folder", plugin: null, anchor: null } }));
    palette.openPalette();
    expect(shownKeys()[0]).toEqual(["recent", ["clear", "f"]]);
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
