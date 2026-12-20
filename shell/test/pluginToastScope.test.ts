// One failure told by two views of a plugin is one toast: a view's toast with an id of its
// author's replaces the one any view of the same plugin (in the same workspace) still shows under
// that id. The toast is then the last view's: its action runs there and it goes with that view.
// A toast without an id, or with the toolkit's own (`toast-1`), stays its view's.

import type { NotificationParams } from "@bindings/NotificationParams";
import { freshToastId } from "@papote/plugin";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createToastList, type ToastTimers } from "../src/state/toastList";
import { FakeWorker } from "./fakes";

vi.mock("../src/state/client", () => ({
  connection: { request: () => Promise.resolve({ value: null }), onPluginEvent: () => () => undefined, onPluginReloaded: () => () => undefined },
  messageOf: (error: unknown) => (error instanceof Error ? error.message : String(error)),
  useTopic: () => () => ({ status: "loading" }),
}));
vi.mock("../src/state/router", () => ({
  navigate: () => undefined,
  currentSearch: () => "",
  route: () => ({ name: "home" }),
}));
// The real list, with timers that never fire: a toast leaves only when replaced, acted on or ended.
vi.mock("../src/state/toasts", async () => {
  const { createToastList: create } = await import("../src/state/toastList");
  return { toasts: create(10, { set: () => 0, clear: () => undefined, now: () => 0 }) };
});

const { viewDeps } = await import("../src/state/plugins");
const { toasts } = await import("../src/state/toasts");
const { ViewRuntime } = await import("../src/plugins/runtime");

const stillTimers: ToastTimers = { set: () => 0, clear: () => undefined, now: () => 0 };
const texts = (list: Pick<ReturnType<typeof createToastList>, "list">) => list.list.map((t) => (t.kind === "view" ? t.view.text : t.kind === "bell" ? t.bell.entry.id : t.app.title));

const open: InstanceType<typeof ViewRuntime>[] = [];

/** A running view of `plugin`: its worker's side and its runtime. */
async function view(plugin: string, id: string, workspace = "dev") {
  const worker = new FakeWorker();
  const deps = { ...viewDeps(workspace, plugin, `views/${id}.js`, `shell.tab:${id}`, plugin), load: () => Promise.resolve(""), spawn: () => worker };
  const rt = new ViewRuntime(deps, { slot: "shell.tab", context: {} });
  await rt.start();
  open.push(rt);
  return { rt, worker };
}

const failed = (text: string, id?: string) => ({ t: "toast", ...(id === undefined ? {} : { id }), text, tone: "danger", action: { label: "Retry" } });
const pressed = (worker: FakeWorker) => worker.posted.filter((m) => (m as { t?: unknown }).t === "toast-action");

afterEach(() => {
  for (const rt of open.splice(0)) rt.dispose();
  for (const t of [...toasts.list]) toasts.dismiss(t.id);
});

describe("createToastList: a scope shared by several owners", () => {
  it("replaces the toast of the same scope and key whoever raised it, and never one without a key", () => {
    const list = createToastList(10, stillTimers);
    const [a, b] = [{}, {}];
    list.pushView(a, "read", "Wiki", { text: "from a" }, null, { scope: "dev/wiki" });
    list.pushView(b, "read", "Wiki", { text: "from b" }, null, { scope: "dev/wiki" });
    expect(texts(list)).toEqual(["from b"]);
    list.pushView(a, "read", "Map", { text: "another scope" }, null, { scope: "dev/map" });
    list.pushView(a, "read", "Wiki", { text: "no scope" }, null);
    list.pushView(a, null, "Wiki", { text: "no key" }, null, { scope: "dev/wiki" });
    list.pushView(b, null, "Wiki", { text: "no key" }, null, { scope: "dev/wiki" });
    expect(texts(list)).toEqual(["from b", "another scope", "no scope", "no key", "no key"]);
  });

  it("leaves the bell's toasts alone: one per entry as before, whatever a view's key", () => {
    const list = createToastList(10, stillTimers);
    const entry: NotificationParams = { id: "read", kind: "notify", title: "Wiki: Could not read the wiki", at: 0, read: false };
    const first = list.pushBell(entry, 6000);
    list.pushView({}, "read", "Wiki", { text: "view" }, null, { scope: "read" });
    expect(list.pushBell(entry, 6000)).toBe(first);
    expect(texts(list)).toEqual(["read", "view"]);
  });

  it("keeps the shell's own toasts to their owner", () => {
    const list = createToastList(10, stillTimers);
    const owner = {};
    list.pushApp(owner, "read", { title: "app" }, null);
    list.pushView(owner, "read", "Wiki", { text: "scoped" }, null, { scope: "dev/wiki" });
    list.pushApp(owner, "read", { title: "app again" }, null);
    expect(texts(list)).toEqual(["scoped", "app again"]);
  });
});

