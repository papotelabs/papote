// @vitest-environment jsdom
// The conversations panel's kept state (state/kept.ts users): the New conversation form open or
// closed per place and the phone's shown side (layout.ts), each place's search, chips and tags
// (conversationFilter.ts), the folded parents (conversationTree.ts, never a secret conversation's),
// the start choice read back and checked (startChoice.ts), and the prepared Start dialog kept for a
// reload, never a Test start (preparedDialog.ts). Each "page" is a fresh load of the modules, as a
// reload is; the storage is the one they share.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const place = vi.hoisted(() => ({ framed: null as string | null, open: null as string | null }));
vi.mock("../src/state/router", () => ({
  navigate: () => undefined,
  rightPaneParam: () => null,
  withRightPane: () => "",
  withConversation: () => "",
  framedWorkspace: () => place.framed,
  conversationParam: () => place.open,
}));

const options = vi.hoisted(() => ({ agents: undefined as { name: string }[] | undefined }));
vi.mock("../src/state/choices", () => ({
  choices: { options: { providers: [{ id: "anthropic", defaultModel: "opus", models: [{ id: "opus" }, { id: "sonnet" }] }] } },
  workspaceAgents: new Proxy({}, { get: (_t, key) => (key === "dev" ? options.agents : undefined) }),
  listAgentDefaults: () => new Promise(() => undefined),
}));

beforeEach(() => {
  localStorage.clear();
  sessionStorage.clear();
});
afterEach(() => {
  vi.useRealTimers();
  place.framed = null;
  place.open = null;
  options.agents = undefined;
});

/** A fresh load of the modules (a reload). */
async function page() {
  vi.resetModules();
  return {
    layout: await import("../src/state/layout"),
    filter: await import("../src/state/conversationFilter"),
    tree: await import("../src/state/conversationTree"),
    start: await import("../src/state/startChoice"),
    dialog: await import("../src/state/preparedDialog"),
    places: await import("../src/state/placeKept"),
    secret: await import("../src/state/secretConversation"),
    kept: await import("../src/state/kept"),
  };
}

/** Whether `needle` is in any key or value of localStorage or sessionStorage (asserted as a boolean, never printed). */
function stored(needle: string): boolean {
  for (const s of [localStorage, sessionStorage]) {
    for (let i = 0; i < s.length; i++) {
      const key = s.key(i) ?? "";
      if (key.includes(needle) || (s.getItem(key) ?? "").includes(needle)) return true;
    }
  }
  return false;
}

describe("the New conversation form and the phone's side", () => {
  it("keeps the form open per place, Home apart, and the phone's side, across a reload", async () => {
    const p = await page();
    expect(p.layout.startingNew()).toBe(false);
    p.layout.setStartingNew(true, "dev");
    p.layout.setPhoneConvo(true);
    place.framed = "dev";
    expect(p.layout.startingNew()).toBe(true);
    expect(p.layout.startingNew(null)).toBe(false);
    const again = await page();
    expect(again.layout.startingNew()).toBe(true);
    expect(again.layout.startingNew("ops")).toBe(false);
    expect(again.layout.phoneConvo()).toBe(true);
    again.layout.setStartingNew(false);
    expect((await page()).layout.startingNew("dev")).toBe(false);
  });

  it("keeps a place's values apart from Home's, with more named after the place", async () => {
    const { places } = await page();
    const s = places.keptPlaceStore("test.place", "", (v) => (typeof v === "string" ? v : undefined));
    s.set(null, "home");
    s.set("dev", "dev");
    s.set("dev", "form", "new");
    expect([s.get(null), s.get("dev"), s.get("dev", "new"), s.get(null, "new")]).toEqual(["home", "dev", "form", ""]);
    s.forget("dev");
    expect(s.get("dev")).toBe("");
  });
});

