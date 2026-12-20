// What the Mockups tab and the Mockups pane do when something fails (views/failures.ts; plugin
// authoring guide › Failures and starts go through toasts): the failure is a danger toast with what
// failed and the backend's words (and Retry for a read), its place says what is missing in the muted
// colour with Retry, a dialog refused stays open, and nothing of it is drawn in red. A write that
// runs on says so, then how it ended, in one toast. A source that cannot be drawn live is the
// mockup's own state: it stays on screen.

import { beforeEach, describe, expect, it, vi } from "vitest";
import { SLOW_MS } from "@papote/plugin/view";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";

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
    // One renamed first: what it came to is said above the listing.
    await act(shell.one("ui-icon-button", { label: "Rename or move Other" }));
    await act(shell.one("ui-text-field", { label: "Name" }), "input", { value: "Else" });
    await act(shell.one("ui-form-dialog"), "submit");
    expect(shell.textOf(shell.one("ui-callout", { tone: "success" }))).toBe("Saved as .papote/mockups/Else.ui.json.");
    expect(shell.toasts()).toEqual([]);

    broken.on = true;
    await act(shell.one("ui-icon-button", { label: "Delete Home" }));
    await act(shell.one("ui-confirm"), "confirm");
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "mockups-delete", tone: "danger", text: `Could not delete Home: ${READ_ONLY}` })]);
    expect(last()?.action).toBeUndefined();
    expect(shell.all("ui-confirm")).toEqual([]);
    // What the rename came to is no longer said.
    expect(shell.all("ui-callout")).toEqual([]);
    expect(b.ids).toEqual(["Home", "Else"]);
    expect(shell.text()).not.toContain("read-only");
    expect(shell.reds()).toEqual([]);
    // Deleted once the backend takes it: the listing says so, no toast does.
    broken.on = false;
    await act(shell.one("ui-icon-button", { label: "Delete Home" }));
    await act(shell.one("ui-confirm"), "confirm");
    expect(b.ids).toEqual(["Else"]);
    expect(shell.textOf(shell.one("ui-callout", { tone: "success" }))).toBe("Home was deleted.");
    expect(shell.toasts()).toHaveLength(1);
  });

  it("tells a new mockup with no name, then one not made, and keeps the dialog with what was typed", async () => {
    const b = backend("Home");
    const broken = breaking(b.handlers, "create", READ_ONLY);
    await start("tab", b.handlers);
    await act(shell.one("ui-page-toolbar"), "press", { key: "new" });
    await act(shell.one("ui-form-dialog"), "submit");
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "mockups-new", tone: "danger", text: "A mockup needs a name." })]);
    expect(shell.calls.some((c) => c.handler === "create")).toBe(false);
    await act(shell.one("ui-text-field", { label: "Name" }), "input", { value: " Sign in " });
    await act(shell.one("ui-form-dialog"), "submit");
    expect(last()).toMatchObject({ id: "mockups-new", tone: "danger", text: `Could not make Sign in: ${READ_ONLY}` });
    expect(last()?.action).toBeUndefined();
    expect(shell.one("ui-form-dialog").props).toMatchObject({ open: true, title: "New mockup" });
    expect(shell.text()).not.toContain("read-only");
    expect(shell.reds()).toEqual([]);
    // Done again, it is made and opened, and no toast says so.
    broken.on = false;
    await act(shell.one("ui-form-dialog"), "submit");
    expect(b.ids).toEqual(["Home", "Sign in"]);
    expect(shell.sent("navigate").at(-1)).toMatchObject({ path: ["Sign in"] });
    await go(["Sign in"]);
    expect(shell.all("ui-form-dialog")).toEqual([]);
    expect(shell.one("ui-page-header").props.title).toBe("Sign in");
    expect(shell.toasts()).toHaveLength(2);
  });

  it("tells a rename with no name, then one not saved, keeping the dialog open with no line of its own", async () => {
    const b = backend("Home");
    breaking(b.handlers, "move", READ_ONLY);
    await start("tab", b.handlers, ["Home"]);
    await act(shell.one("ui-page-toolbar"), "press", { key: "move" });
    await act(shell.one("ui-text-field", { label: "Name" }), "input", { value: "  " });
    await act(shell.one("ui-form-dialog"), "submit");
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "mockups-move", tone: "danger", text: "A mockup needs a name." })]);
    expect(shell.calls.some((c) => c.handler === "move")).toBe(false);
    await act(shell.one("ui-text-field", { label: "Name" }), "input", { value: "Start" });
    await act(shell.one("ui-form-dialog"), "submit");
    expect(last()).toMatchObject({ id: "mockups-move", tone: "danger", text: `Could not save Home: ${READ_ONLY}` });
    expect(last()?.action).toBeUndefined();
    expect(shell.one("ui-form-dialog").props).toMatchObject({ open: true, title: "Rename or move Home" });
    expect(b.ids).toEqual(["Home"]);
    expect(shell.text()).not.toContain("read-only");
    expect(shell.reds()).toEqual([]);
  });
});

describe("a delete that runs on", () => {
  it("says it started only once it has run for a while, then how it ended, in the same toast", async () => {
    const b = backend("One", "Two", "Three");
    let answer: () => void = () => {};
    let failing = false;
    const remove = b.handlers.delete;
    if (!remove) throw new Error("no delete");
    b.handlers.delete = (a) =>
      new Promise((resolve, reject) => {
        answer = () => (failing ? reject(new Error(READ_ONLY)) : resolve(remove(a)));
      });
    await start("tab", b.handlers);
    // The timers are the test's from here: the delete is held, and time moves when the test says.
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "Date"], now: Date.now() });
    // `ms` pass, then enough 1 ms turns for an answer and the reads that follow it to come and go
    // (a timer set while the clock ticks is due 1 ms later).
    const turn = async (ms = 0): Promise<void> => {
      await vi.advanceTimersByTimeAsync(ms);
      for (let i = 0; i < 12; i += 1) await vi.advanceTimersByTimeAsync(1);
    };
    const told = () => shell.toasts().map((t) => [t.id, t.tone, t.text]);
    const remove1 = async (name: string): Promise<void> => {
      shell.event(shell.one("ui-icon-button", { label: `Delete ${name}` }), "press");
      await turn();
      shell.event(shell.one("ui-confirm"), "confirm");
      await turn();
      expect(shell.calls.at(-1)?.handler).toBe("delete");
    };
    await remove1("One");
    await turn(SLOW_MS / 2);
    expect(told()).toEqual([]);
    await turn(SLOW_MS / 2);
    expect(told()).toEqual([["mockups-delete", "neutral", "Deleting One…"]]);
    answer();
    await turn();
    expect(told().at(-1)).toEqual(["mockups-delete", undefined, "One was deleted."]);
    expect(told()).toHaveLength(2);
    expect(b.ids).toEqual(["Two", "Three"]);

    // A delete that ends sooner says nothing in a toast.
    await remove1("Two");
    answer();
    await turn();
    await turn(SLOW_MS);
    expect(told()).toHaveLength(2);
    expect(b.ids).toEqual(["Three"]);

    // One that fails after its start was told takes the start's place.
    failing = true;
    await remove1("Three");
    await turn(SLOW_MS);
    expect(told().at(-1)).toEqual(["mockups-delete", "neutral", "Deleting Three…"]);
    answer();
    await turn();
    expect(told().at(-1)).toEqual(["mockups-delete", "danger", `Could not delete Three: ${READ_ONLY}`]);
    expect(told()).toHaveLength(4);
    expect(b.ids).toEqual(["Three"]);
    expect(shell.reds()).toEqual([]);
    expect(shell.refused).toEqual([]);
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
