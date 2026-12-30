// What the Wiki tab and the Pages pane do when something fails (views/failures.ts; plugin authoring
// guide › Failures and starts go through toasts): a failed read is a danger toast with what failed
// and the backend's words and Retry, its place says what is missing in the muted colour with Retry;
// a dialog refused stays open with the refusal as its error; any other write refused is a danger
// toast; nothing of it is drawn in red in the layout. A write with no dialog that runs on says so,
// then how it ended, in one toast.

import { beforeEach, describe, expect, it, vi } from "vitest";
import { SLOW_MS } from "@papote/plugin/view";
import { FakeBackend } from "./fakeBackend.ts";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";
import "./loadViews.ts";

let shell: FakeShell;
let backend: FakeBackend;

/** Starts the tab or the Pages pane on `b`, its handlers changed by `change` first. */
async function start(view: "tab" | "pages", b: FakeBackend, path: string[] = [], change: (handlers: Record<string, Handler>) => void = () => {}): Promise<void> {
  backend = b;
  const handlers = b.handlers();
  change(handlers);
  shell = new FakeShell(handlers);
  shell.install();
  vi.resetModules();
  if (view === "tab") {
    await import("../views/tab.ts");
    shell.init(path);
  } else {
    await import("../views/pages.ts");
    shell.initPane(path);
  }
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** Makes the handler `name` throw `why` while the answered `broken.on`. */
function breaking(handlers: Record<string, Handler>, name: string, why: string, on = true): { on: boolean } {
  const real = handlers[name];
  if (!real) throw new Error(`no ${name}`);
  const broken = { on };
  handlers[name] = (a) => {
    if (broken.on) throw new Error(why);
    return real(a);
  };
  return broken;
}

async function act(n: Node, name = "press", payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function changed(): Promise<void> {
  shell.viewEvent("changed", {});
  await shell.settle();
}

function sample(): FakeBackend {
  const b = new FakeBackend();
  b.add("Design principles", { id: "d1", documentation: "# Design", sources: [{ kind: "file", path: "README.md" }, { kind: "text", text: "Keep it short." }] });
  b.add("Release checklist", { id: "d2" });
  b.add("Restarts", { id: "d3", dir: "runner", documentation: "# Restarts\n\nPress it." });
  b.orphans = [
    { page: ".papote/wiki/notes/draft.md", path: "wiki/notes/draft.md", title: "Draft" },
    { page: ".papote/wiki/old.md", path: "wiki/old.md", title: "old" },
  ];
  return b;
}

const last = () => shell.toasts().at(-1);
const WHY = "Could not read the wiki: the disk is gone";
const READ_ONLY = "the index is read-only";

beforeEach(() => {
  vi.useRealTimers();
});

describe("the tab when the wiki cannot be read", () => {
  it("tells it in a toast with Retry, and says Wiki not loaded in its place", async () => {
    const b = sample();
    b.failList = "the disk is gone";
    await start("tab", b);
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "wiki-tab-list", tone: "danger", text: WHY, action: { label: "Retry" } })]);
    expect(shell.one("ui-empty").props).toEqual({ title: "Wiki not loaded" });
    expect(shell.all("ui-spinner")).toEqual([]);
    expect(shell.text()).not.toContain("disk is gone");
    expect(shell.reds()).toEqual([]);
    // The tab shown again reads again by itself: the same failure is not told twice.
    shell.context([]);
    await shell.settle();
    expect(shell.toasts()).toHaveLength(1);
    // The person's Retry tells it again, in the place of its toast.
    await act(shell.byText("ui-button", "Retry"));
    expect(shell.toasts().map((t) => t.id)).toEqual(["wiki-tab-list", "wiki-tab-list"]);
    b.failList = null;
    shell.pressToast("wiki-tab-list");
    await shell.settle();
    expect(shell.all("ui-empty")).toEqual([]);
    expect(shell.byText("ui-link", "Design principles")).toBeTruthy();
    expect(shell.toasts()).toHaveLength(2);
  });

  it("keeps the listing when a later read fails, with no line about it, and tells a new failure only", async () => {
    const b = sample();
    await start("tab", b);
    b.failList = "the disk is gone";
    await changed();
    expect(shell.told("danger")).toEqual([WHY]);
    await changed();
    expect(shell.toasts()).toHaveLength(1);
    expect(shell.byText("ui-link", "Design principles")).toBeTruthy();
    expect(shell.text()).not.toContain("disk is gone");
    expect(shell.reds()).toEqual([]);
    // Refresh is the person's: told again.
    await act(shell.one("ui-page-toolbar"), "press", { key: "refresh" });
    expect(shell.toasts()).toHaveLength(2);
    // Read again, then failing again: a new failure, told.
    b.failList = null;
    await changed();
    b.failList = "the disk is gone";
    await changed();
    expect(shell.told("danger")).toEqual([WHY, WHY, WHY]);
  });
});

