// What the Mockups tab and the Mockups pane do when something fails (views/failures.ts; plugin
// authoring guide › Failures and starts go through toasts): a failed read is a danger toast with what
// failed, the backend's words and Retry, and its place says what is missing in the muted colour with
// Retry; a name that will not do is said under its field, a dialog refused stays open with the
// refusal as its error, a delete refused is a danger toast, and nothing of it is drawn in red in the
// layout. A dialog is busy while its write runs. A source that cannot be drawn live is the mockup's
// own state: it stays on screen.

import { beforeEach, describe, expect, it, vi } from "vitest";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";
import "./loadViews.ts";

let shell: FakeShell;

const mockup = (id: string) => {
  const at = id.lastIndexOf("/");
  return { id, name: id.slice(at + 1), dir: at < 0 ? "" : id.slice(0, at), kind: "ui", path: `.papote/mockups/${id}.ui.json`, bytes: 10 };
};
const SOURCE = '{ "tag": "ui-text", "children": ["Hello"] }';
const idOf = (name: unknown, dir: unknown) => (dir === "" ? String(name) : `${String(dir)}/${String(name)}`);

/** A stand-in backend holding the mockups `ids`. */
function backend(...ids: string[]): { ids: string[]; handlers: Record<string, Handler> } {
  const b = {
    ids: [...ids],
    handlers: {
      list: () => ({ state: "ok", folder: ".papote/mockups", mockups: b.ids.map(mockup) }),
      get: ({ id }) => ({ ...mockup(String(id)), source: SOURCE }),
      create: ({ name, dir }) => {
        b.ids.push(idOf(name, dir));
        return mockup(idOf(name, dir));
      },
      move: ({ id, name, dir }) => {
        b.ids = b.ids.map((i) => (i === id ? idOf(name, dir) : i));
        return mockup(idOf(name, dir));
      },
      delete: ({ id }) => {
        b.ids = b.ids.filter((i) => i !== id);
        return {};
      },
    } as Record<string, Handler>,
  };
  return b;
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

async function start(view: "tab" | "pane", handlers: Record<string, Handler>, path: string[] = []): Promise<void> {
  shell = new FakeShell(handlers);
  shell.install();
  vi.resetModules();
  if (view === "tab") {
    await import("../views/tab.ts");
    shell.init(path);
  } else {
    await import("../views/pane.ts");
    shell.initPane(path);
  }
  await shell.settle();
  expect(shell.refused).toEqual([]);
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

async function go(path: string[]): Promise<void> {
  shell.go(path);
  await shell.settle();
}

const last = () => shell.toasts().at(-1);
const WHY = "Could not read the mockups: the disk is gone";
const READ_ONLY = "the folder is read-only";

beforeEach(() => {
  vi.useRealTimers();
});

describe("the tab when the mockups cannot be read", () => {
  it("tells it in a toast with Retry, and says Mockups not loaded in its place", async () => {
    const b = backend("Home");
    const broken = breaking(b.handlers, "list", "the disk is gone");
    await start("tab", b.handlers);
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "mockups-tab-list", tone: "danger", text: WHY, action: { label: "Retry" } })]);
    expect(shell.one("ui-empty").props).toEqual({ title: "Mockups not loaded" });
    expect(shell.all("ui-spinner")).toEqual([]);
    expect(shell.text()).not.toContain("disk is gone");
    expect(shell.reds()).toEqual([]);
    // The tab shown again reads again by itself: the same failure is not told twice.
    await go([]);
    expect(shell.toasts()).toHaveLength(1);
    // The person's Retry tells it again, in the place of its toast.
    await act(shell.byText("ui-button", "Retry"));
    expect(shell.toasts().map((t) => t.id)).toEqual(["mockups-tab-list", "mockups-tab-list"]);
    broken.on = false;
    shell.pressToast("mockups-tab-list");
    await shell.settle();
    expect(shell.all("ui-empty")).toEqual([]);
    expect(shell.byText("ui-link", "Home")).toBeTruthy();
    expect(shell.toasts()).toHaveLength(2);
  });

  it("keeps the listing when a later read fails, with no line about it, and tells a new failure only", async () => {
    const b = backend("Home");
    const broken = breaking(b.handlers, "list", "the disk is gone", false);
    await start("tab", b.handlers);
    broken.on = true;
    await changed();
    expect(shell.told("danger")).toEqual([WHY]);
    await changed();
    expect(shell.toasts()).toHaveLength(1);
    expect(shell.byText("ui-link", "Home")).toBeTruthy();
    expect(shell.text()).not.toContain("disk is gone");
    expect(shell.reds()).toEqual([]);
    // Refresh is the person's: told again.
    await act(shell.one("ui-page-toolbar"), "press", { key: "refresh" });
    expect(shell.toasts()).toHaveLength(2);
    // Read again, then failing again: a new failure, told.
    broken.on = false;
    await changed();
    broken.on = true;
    await changed();
    expect(shell.told("danger")).toEqual([WHY, WHY, WHY]);
  });
});