describe("a plugin's views tell one failure once", () => {
  it("shows one toast for two views of a plugin failing under the same id", async () => {
    const tab = await view("wiki", "tab");
    const pane = await view("wiki", "pages");
    tab.worker.emit(failed("Could not read the wiki: bad JSON", "wiki-read"));
    pane.worker.emit(failed("Could not read the wiki: bad JSON", "wiki-read"));
    expect(texts(toasts)).toEqual(["Could not read the wiki: bad JSON"]);
    // Told again by the first, it is still one.
    tab.worker.emit(failed("Could not read the wiki: still bad", "wiki-read"));
    expect(texts(toasts)).toEqual(["Could not read the wiki: still bad"]);
  });

  it("keeps two plugins' toasts apart under the same id, and one plugin's in two workspaces", async () => {
    const wiki = await view("wiki", "tab");
    const mockups = await view("mockups", "tab");
    const elsewhere = await view("wiki", "tab", "other");
    wiki.worker.emit(failed("Could not read the wiki", "read"));
    mockups.worker.emit(failed("Could not read the mockups", "read"));
    elsewhere.worker.emit(failed("Could not read the wiki there", "read"));
    expect(texts(toasts)).toEqual(["Could not read the wiki", "Could not read the mockups", "Could not read the wiki there"]);
  });

  it("never replaces a toast without an id, nor one with the toolkit's own id, from another view", async () => {
    const tab = await view("wiki", "tab");
    const pane = await view("wiki", "pages");
    tab.worker.emit({ t: "toast", text: "Saved" });
    pane.worker.emit({ t: "toast", text: "Saved" });
    tab.worker.emit({ t: "toast", text: "Saved" });
    expect(texts(toasts)).toEqual(["Saved", "Saved", "Saved"]);
    // Each view counts its own from 1: the same id in two views names two unrelated toasts.
    tab.worker.emit({ t: "toast", id: freshToastId(1), text: "Page renamed" });
    pane.worker.emit({ t: "toast", id: freshToastId(1), text: "Link copied" });
    expect(texts(toasts).slice(3)).toEqual(["Page renamed", "Link copied"]);
    // In its own view it still replaces (`toast` answers the id for that).
    tab.worker.emit({ t: "toast", id: freshToastId(1), text: "Page renamed back" });
    expect(texts(toasts).slice(3)).toEqual(["Link copied", "Page renamed back"]);
  });

  it("runs Retry in the view that told the failure last", async () => {
    const tab = await view("wiki", "tab");
    const pane = await view("wiki", "pages");
    tab.worker.emit(failed("Could not read the wiki", "wiki-read"));
    pane.worker.emit(failed("Could not read the wiki", "wiki-read"));
    const shown = toasts.list[0];
    expect(shown).toMatchObject({ kind: "view", view: { action: "Retry", from: "wiki" } });
    toasts.act(shown?.id ?? -1);
    expect(pressed(pane.worker)).toEqual([{ t: "toast-action", id: "wiki-read" }]);
    expect(pressed(tab.worker)).toEqual([]);
    expect(texts(toasts)).toEqual([]);
  });

  it("keeps a toast when a view that raised it earlier ends, and drops it with the view that raised it last", async () => {
    const tab = await view("wiki", "tab");
    const pane = await view("wiki", "pages");
    tab.worker.emit(failed("Could not read the wiki", "wiki-read"));
    pane.worker.emit(failed("Could not read the wiki", "wiki-read"));
    tab.rt.dispose();
    expect(texts(toasts)).toEqual(["Could not read the wiki"]);
    toasts.act(toasts.list[0]?.id ?? -1);
    expect(pressed(pane.worker)).toHaveLength(1);
    // Today's rule for the last view: nothing could hear its action once it is gone.
    pane.worker.emit(failed("Could not read the wiki", "wiki-read"));
    pane.rt.dispose();
    expect(texts(toasts)).toEqual([]);
  });
});