describe("the conversations list's search and filters", () => {
  it("comes back per place after a reload, the query applied at once", async () => {
    vi.useFakeTimers();
    const p = await page();
    const dev = p.filter.listFilterOf("dev");
    dev.setQuery("pill");
    dev.toggleState("done");
    dev.allowTags(new Set(["ui"]));
    dev.addTag("ui");
    vi.runAllTimers();
    const again = (await page()).filter;
    const back = again.listFilterOf("dev");
    expect([back.query(), back.appliedQuery(), back.states(), back.tags()]).toEqual(["pill", "pill", ["done"], ["ui"]]);
    expect(again.listFilterOf(null).filtered()).toBe(false);
    back.clear();
    vi.runAllTimers();
    expect((await page()).filter.listFilterOf("dev").filtered()).toBe(false);
  });

  it("reads back only known states and bounded tags", async () => {
    const { filter } = await page();
    expect(filter.readPicks({ states: ["done", "nonsense"], tags: ["a", 3, "x".repeat(300)] })).toEqual({ states: ["done"], tags: ["a"] });
    expect(filter.readPicks({ states: "done" })).toBeUndefined();
  });
});

describe("the folded parents", () => {
  it("are kept across a reload, a secret conversation's never", async () => {
    const p = await page();
    p.secret.markSecret("c_secret");
    p.tree.setConversationFold("c_a", true);
    p.tree.setConversationFold("c_secret", true);
    expect(p.tree.foldedConversations().has("c_secret")).toBe(true);
    expect(localStorage.getItem("papote.ui.dock.tree.folded")).toBe('["c_a"]');
    const again = await page();
    expect([...again.tree.foldedConversations()]).toEqual(["c_a"]);
    again.tree.unfoldConversations(["c_a"]);
    expect(localStorage.getItem("papote.ui.dock.tree.folded")).toBeNull();
  });
});

describe("the start choice", () => {
  it("reads a kept choice back, and keeps it only while its model and agent are offered", async () => {
    const { start } = await page();
    const v = { agent: "assistant", provider: "anthropic", model: "sonnet", effort: "high" };
    expect(start.readPame(v)).toEqual(v);
    expect(start.readPame({ ...v, effort: "huge" })).toBeUndefined();
    expect(start.readPame({ ...v, model: 3 })).toBeUndefined();
    expect(start.stillOffered({ ...v, effort: null }, null)).toEqual({ ...v, effort: null });
    expect(start.stillOffered({ ...v, effort: null, model: "gone" }, null)).toBeNull();
    const writer = { ...v, agent: "writer", effort: null };
    // The workspace's agents not known yet: kept; known without it: the default.
    expect(start.stillOffered(writer, "dev")).toEqual(writer);
    options.agents = [{ name: "assistant" }];
    expect(start.stillOffered(writer, "dev")).toBeNull();
  });

  it("keeps a form's choice per workspace, and the own-folder switch, across a reload", async () => {
    const p = await page();
    // The page's own Solid: a reset loads another instance.
    const { createRoot } = await import("solid-js");
    createRoot((dispose) => {
      const chip = p.start.createStartChoice(() => null, "new");
      void chip.choose({ model: "sonnet" });
      const folder = p.start.createOwnFolderChoice(() => "dev", () => undefined, () => undefined);
      folder.set(true);
      dispose();
    });
    const again = await page();
    const solid = await import("solid-js");
    solid.createRoot((dispose) => {
      expect(again.start.createStartChoice(() => null, "new").value()?.model).toBe("sonnet");
      expect(again.start.createStartChoice(() => null, "home-prompt").value()?.model).toBe("opus");
      expect(again.start.createOwnFolderChoice(() => "dev", () => undefined, () => undefined).on()).toBe(true);
      expect(again.start.createOwnFolderChoice(() => "ops", () => undefined, () => undefined).on()).toBe(false);
      dispose();
    });
  });
});