describe("the tab when a mockup cannot be read", () => {
  it("tells it in a toast with Retry, says Mockup not loaded in its place, and keeps a mockup read before", async () => {
    const b = backend("Home", "auth/Sign in");
    const broken = breaking(b.handlers, "get", "the file is locked");
    await start("tab", b.handlers, ["Home"]);
    const why = "Could not read Home: the file is locked";
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "mockups-mockup", tone: "danger", text: why, action: { label: "Retry" } })]);
    expect(shell.one("ui-empty").props).toEqual({ title: "Mockup not loaded" });
    expect(shell.one("ui-page-header").props.title).toBe("Home");
    expect(shell.byText("ui-button", "All mockups")).toBeTruthy();
    expect(shell.all("ui-spinner")).toEqual([]);
    expect(shell.text()).not.toContain("locked");
    expect(shell.reds()).toEqual([]);
    // Left and opened again, it is told again; another mockup's is its own failure.
    await go([]);
    await go(["Home"]);
    expect(shell.told("danger")).toEqual([why, why]);
    await go(["auth", "Sign in"]);
    expect(last()?.text).toBe("Could not read Sign in: the file is locked");
    await go(["Home"]);
    expect(shell.toasts()).toHaveLength(4);

    broken.on = false;
    await act(shell.byText("ui-button", "Retry"));
    expect(shell.one("ui-segmented").props.value).toBe("live");
    expect(shell.toasts()).toHaveLength(4);
    // A later read that fails keeps the mockup shown, and is told once.
    broken.on = true;
    await changed();
    await changed();
    expect(shell.toasts()).toHaveLength(5);
    expect(shell.one("ui-segmented").props.value).toBe("live");
    expect(shell.all("ui-empty")).toEqual([]);
    expect(shell.text()).not.toContain("locked");
    expect(shell.reds()).toEqual([]);
  });

  it("keeps a source that cannot be drawn live on screen: the mockup's own state, told in no toast", async () => {
    const b = backend("Home");
    b.handlers.get = ({ id }) => ({ ...mockup(String(id)), source: "not a tree" });
    await start("tab", b.handlers, ["Home"]);
    expect(shell.text()).toContain("This mockup cannot be drawn live:");
    expect(shell.toasts()).toEqual([]);
  });
});

