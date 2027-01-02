// What the Mockups views keep across the end of their worker (views/kept.ts, drafts.ts, pane.ts, and
// the folder tree of @papote/plugin-common): set as the person would, the view disposed, a new one
// started on the same kept values, and it is drawn as it was left: a dialog with what was typed,
// each mockup's mode, the pane's filter; the live box, the picture and the source carry their
// `keep`. A delete confirmation is never kept.

import { afterEach, describe, expect, it, vi } from "vitest";
import { draftOf, formOf, keepOf, modeFor, readFormDraft, readMode } from "../views/drafts.ts";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";
import "./loadTab.ts";

let shell: FakeShell;

const mockup = (id: string, kind = "ui") => {
  const at = id.lastIndexOf("/");
  return { id, name: id.slice(at + 1), dir: at < 0 ? "" : id.slice(0, at), kind, path: `.papote/mockups/${id}.ui.json`, bytes: 10 };
};
const SOURCE = '{ "tag": "ui-text", "children": ["Hello"] }';
const handlers = (): Record<string, Handler> => ({
  list: () => ({ state: "ok", folder: ".papote/mockups", mockups: [mockup("auth/Sign in"), mockup("Home")] }),
  get: ({ id }) => ({ ...mockup(String(id)), source: SOURCE }),
});

async function start(kept: Map<string, unknown>, view: "tab" | "pane", path: string[] = []): Promise<void> {
  shell = new FakeShell(handlers());
  for (const [k, v] of kept) shell.kept.set(k, v);
  shell.install();
  vi.resetModules();
  await import(view === "tab" ? "../views/tab.ts" : "../views/pane.ts");
  if (view === "tab") shell.init(path);
  else shell.initPane(path);
  await shell.settle();
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function stop(): Promise<Map<string, unknown>> {
  shell.post({ t: "dispose" });
  await shell.settle();
  return new Map(shell.kept);
}

async function act(n: Node, name = "press", payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** The store holds what `check` expects: typed text is written once the typing pauses, not at once. */
const written = (check: () => void) => vi.waitFor(check, { timeout: 3000 });

afterEach(async () => {
  shell.post({ t: "dispose" });
  await shell.settle();
});

describe("the Mockups tab after its worker ended", () => {
  it("opens New mockup again with its name and kind, and forgets it once cancelled", async () => {
    await start(new Map(), "tab");
    await act(shell.one("ui-page-toolbar"), "press", { key: "new" });
    await act(shell.one("ui-text-field", { label: "Name" }), "input", { value: "Check" });
    await act(shell.one("ui-radio-group"), "change", { value: "wireframe" });
    await written(() => { expect(shell.kept.get("mockups.form")).toEqual({ kind: "new", name: "Check", dir: "", mockupKind: "wireframe" }); });
    const kept = await stop();
    expect(kept.get("mockups.form")).toEqual({ kind: "new", name: "Check", dir: "", mockupKind: "wireframe" });
    await start(kept, "tab");
    expect(shell.one("ui-text-field", { label: "Name" }).props.value).toBe("Check");
    expect(shell.one("ui-radio-group").props.value).toBe("wireframe");
    await act(shell.one("ui-form-dialog"), "close");
    expect(shell.kept.has("mockups.form")).toBe(false);
  });

  it("opens Rename or move again only while its mockup is listed", async () => {
    await start(new Map([["mockups.form", { kind: "move", id: "Home", name: "Start", dir: "" }]]), "tab");
    expect(shell.one("ui-text-field", { label: "Name" }).props.value).toBe("Start");
    await stop();
    await start(new Map([["mockups.form", { kind: "move", id: "Gone", name: "Start", dir: "" }]]), "tab");
    expect(shell.all("ui-form-dialog")).toEqual([]);
    expect(shell.kept.has("mockups.form")).toBe(false);
  });

  it("shows a mockup in the mode it was left in, each its own, with its keep", async () => {
    await start(new Map(), "tab", ["Home"]);
    expect(shell.one("ui-scroll").props.keep).toBe("live:Home");
    await act(shell.one("ui-segmented"), "change", { value: "source" });
    expect(shell.one("ui-code-block").props.keep).toBe("source:Home");
    const kept = await stop();
    expect(kept.get("mockups.modes")).toEqual([["Home", "source"]]);
    await start(kept, "tab", ["Home"]);
    expect(shell.one("ui-segmented").props.value).toBe("source");
    await act(shell.one("ui-segmented"), "change", { value: "picture" });
    expect(shell.one("ui-markdown").props.keep).toBe("picture:Home");
    await stop();
    await start(new Map(shell.kept), "tab", ["auth", "Sign in"]);
    expect(shell.one("ui-segmented").props.value).toBe("live");
  });
});

describe("the Mockups pane after its worker ended", () => {
  it("brings its filter back", async () => {
    await start(new Map(), "pane");
    await act(shell.one("ui-text-field"), "input", { value: "sign" });
    await written(() => { expect(shell.kept.get("pane.filter")).toBe("sign"); });
    const kept = await stop();
    await start(kept, "pane");
    expect(shell.one("ui-text-field").props.value).toBe("sign");
    expect(shell.all("ui-tree")).toEqual([]);
    expect(shell.text()).toContain("Sign in");
  });
});

describe("the kept drafts", () => {
  it("read a draft and a mode, and nothing else", () => {
    expect(readFormDraft({ kind: "new", name: "a", dir: "", mockupKind: "ui" })).toEqual({ kind: "new", name: "a", dir: "", mockupKind: "ui" });
    expect([readFormDraft({ kind: "new", name: "a", dir: "", mockupKind: "x" }), readFormDraft({ kind: "move", id: "", name: "a", dir: "" }), readFormDraft(null)]).toEqual([undefined, undefined, undefined]);
    expect([readMode("live"), readMode("x")]).toEqual(["live", undefined]);
    expect([modeFor("live", "wireframe", "picture"), modeFor(undefined, "ui", "live"), modeFor("source", "ui", "live")]).toEqual(["picture", "live", "source"]);
  });

  it("go from a form to a draft and back", () => {
    expect(draftOf(null, null)).toBeNull();
    const draft = draftOf(null, { nameError: null, failure: null, busy: false, id: "Home", original: "Home", name: "Start", dir: "x" });
    expect(draft && formOf(draft, [{ id: "Home", name: "Home", dir: "" }])?.moveForm?.name).toBe("Start");
    expect(keepOf("live:", "x".repeat(300)).length).toBeLessThanOrEqual(200);
  });
});