describe("the prepared Start dialog", () => {
  const preset = (id: string, inputs: unknown[] = []) => ({ id, title: "T", needsDialog: true, inputs }) as never;
  const SEL = "sel-marker";
  const request = { workspace: "dev", place: "new-menu", facts: { a: "1" }, preset: preset("own.1"), selection: SEL };

  /** Opens `request` on a fresh page, types in it, and lets the draft be written. */
  async function keptOnDev() {
    vi.useFakeTimers();
    const p = await page();
    p.dialog.openStartDialog(request);
    p.dialog.keepStartDraft(p.dialog.startDialog()?.key ?? 0, { values: { topic: "cats" }, queries: { pick: "ali" } });
    vi.runAllTimers();
    return p;
  }

  it("is kept under its workspace with what was typed, opened again there, and forgotten when closed", async () => {
    await keptOnDev();
    const again = (await page()).dialog;
    const kept = again.takeKeptStartDialog("dev", null);
    expect(kept).toEqual({ workspace: "dev", place: "new-menu", facts: { a: "1" }, preset: "own.1", selection: SEL });
    if (kept === null) return;
    again.reopenStartDialog(kept, preset("own.1"));
    const open = again.startDialog();
    expect(open?.request.selection).toBe(SEL);
    expect(again.keptStartDraft(open?.key ?? 0)).toEqual({ values: { topic: "cats" }, queries: { pick: "ali" } });
    again.closeStartDialog();
    expect(again.keptStartDialog()).toBeNull();
    expect(localStorage.length).toBe(0);
  });

  it("is not reopened, and is dropped, when the window starts on another workspace or on Home", async () => {
    for (const framed of ["ops", null]) {
      localStorage.clear();
      await keptOnDev();
      expect(stored(SEL)).toBe(true);
      const again = (await page()).dialog;
      expect(again.takeKeptStartDialog(framed, null)).toBeNull();
      vi.runAllTimers();
      expect([stored(SEL), stored("cats")]).toEqual([false, false]);
    }
  });

  it("goes with its workspace", async () => {
    const p = await keptOnDev();
    p.kept.forgetKeptWorkspace("dev");
    expect([stored(SEL), stored("cats")]).toEqual([false, false]);
  });

  it("keeps no Test start, and a new opening starts with nothing typed", async () => {
    const p = await page();
    p.dialog.openStartDialog({ ...request, draft: {} });
    const key = p.dialog.startDialog()?.key ?? 0;
    p.dialog.keepStartDraft(key, { values: { topic: "x" }, queries: {} });
    expect(p.dialog.takeKeptStartDialog("dev", null)).toBeNull();
    expect(p.dialog.keptStartDraft(key)).toBeNull();
  });

  it("reads back only a well-formed dialog and draft", async () => {
    const { dialog } = await page();
    expect(dialog.readKeptStartDialog({ workspace: "dev", place: "p", preset: "x", facts: { a: 1 } })).toBeUndefined();
    expect(dialog.readKeptStartDialog({ workspace: "", place: "p", preset: "x", facts: {} })).toBeUndefined();
    expect(dialog.readStartDialogDraft({ values: { a: true, b: "t" }, queries: { c: "q" } })).toEqual({ values: { a: true, b: "t" }, queries: { c: "q" } });
    expect(dialog.readStartDialogDraft({ values: { a: 3 }, queries: {} })).toBeUndefined();
  });
});