describe("the tab when a page cannot be opened", () => {
  it("tells it in a toast with Retry, says Page not loaded in its place, and keeps a page read before", async () => {
    let broken = { on: true };
    await start("tab", sample(), ["d3"], (h) => {
      broken = breaking(h, "get", "the file is locked");
    });
    const why = "Could not open Restarts: the file is locked";
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "wiki-page", tone: "danger", text: why, action: { label: "Retry" } })]);
    expect(shell.one("ui-empty").props).toEqual({ title: "Page not loaded" });
    expect(shell.one("ui-page-header").props.title).toBe("Restarts");
    expect(shell.byText("ui-button", "All pages")).toBeTruthy();
    expect(shell.all("ui-spinner")).toEqual([]);
    expect(shell.text()).not.toContain("locked");
    expect(shell.reds()).toEqual([]);
    // Left and opened again, it is told again; another page's is its own failure.
    shell.context([]);
    await shell.settle();
    shell.context(["d3"]);
    await shell.settle();
    expect(shell.told("danger")).toEqual([why, why]);
    shell.context(["d1"]);
    await shell.settle();
    expect(last()?.text).toBe("Could not open Design principles: the file is locked");
    shell.context(["d3"]);
    await shell.settle();
    expect(shell.toasts()).toHaveLength(4);

    broken.on = false;
    await act(shell.byText("ui-button", "Retry"));
    expect(shell.one("ui-markdown").props.text).toContain("# Restarts");
    expect(shell.toasts()).toHaveLength(4);
    // A later read that fails keeps the page shown, and is told once.
    broken.on = true;
    await changed();
    await changed();
    expect(shell.toasts()).toHaveLength(5);
    expect(shell.one("ui-markdown").props.text).toContain("# Restarts");
    expect(shell.all("ui-empty")).toEqual([]);
    expect(shell.text()).not.toContain("locked");
  });
});