describe("a change the backend refuses", () => {
  it("tells a mockup not deleted in a toast with no Retry, and draws none of it", async () => {
    const b = backend("Home", "Other");
    const broken = breaking(b.handlers, "delete", READ_ONLY, false);
    await start("tab", b.handlers);
    // One renamed first: one success toast says so, nothing above the listing does.
    await act(shell.one("ui-icon-button", { label: "Rename or move Other" }));
    await act(shell.one("ui-text-field", { label: "Name" }), "input", { value: "Else" });
    await act(shell.one("ui-form-dialog"), "submit");
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "mockups-move", tone: "success", text: "Saved" })]);
    expect(shell.all("ui-callout")).toEqual([]);

    broken.on = true;
    await act(shell.one("ui-icon-button", { label: "Delete Home" }));
    await act(shell.one("ui-confirm"), "confirm");
    expect(last()).toMatchObject({ id: "mockups-delete", tone: "danger", text: `Could not delete Home: ${READ_ONLY}` });
    expect(last()?.action).toBeUndefined();
    expect(shell.all("ui-confirm")).toEqual([]);
    expect(b.ids).toEqual(["Home", "Else"]);
    expect(shell.text()).not.toContain("read-only");
    expect(shell.reds()).toEqual([]);
    // Deleted once the backend takes it, said in the place of the failure.
    broken.on = false;
    await act(shell.one("ui-icon-button", { label: "Delete Home" }));
    await act(shell.one("ui-confirm"), "confirm");
    expect(b.ids).toEqual(["Else"]);
    expect(last()).toMatchObject({ id: "mockups-delete", tone: "success", text: "Home deleted" });
  });

  it("says a new mockup's name that will not do under its field, then one not created in the dialog, keeping what was typed", async () => {
    const b = backend("Home", "auth/Sign in");
    const broken = breaking(b.handlers, "create", READ_ONLY);
    await start("tab", b.handlers);
    await act(shell.one("ui-page-toolbar"), "press", { key: "new" });
    expect(shell.one("ui-form-dialog").props).toMatchObject({ submitLabel: "Create mockup", busy: false });
    await act(shell.one("ui-form-dialog"), "submit");
    const nameError = () => shell.one("ui-text-field", { label: "Name" }).props.error;
    expect(nameError()).toBe("Enter a name.");
    // A name taken in that folder, ignoring case; the same name in another folder is free.
    await act(shell.one("ui-text-field", { label: "Name" }), "input", { value: " sign IN " });
    expect(nameError()).toBeUndefined();
    await act(shell.one("ui-combobox", { label: "Folder" }), "input", { value: " auth\\ " });
    await act(shell.one("ui-form-dialog"), "submit");
    expect(nameError()).toBe("This folder has a mockup named “Sign in”: enter another name.");
    await act(shell.one("ui-text-field", { label: "Name" }), "input", { value: "x".repeat(101) });
    await act(shell.one("ui-form-dialog"), "submit");
    expect(nameError()).toBe("Enter a name of at most 100 characters.");
    expect(shell.calls.some((c) => c.handler === "create")).toBe(false);
    await act(shell.one("ui-combobox", { label: "Folder" }), "input", { value: "" });
    await act(shell.one("ui-text-field", { label: "Name" }), "input", { value: " Sign in " });
    await act(shell.one("ui-form-dialog"), "submit");
    expect(shell.one("ui-form-dialog").props).toMatchObject({ open: true, title: "New mockup", error: `Could not create Sign in: ${READ_ONLY}`, cause: READ_ONLY });
    expect(shell.toasts()).toEqual([]);
    expect(shell.reds()).toEqual([]);
    // Done again, it is created and opened, and one success toast says so.
    broken.on = false;
    await act(shell.one("ui-form-dialog"), "submit");
    expect(b.ids).toEqual(["Home", "auth/Sign in", "Sign in"]);
    expect(shell.sent("navigate").at(-1)).toMatchObject({ path: ["Sign in"] });
    await go(["Sign in"]);
    expect(shell.all("ui-form-dialog")).toEqual([]);
    expect(shell.one("ui-page-header").props.title).toBe("Sign in");
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "mockups-new", tone: "success", text: "Mockup created" })]);
  });

  it("says a rename with no name under its field, then one not saved in the dialog, keeping it open", async () => {
    const b = backend("Home");
    breaking(b.handlers, "move", READ_ONLY);
    await start("tab", b.handlers, ["Home"]);
    await act(shell.one("ui-page-toolbar"), "press", { key: "move" });
    await act(shell.one("ui-text-field", { label: "Name" }), "input", { value: "  " });
    await act(shell.one("ui-form-dialog"), "submit");
    expect(shell.one("ui-text-field", { label: "Name" }).props.error).toBe("Enter a name.");
    expect(shell.calls.some((c) => c.handler === "move")).toBe(false);
    // Its own name is not taken by itself.
    await act(shell.one("ui-text-field", { label: "Name" }), "input", { value: "home" });
    await act(shell.one("ui-form-dialog"), "submit");
    expect(shell.one("ui-form-dialog").props).toMatchObject({ open: true, title: "Rename or move Home", error: `Could not save Home: ${READ_ONLY}` });
    expect(shell.toasts()).toEqual([]);
    expect(b.ids).toEqual(["Home"]);
    expect(shell.reds()).toEqual([]);
  });
});