describe("a Start dialog opened from a conversation", () => {
  const MARKER = "marker-text-of-the-message";
  const inputs = [{ name: "topic", type: "text" }, { name: "pick", type: "conversation" }];
  const preset = { id: "own.2", title: "T", needsDialog: true, inputs } as never;
  const fromMessage = (conversation: string) => ({ workspace: "dev", place: "conversation/message", facts: { conversation, message: MARKER, role: "assistant" }, preset });

  it("leaves nothing of a secret conversation in storage: its id, the message, what was typed", async () => {
    vi.useFakeTimers();
    const p = await page();
    p.secret.markSecret("c_hidden");
    place.open = "c_hidden";
    p.dialog.openStartDialog(fromMessage("c_hidden"));
    p.dialog.keepStartDraft(p.dialog.startDialog()?.key ?? 0, { values: { topic: "typed-marker" }, queries: {} });
    vi.runAllTimers();
    expect([stored("c_hidden"), stored(MARKER), stored("typed-marker")]).toEqual([false, false, false]);
  });

  it("keeps nothing while the conversation's status is not known, nor when it is not the one on screen", async () => {
    vi.useFakeTimers();
    const p = await page();
    p.secret.setSecretLookup(() => undefined);
    place.open = "c_unknown";
    p.dialog.openStartDialog(fromMessage("c_unknown"));
    p.secret.setSecretLookup(() => false);
    place.open = "c_other";
    p.dialog.openStartDialog(fromMessage("c_elsewhere"));
    vi.runAllTimers();
    expect([stored("c_unknown"), stored("c_elsewhere"), stored(MARKER)]).toEqual([false, false, false]);
  });

  it("keeps a selection only while no secret conversation is on screen", async () => {
    vi.useFakeTimers();
    const p = await page();
    p.secret.markSecret("c_hidden");
    place.open = "c_hidden";
    p.dialog.openStartDialog({ workspace: "dev", place: "new-menu", facts: {}, preset, selection: "selected-marker" });
    vi.runAllTimers();
    expect(stored("selected-marker")).toBe(false);
    place.open = null;
    p.dialog.openStartDialog({ workspace: "dev", place: "new-menu", facts: {}, preset, selection: "selected-marker" });
    vi.runAllTimers();
    expect(stored("selected-marker")).toBe(true);
  });

  it("reopens a known open conversation's dialog after a reload, drops a secret pick, and goes with the conversation", async () => {
    vi.useFakeTimers();
    const p = await page();
    p.secret.markSecret("c_hidden");
    place.open = "c_open";
    p.dialog.openStartDialog(fromMessage("c_open"));
    p.dialog.keepStartDraft(p.dialog.startDialog()?.key ?? 0, { values: { topic: "cats", pick: "c_hidden" }, queries: {} });
    vi.runAllTimers();
    expect(stored("c_hidden")).toBe(false);
    const again = await page();
    const kept = again.dialog.takeKeptStartDialog("dev", "c_open");
    expect(kept?.facts).toEqual({ conversation: "c_open", message: MARKER, role: "assistant" });
    if (kept === null) return;
    again.dialog.reopenStartDialog(kept, preset);
    expect(again.dialog.keptStartDraft(again.dialog.startDialog()?.key ?? 0)).toEqual({ values: { topic: "cats" }, queries: {} });
    again.kept.pruneKeptConversations(() => false);
    expect([stored("c_open"), stored(MARKER)]).toEqual([false, false]);
  });

  it("is dropped at a start where another conversation, or another workspace, is on screen", async () => {
    for (const [framed, onScreen] of [["dev", "c_next"], ["ops", "c_open"]] as const) {
      vi.useFakeTimers();
      const p = await page();
      place.open = "c_open";
      p.dialog.openStartDialog(fromMessage("c_open"));
      vi.runAllTimers();
      expect(stored(MARKER)).toBe(true);
      const again = await page();
      expect(again.dialog.takeKeptStartDialog(framed, onScreen)).toBeNull();
      vi.runAllTimers();
      expect(stored(MARKER)).toBe(false);
    }
  });
});

describe("the tags picked in the list", () => {
  it("writes a tag only a secret conversation carries to memory alone", async () => {
    const { filter } = await page();
    const f = filter.listFilterOf("dev");
    f.allowTags(new Set(["shared"]));
    f.addTag("secret-only-tag");
    f.addTag("shared");
    expect(f.tags()).toEqual(["secret-only-tag", "shared"]);
    expect([stored("secret-only-tag"), stored("shared")]).toEqual([false, true]);
  });
});
