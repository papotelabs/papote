// What the Wiki's views keep across the end of their worker (views/kept.ts, pages.ts, and the
// folder tree of @papote/plugin-common): set as the person would, the view disposed, a new one
// started on the same kept values, and it is drawn as it was left: a dialog with what was typed,
// each page's Sources fold, the Pages pane's search and open folders; the page's Markdown and its
// sources carry their `keep`. A delete confirmation is never kept.

import { afterEach, describe, expect, it, vi } from "vitest";
import { draftOf, formOf, keepOf, readFormDraft } from "../views/drafts.ts";
import { FakeBackend } from "./fakeBackend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";
import "./loadTab.ts";

let shell: FakeShell;

function sample(): FakeBackend {
  const b = new FakeBackend();
  b.add("Design principles", { id: "d1", documentation: "# Design", sources: [{ kind: "file", path: "README.md" }] });
  b.add("Restarts", { id: "d3", dir: "runner" });
  return b;
}

async function start(kept: Map<string, unknown>, view: "tab" | "pane", path: string[] = [], b = sample()): Promise<void> {
  shell = new FakeShell(b.handlers());
  for (const [k, v] of kept) shell.kept.set(k, v);
  shell.install();
  vi.resetModules();
  await import(view === "tab" ? "../views/tab.ts" : "../views/pages.ts");
  if (view === "tab") shell.init(path);
  else shell.initPane(path);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** The view ends: what waits is written. Answers what the store holds then. */
async function stop(): Promise<Map<string, unknown>> {
  shell.post({ t: "dispose" });
  await shell.settle();
  return new Map(shell.kept);
}

async function act(n: Node, name = "press", payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** The store holds what `check` expects: typed text is written once the typing pauses, not at once. */
const written = (check: () => void) => vi.waitFor(check, { timeout: 3000 });
const field = (label: string) => shell.all("ui-text-field", { label }).concat(shell.all("ui-text-area", { label }))[0] as Node;

afterEach(async () => {
  shell.post({ t: "dispose" });
  await shell.settle();
});

describe("the Wiki tab after its worker ended", () => {
  it("opens New page again with what was typed, and forgets it once cancelled", async () => {
    await start(new Map(), "tab", [], sample());
    shell.context([], { new: "1" });
    await shell.settle();
    await act(field("Name"), "input", { value: "Half a na" });
    await written(() => { expect(shell.kept.get("wiki.form")).toEqual({ kind: "new", name: "Half a na", dir: "", description: "" }); });
    const kept = await stop();
    expect(kept.get("wiki.form")).toEqual({ kind: "new", name: "Half a na", dir: "", description: "" });
    await start(kept, "tab");
    expect(shell.one("ui-form-dialog").props).toMatchObject({ open: true, title: "New page" });
    expect(field("Name").props.value).toBe("Half a na");
    await act(shell.one("ui-form-dialog"), "close");
    expect(shell.kept.has("wiki.form")).toBe(false);
  });

  it("opens a page's Settings again, unless the page is gone", async () => {
    const draft = { kind: "settings", id: "d3", name: "Restarting", dir: "runner", description: "" };
    await start(new Map([["wiki.form", draft]]), "tab", ["d3"]);
    expect(field("Name").props.value).toBe("Restarting");
    await stop();
    await start(new Map([["wiki.form", { ...draft, id: "gone" }]]), "tab");
    expect(shell.all("ui-form-dialog")).toEqual([]);
    expect(shell.kept.has("wiki.form")).toBe(false);
  });

  it("keeps each page's Sources fold, and Add source with its text on its page only", async () => {
    await start(new Map(), "tab", ["d1"]);
    await act(shell.one("ui-disclosure"), "toggle", { open: true });
    await act(shell.byText("ui-button", "Add source"));
    await act(field("File path"), "input", { value: "docs/x.md" });
    await written(() => { expect(shell.kept.get("wiki.form")).toMatchObject({ kind: "source", page: "d1", path: "docs/x.md" }); });
    const kept = await stop();
    expect(kept.get("wiki.sources")).toEqual([["d1", true]]);
    await start(kept, "tab", ["d1"]);
    expect(shell.one("ui-disclosure").props.open).toBe(true);
    expect(field("File path").props.value).toBe("docs/x.md");
    expect(shell.one("ui-markdown").props.keep).toBe("page:d1");
    expect(shell.one("ui-scroll").props.keep).toBe("sources:d1");
    await stop();
    await start(kept, "tab", ["d3"]);
    expect([shell.one("ui-disclosure").props.open, shell.all("ui-form-dialog")]).toEqual([false, []]);
  });
});

describe("the Pages pane after its worker ended", () => {
  it("brings its search back and asks it again, and its open folders", async () => {
    await start(new Map(), "pane");
    await act(shell.one("ui-tree"), "toggle", { key: "folder:runner", expanded: true });
    await act(shell.one("ui-text-field"), "input", { value: "restart" });
    await written(() => { expect(shell.kept.get("pages.query")).toBe("restart"); });
    const kept = await stop();
    expect([kept.get("pages.query"), kept.get("pane.folders")]).toEqual(["restart", ["runner"]]);
    await start(kept, "pane");
    expect(shell.one("ui-text-field").props.value).toBe("restart");
    expect(shell.calls.filter((c) => c.handler === "search").map((c) => c.args.q)).toEqual(["restart"]);
    await act(shell.one("ui-text-field"), "input", { value: "" });
    await act(shell.one("ui-tree"), "range", { from: 0, to: 50, seq: 1 });
    expect(shell.one("ui-list-item", { key: "folder:runner" }).props.expanded).toBe(true);
    expect(shell.one("ui-tree").props.keep).toBe("pane.tree");
  });
});

describe("the kept forms", () => {
  it("read a draft, and nothing else", () => {
    const source = { kind: "source", page: "d1", source: "url", path: "", url: "https://x", title: "", text: "" };
    expect(readFormDraft(source)).toEqual(source);
    expect([readFormDraft({ ...source, source: "ftp" }), readFormDraft({ ...source, page: "" }), readFormDraft({ kind: "settings", id: "", name: "", dir: "", description: "" }), readFormDraft(null), readFormDraft({ kind: "new", name: 1 })]).toEqual([
      undefined, undefined, undefined, undefined, undefined,
    ]);
  });

  it("go from the forms open to a draft and back", () => {
    expect(draftOf({ newForm: null, settings: null, source: null, page: null })).toBeNull();
    const draft = draftOf({ newForm: null, settings: null, source: { errors: {}, failure: null, busy: false, kind: "text", path: "", url: "", title: "", text: "a note" }, page: "d1" });
    expect(draft).toEqual({ kind: "source", page: "d1", source: "text", path: "", url: "", title: "", text: "a note" });
    expect(draft && formOf(draft, [], "d1")?.source?.text).toBe("a note");
    expect(draft && formOf(draft, [], "d2")).toBeNull();
  });

  it("names a keep within its limits", () => {
    expect(keepOf("page:", "d1")).toBe("page:d1");
    expect(keepOf("page:", "x".repeat(300)).length).toBeLessThanOrEqual(200);
  });
});