describe("a write that runs", () => {
  it("makes its dialog busy meanwhile, and a second submit or confirm does nothing", async () => {
    const b = backend("One", "Two");
    const held: Record<string, () => void> = {};
    for (const name of ["move", "delete"]) {
      const real = b.handlers[name] as Handler;
      b.handlers[name] = (a) => new Promise((resolve) => {
        held[name] = () => resolve(real(a));
      });
    }
    await start("tab", b.handlers);
    await act(shell.one("ui-icon-button", { label: "Rename or move One" }));
    shell.event(shell.one("ui-form-dialog"), "submit");
    await vi.waitFor(() => expect(shell.one("ui-form-dialog").props.busy).toBe(true));
    shell.event(shell.one("ui-form-dialog"), "submit");
    held.move?.();
    await vi.waitFor(() => expect(shell.all("ui-form-dialog")).toEqual([]));

    shell.event(shell.one("ui-icon-button", { label: "Delete Two" }), "press");
    await vi.waitFor(() => expect(shell.one("ui-confirm").props.busy).toBe(false));
    shell.event(shell.one("ui-confirm"), "confirm");
    await vi.waitFor(() => expect(shell.one("ui-confirm").props.busy).toBe(true));
    shell.event(shell.one("ui-confirm"), "confirm");
    shell.event(shell.one("ui-confirm"), "close", { reason: "escape" });
    held.delete?.();
    await vi.waitFor(() => expect(shell.all("ui-confirm")).toEqual([]));
    await shell.settle();
    expect(shell.calls.filter((c) => c.handler === "move" || c.handler === "delete")).toHaveLength(2);
    expect(shell.told("success")).toEqual(["Saved", "Two deleted"]);
    expect(b.ids).toEqual(["One"]);
  });
});

describe("the Mockups pane when the mockups cannot be read", () => {
  it("tells it in a toast with Retry, and says Mockups not loaded in its place", async () => {
    const b = backend("Home");
    const broken = breaking(b.handlers, "list", "the disk is gone");
    await start("pane", b.handlers);
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "mockups-pane-list", tone: "danger", text: WHY, action: { label: "Retry" } })]);
    expect(shell.text()).toContain("Mockups not loaded Retry");
    expect(shell.all("ui-spinner")).toEqual([]);
    expect(shell.text()).not.toContain("disk is gone");
    expect(shell.reds()).toEqual([]);
    // Read again by itself, failing the same: not told twice. The person's Retry is.
    await changed();
    expect(shell.toasts()).toHaveLength(1);
    await act(shell.byText("ui-button", "Retry"));
    expect(shell.toasts().map((t) => t.id)).toEqual(["mockups-pane-list", "mockups-pane-list"]);
    broken.on = false;
    await act(shell.byText("ui-button", "Retry"));
    expect(shell.all("ui-tree")).toHaveLength(1);
    expect(shell.text()).not.toContain("not loaded");
    // A later read that fails keeps the tree; the toast's Retry reads again.
    broken.on = true;
    await changed();
    expect(shell.toasts()).toHaveLength(3);
    expect(shell.all("ui-tree")).toHaveLength(1);
    expect(shell.text()).not.toContain("not loaded");
    broken.on = false;
    const reads = shell.calls.filter((c) => c.handler === "list").length;
    shell.pressToast("mockups-pane-list");
    await shell.settle();
    expect(shell.calls.filter((c) => c.handler === "list")).toHaveLength(reads + 1);
    expect(shell.toasts()).toHaveLength(3);
  });
});