describe("a change the backend refuses", () => {
  it("tells a delete, an adoption and an unlisted page's delete in toasts with no Retry, and draws none of them", async () => {
    let adopting = { on: false };
    await start("tab", sample(), [], (h) => {
      breaking(h, "delete", READ_ONLY);
      breaking(h, "deleteOrphan", READ_ONLY);
      adopting = breaking(h, "adopt", READ_ONLY, false);
    });
    await act(shell.one("ui-icon-button", { label: "Add wiki/old.md to the wiki" }));
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "wiki-adopt", tone: "success", text: "old added to the wiki" })]);
    expect(shell.all("ui-callout")).toEqual([]);

    await act(shell.one("ui-icon-button", { label: "Delete Release checklist" }));
    await act(shell.one("ui-confirm"), "confirm");
    expect(shell.told("danger")).toEqual([`Could not delete Release checklist: ${READ_ONLY}`]);
    expect(last()).toMatchObject({ id: "wiki-delete", tone: "danger" });
    expect(last()?.action).toBeUndefined();
    expect(shell.all("ui-confirm")).toEqual([]);

    adopting.on = true;
    await act(shell.one("ui-icon-button", { label: "Add wiki/notes/draft.md to the wiki" }));
    expect(last()).toMatchObject({ id: "wiki-adopt", tone: "danger", text: `Could not add wiki/notes/draft.md to the wiki: ${READ_ONLY}` });
    await act(shell.one("ui-icon-button", { label: "Delete wiki/notes/draft.md" }));
    await act(shell.one("ui-confirm"), "confirm");
    expect(last()).toMatchObject({ id: "wiki-delete-unlisted", tone: "danger", text: `Could not delete wiki/notes/draft.md: ${READ_ONLY}` });
    expect(shell.toasts().every((t) => t.action === undefined)).toBe(true);
    expect(backend.docs.map((d) => d.name)).toContain("Release checklist");
    expect(backend.orphans).toHaveLength(1);
    expect(shell.text()).not.toContain("read-only");
    expect(shell.reds()).toEqual([]);
  });

  it("says a new page with no name under its field, then one not created in the dialog, keeping what was typed", async () => {
    let broken = { on: true };
    await start("tab", sample(), [], (h) => {
      broken = breaking(h, "create", READ_ONLY);
    });
    await act(shell.one("ui-page-toolbar"), "press", { key: "new" });
    await act(shell.one("ui-form-dialog"), "submit");
    expect(shell.fieldError("Name")).toBe("Enter a name.");
    expect(shell.toasts()).toEqual([]);
    expect(shell.calls.some((c) => c.handler === "create")).toBe(false);
    await act(shell.one("ui-text-field", { label: "Name" }), "input", { value: " Backlinks " });
    await act(shell.one("ui-form-dialog"), "submit");
    expect(shell.one("ui-form-dialog").props).toMatchObject({ error: `Could not create Backlinks: ${READ_ONLY}`, cause: READ_ONLY, busy: false });
    expect(shell.toasts()).toEqual([]);
    expect(shell.one("ui-text-field", { label: "Name" }).props.value).toBe(" Backlinks ");
    expect(shell.reds()).toEqual([]);
    // Done again, it is created, said in one success toast.
    broken.on = false;
    await act(shell.one("ui-form-dialog"), "submit");
    expect(backend.docs.map((d) => d.name)).toContain("Backlinks");
    expect(shell.all("ui-text-field", { label: "Name" })).toEqual([]);
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "wiki-new-page", tone: "success", text: "Page created" })]);
  });

  it("refuses a too-long page name with the limit, and a refused long name is cut in the dialog's error", async () => {
    let broken = { on: false };
    await start("tab", sample(), [], (h) => {
      broken = breaking(h, "create", READ_ONLY);
    });
    await act(shell.one("ui-page-toolbar"), "press", { key: "new" });
    await act(shell.one("ui-text-field", { label: "Name" }), "input", { value: "a".repeat(400) });
    await act(shell.one("ui-form-dialog"), "submit");
    expect(shell.fieldError("Name")).toBe("Enter a name of at most 200 characters.");
    expect(shell.calls.some((c) => c.handler === "create")).toBe(false);
    // A name the form lets through but the backend refuses is never repeated in full.
    broken.on = true;
    await act(shell.one("ui-text-field", { label: "Name" }), "input", { value: "b".repeat(150) });
    await act(shell.one("ui-form-dialog"), "submit");
    expect(shell.one("ui-form-dialog").props.error).toBe(`Could not create ${"b".repeat(40)}…: ${READ_ONLY}`);
  });

  it("says settings not saved in the dialog, keeping it open, and tells a source not removed", async () => {
    let broken = { on: true };
    await start("tab", sample(), ["d1"], (h) => {
      broken = breaking(h, "update", READ_ONLY);
    });
    await act(shell.one("ui-page-toolbar"), "press", { key: "settings" });
    await act(shell.one("ui-form-dialog"), "submit");
    expect(shell.one("ui-form-dialog").props).toMatchObject({ open: true, title: "Settings of Design principles", error: `Could not save Design principles: ${READ_ONLY}`, cause: READ_ONLY });
    expect(shell.toasts()).toEqual([]);
    expect(shell.reds()).toEqual([]);
    await act(shell.one("ui-form-dialog"), "close", { reason: "button" });

    await act(shell.one("ui-disclosure"), "toggle", { open: true });
    await act(shell.one("ui-icon-button", { label: "Remove the source README.md" }));
    expect(last()).toMatchObject({ id: "wiki-sources", tone: "danger", text: `Could not remove the source README.md: ${READ_ONLY}` });
    expect(backend.docs[0]?.sources).toHaveLength(2);
    expect(shell.text()).not.toContain("read-only");
    expect(shell.reds()).toEqual([]);
    // Removed once the backend takes it, in the place of its failure.
    broken.on = false;
    await act(shell.one("ui-icon-button", { label: "Remove the source README.md" }));
    expect(backend.docs[0]?.sources).toEqual([{ kind: "text", text: "Keep it short." }]);
    expect(shell.toasts().map((t) => [t.id, t.tone])).toEqual([["wiki-sources", "danger"], ["wiki-sources", "success"]]);
  });
});

describe("a source removal that runs on", () => {
  it("says it started only once it has run for a while, then how it ended, in the same toast", async () => {
    let answer: () => void = () => {};
    let failing = false;
    const b = sample();
    b.docs[0]?.sources.push({ kind: "file", path: "a.rs" }, { kind: "file", path: "b.rs" });
    await start("tab", b, ["d1"], (h) => {
      const update = h.update;
      if (!update) throw new Error("no update");
      h.update = (a) =>
        new Promise((resolve, reject) => {
          answer = () => (failing ? reject(new Error(READ_ONLY)) : resolve(Promise.resolve().then(() => update(a))));
        });
    });
    // The timers are the test's from here: the save is held, and time moves when the test says.
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "Date"], now: Date.now() });
    // `ms` pass, then enough 1 ms turns for an answer and the reads that follow it to come and go
    // (a timer set while the clock ticks is due 1 ms later).
    const turn = async (ms = 0): Promise<void> => {
      await vi.advanceTimersByTimeAsync(ms);
      for (let i = 0; i < 12; i += 1) await vi.advanceTimersByTimeAsync(1);
    };
    const told = () => shell.toasts().map((t) => [t.id, t.tone, t.text]);
    shell.event(shell.one("ui-disclosure"), "toggle", { open: true });
    await turn();
    const removing = async (name: string): Promise<void> => {
      shell.event(shell.one("ui-icon-button", { label: `Remove the source ${name}` }), "press");
      await turn();
      expect(shell.calls.at(-1)?.handler).toBe("update");
    };
    await removing("README.md");
    await turn(SLOW_MS / 2);
    expect(told()).toEqual([]);
    await turn(SLOW_MS / 2);
    expect(told()).toEqual([["wiki-sources", "neutral", "Saving the sources of Design principles…"]]);
    answer();
    await turn();
    expect(told()).toEqual([["wiki-sources", "neutral", "Saving the sources of Design principles…"], ["wiki-sources", "success", "Source removed"]]);

    // One that ends sooner says only that it worked.
    await removing("a.rs");
    answer();
    await turn();
    await turn(SLOW_MS);
    expect(told().slice(2)).toEqual([["wiki-sources", "success", "Source removed"]]);

    // One that fails after its start was told takes the start's place.
    failing = true;
    await removing("b.rs");
    await turn(SLOW_MS);
    expect(told().at(-1)).toEqual(["wiki-sources", "neutral", "Saving the sources of Design principles…"]);
    answer();
    await turn();
    expect(told().at(-1)).toEqual(["wiki-sources", "danger", `Could not remove the source b.rs: ${READ_ONLY}`]);
    expect(told()).toHaveLength(5);
    expect(shell.refused).toEqual([]);
  });
});

