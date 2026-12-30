// The Wiki tab's dialogs and writes against a stand-in shell and backend: a rename's hint, a page not
// written yet and its way to Files (its file made first when missing), the dialogs busy while their
// write runs (a second submit doing nothing), a refusal after the dialog was closed, and a delete busy.

import { beforeEach, describe, expect, it, vi } from "vitest";
import { FakeBackend } from "./fakeBackend.ts";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";
import "./loadTab.ts";

let shell: FakeShell;
let backend: FakeBackend;

async function start(b: FakeBackend, path: string[] = [], change: (handlers: Record<string, Handler>) => void = () => {}): Promise<void> {
  backend = b;
  const handlers = b.handlers();
  change(handlers);
  shell = new FakeShell(handlers);
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(path);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function act(n: Node, name = "press", payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** Makes the handler `name` wait until the answered `release` is called. */
function holding(handlers: Record<string, Handler>, name: string): { release: () => void } {
  const real = handlers[name];
  if (!real) throw new Error(`no ${name}`);
  const held = { release: () => {} };
  handlers[name] = (a) => new Promise((resolve) => {
    held.release = () => resolve(Promise.resolve().then(() => real(a)));
  });
  return held;
}

function sample(): FakeBackend {
  const b = new FakeBackend();
  b.add("Design principles", { id: "d1", documentation: "# Design" });
  b.add("Release checklist", { id: "d2", description: "What to check before a release." });
  b.add("Restarts", { id: "d3", dir: "runner", documentation: "# Restarts" });
  return b;
}

beforeEach(() => {
  vi.useRealTimers();
});

describe("a rename's hint", () => {
  async function renameHint(): Promise<string> {
    await start(backend, ["d3"]);
    await act(shell.one("ui-page-toolbar"), "press", { key: "settings" });
    await act(shell.one("ui-text-field", { label: "Name" }), "input", { value: "Restarting a run" });
    shell.context(["d3"]);
    await shell.settle();
    return String(shell.one("ui-text-field", { label: "Name" }).props.hint ?? "");
  }

  it("says the links are rewritten, unless the backend says it does not", async () => {
    backend = sample();
    expect(await renameHint()).toContain("Links to it are rewritten");
    backend = sample();
    backend.rewriteLinks = false;
    expect(await renameHint()).not.toContain("Links to it are rewritten");
  });
});

describe("a page not written yet", () => {
  it("says so with its description and a primary Write it in Files, its file made first, then opened as Text", async () => {
    await start(sample(), ["d2"]);
    expect(shell.one("ui-empty").props).toMatchObject({ title: "This page is not written yet", text: "What to check before a release." });
    const write = shell.byText("ui-button", "Write it in Files");
    expect(write.props.tone).toBe("primary");
    await act(write);
    expect(shell.calls.filter((c) => c.handler === "update")).toEqual([{ handler: "update", args: { id: "d2" } }]);
    expect(shell.sent("navigate").at(-1)).toMatchObject({ route: "papote:files/.papote/wiki/release-checklist.md?view=text" });
  });

  it("tells a file that could not be made, and opens nothing", async () => {
    await start(sample(), ["d2"], (h) => {
      h.update = () => {
        throw new Error("the folder is read-only");
      };
    });
    await act(shell.one("ui-page-toolbar"), "press", { key: "edit" });
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "wiki-write", tone: "danger", text: "Could not make the file of Release checklist: the folder is read-only" })]);
    expect(shell.sent("navigate")).toEqual([]);
  });

  it("folds every action of the header, Edit in Files last, with short labels", async () => {
    await start(sample(), ["d1"]);
    expect(shell.one("ui-page-toolbar").props.items).toMatchObject([
      { key: "edit", label: "Edit in Files", show: "auto" },
      { key: "settings", label: "Page settings", show: "auto" },
      { key: "delete", label: "Delete page", show: "auto" },
    ]);
  });
});

describe("a dialog's write", () => {
  it("makes the dialog busy while it runs, and a second submit does nothing", async () => {
    let held = { release: () => {} };
    await start(sample(), ["d1"], (h) => {
      held = holding(h, "update");
    });
    await act(shell.one("ui-page-toolbar"), "press", { key: "settings" });
    shell.event(shell.one("ui-form-dialog"), "submit");
    await vi.waitFor(() => expect(shell.one("ui-form-dialog").props.busy).toBe(true));
    shell.event(shell.one("ui-form-dialog"), "submit");
    held.release();
    await vi.waitFor(() => expect(shell.all("ui-form-dialog")).toEqual([]));
    await shell.settle();
    expect(shell.calls.filter((c) => c.handler === "update")).toHaveLength(1);
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "wiki-settings", tone: "success", text: "Saved" })]);
  });

  it("tells a refusal in a toast when the dialog was closed meanwhile", async () => {
    const held = { release: () => {} };
    await start(sample(), [], (h) => {
      h.create = () => new Promise((_, reject) => {
        held.release = () => reject(new Error("the index changed"));
      });
    });
    await act(shell.one("ui-page-toolbar"), "press", { key: "new" });
    await act(shell.one("ui-text-field", { label: "Name" }), "input", { value: "Backlinks" });
    shell.event(shell.one("ui-form-dialog"), "submit");
    await vi.waitFor(() => expect(shell.one("ui-form-dialog").props.busy).toBe(true));
    shell.event(shell.one("ui-form-dialog"), "close", { reason: "escape" });
    held.release();
    await vi.waitFor(() => expect(shell.told("danger")).toEqual(["Could not create Backlinks: the index changed"]));
    expect(shell.all("ui-form-dialog")).toEqual([]);
  });

  it("drops a source field's error when the type changes", async () => {
    await start(sample(), ["d1"]);
    await act(shell.one("ui-disclosure"), "toggle", { open: true });
    expect(shell.text()).toContain("No sources yet");
    await act(shell.byText("ui-button", "Add source"));
    await act(shell.one("ui-form-dialog"), "submit");
    expect(shell.fieldError("File path")).toBe("Enter a file path.");
    await act(shell.one("ui-segmented"), "change", { value: "text" });
    await act(shell.one("ui-form-dialog"), "submit");
    expect(shell.fieldError("Note, quote or requirement")).toBe("Enter a note.");
    await act(shell.one("ui-text-area", { label: "Note, quote or requirement" }), "input", { value: "Keep it short." });
    expect(shell.fieldError("Note, quote or requirement")).toBeUndefined();
    await act(shell.one("ui-form-dialog"), "submit");
    expect(backend.docs[0]?.sources).toEqual([{ kind: "text", text: "Keep it short." }]);
  });
});

describe("a delete confirmed", () => {
  it("makes its dialog busy while it runs, and a second confirm does nothing", async () => {
    let held = { release: () => {} };
    await start(sample(), [], (h) => {
      held = holding(h, "delete");
    });
    await act(shell.one("ui-icon-button", { label: "Delete Design principles" }));
    shell.event(shell.one("ui-confirm"), "confirm");
    await vi.waitFor(() => expect(shell.one("ui-confirm").props.busy).toBe(true));
    shell.event(shell.one("ui-confirm"), "confirm");
    shell.event(shell.one("ui-icon-button", { label: "Delete Release checklist" }), "press");
    held.release();
    await vi.waitFor(() => expect(shell.all("ui-confirm")).toEqual([]));
    await shell.settle();
    expect(shell.calls.filter((c) => c.handler === "delete")).toHaveLength(1);
    expect(shell.told("success")).toEqual(["Design principles deleted"]);
  });
});