describe("the Pages pane when a read fails", () => {
  it("tells a wiki that cannot be read in a toast with Retry, and says Wiki not loaded in its place", async () => {
    const b = sample();
    b.failList = "the disk is gone";
    await start("pages", b);
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "wiki-pane-list", tone: "danger", text: WHY, action: { label: "Retry" } })]);
    expect(shell.text()).toContain("Wiki not loaded Retry");
    expect(shell.all("ui-spinner")).toEqual([]);
    expect(shell.text()).not.toContain("disk is gone");
    expect(shell.reds()).toEqual([]);
    // Read again by itself, failing the same: not told twice. The person's Retry is.
    await changed();
    expect(shell.toasts()).toHaveLength(1);
    await act(shell.byText("ui-button", "Retry"));
    expect(shell.toasts().map((t) => t.id)).toEqual(["wiki-pane-list", "wiki-pane-list"]);
    b.failList = null;
    await act(shell.byText("ui-button", "Retry"));
    expect(shell.all("ui-tree")).toHaveLength(1);
    expect(shell.text()).not.toContain("not loaded");
    // A later read that fails keeps the tree; the toast's Retry reads again.
    b.failList = "the disk is gone";
    await changed();
    expect(shell.toasts()).toHaveLength(3);
    expect(shell.all("ui-tree")).toHaveLength(1);
    expect(shell.text()).not.toContain("not loaded");
    b.failList = null;
    const reads = shell.calls.filter((c) => c.handler === "list").length;
    shell.pressToast("wiki-pane-list");
    await shell.settle();
    expect(shell.calls.filter((c) => c.handler === "list")).toHaveLength(reads + 1);
    expect(shell.toasts()).toHaveLength(3);
  });

  it("tells a search that failed in a toast with Retry, and says Results not loaded in its place", async () => {
    let broken = { on: true };
    await start("pages", sample(), [], (h) => {
      broken = breaking(h, "search", "the pages are too many");
    });
    const field = () => shell.one("ui-text-field", { label: "Search the wiki" });
    await act(field(), "input", { value: "restar" });
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "wiki-search", tone: "danger", text: "Could not search: the pages are too many", action: { label: "Retry" } })]);
    expect(shell.text()).toContain("Results not loaded Retry");
    expect(shell.all("ui-spinner")).toEqual([]);
    expect(shell.text()).not.toContain("too many");
    expect(shell.reds()).toEqual([]);
    // The wiki read again asks the search again: failing the same, it is not told twice.
    await changed();
    expect(shell.toasts()).toHaveLength(1);
    // A key typed is the person's: told again, in the place of its toast.
    await act(field(), "input", { value: "restart" });
    expect(shell.toasts().map((t) => t.id)).toEqual(["wiki-search", "wiki-search"]);
    broken.on = false;
    await act(shell.byText("ui-button", "Retry"));
    expect(shell.textOf(shell.one("ui-list-item", { key: "d3" }))).toBe("Restarts");
    expect(shell.text()).not.toContain("not loaded");
    // And from the toast's own button.
    broken.on = true;
    await act(field(), "input", { value: "restarts" });
    expect(shell.text()).toContain("Results not loaded");
    broken.on = false;
    shell.pressToast("wiki-search");
    await shell.settle();
    expect(shell.one("ui-list-item", { key: "d3" })).toBeTruthy();
    expect(shell.toasts()).toHaveLength(3);
    // An emptied field shows the tree again.
    await act(field(), "input", { value: "" });
    expect(shell.all("ui-tree")).toHaveLength(1);
  });
});
