// What the Map tab and the Places panel do when something fails (views/failures.ts; plugin
// authoring guide › Failures and starts go through toasts): the failure is a danger toast with what
// failed and the backend's words (and Retry for a read), the places' place says what is missing in
// the muted colour with Retry, the place form stays open, and nothing of it is drawn in red. A
// write that runs on says so, then how it ended, in one toast.

import { afterEach, describe, expect, it, vi } from "vitest";
import type { Place } from "../shared/types.ts";
import { SLOW_MS } from "@papote/plugin/view";
import { FakeBackend } from "./backend.ts";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";

const office: Place = { id: "p_a", name: "Office", note: "Third floor", lat: 48.8566, lon: 2.3522 };
const harbour: Place = { id: "p_b", name: "Harbour", note: "", lat: 43.2965, lon: 5.3698 };

let shell: FakeShell;
let backend: FakeBackend;

afterEach(() => vi.useRealTimers());

/** A stand-in backend holding `places`: its handlers, for a test to break before the view starts. */
function setup(places: Place[] = [office, harbour]): Record<string, Handler> {
  backend = new FakeBackend(places);
  return backend.handlers();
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

async function start(view: "tab" | "panel", handlers: Record<string, Handler>): Promise<void> {
  shell = new FakeShell(handlers);
  backend.shell = shell;
  shell.install();
  vi.resetModules();
  if (view === "tab") {
    await import("../views/tab.ts");
    shell.init("shell.tab", { tab: "map", path: [], query: {} });
  } else {
    await import("../views/panel.ts");
    shell.init("dashboard.panel", { instance: "p_1", dashboard: "d_first", columns: 2, rows: "fit", config: {} });
  }
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function act(node: Node, name = "press", payload: unknown = null): Promise<void> {
  shell.event(node, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** The backend's `places` event: every view reads again by itself. */
async function changed(): Promise<void> {
  shell.viewEvent("places", {});
  await shell.settle();
}

const last = () => shell.toasts().at(-1);
const image = () => shell.one("ui-image");
const dialog = () => shell.one("ui-form-dialog");
const field = (label: string) => shell.one("ui-text-field", { label });
const iconButton = (label: string) => shell.one("ui-icon-button", { label });
const reads = () => shell.calls.filter((c) => c.handler === "places").length;
const WHY = "Could not read the places: denied";
const BROKEN = { code: "decode", message: "broken" };

describe("the tab when the places cannot be read", () => {
  it("tells it in a toast with Retry, and says Places not loaded in their place", async () => {
    const handlers = setup();
    const broken = breaking(handlers, "places", "denied");
    await start("tab", handlers);
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "map-tab-places", tone: "danger", text: WHY, action: { label: "Retry" } })]);
    expect(shell.one("ui-empty").props).toEqual({ title: "Places not loaded" });
    expect(shell.text()).not.toContain("denied");
    expect(shell.reds()).toEqual([]);
    // The map is drawn all the same: the world.
    expect(image().props.args).toMatchObject({ lat: 30, lon: 0, zoom: 2 });
    // Read again by itself, failing the same: not told twice.
    await changed();
    expect(shell.toasts()).toHaveLength(1);
    expect(shell.all("ui-empty")).toHaveLength(1);
    // The person's Retry tells it again, in the place of its toast.
    await act(shell.byText("ui-button", "Retry"));
    expect(shell.toasts().map((t) => t.id)).toEqual(["map-tab-places", "map-tab-places"]);
    broken.on = false;
    shell.pressToast("map-tab-places");
    await shell.settle();
    expect(shell.all("ui-empty")).toEqual([]);
    expect(shell.all("ui-table-row").map((r) => r.props.key)).toEqual(["p_a", "p_b"]);
    expect(shell.text()).toContain("Saved in .papote/map/places.json.");
    expect(shell.toasts()).toHaveLength(2);
    // A panel's bell entry is for work that keeps failing in the background: the tab raises none.
    expect(shell.sent("notify")).toEqual([]);
  });

  it("keeps the places when a later read fails, with no line about it, and tells a new failure only", async () => {
    await start("tab", setup());
    shell.handlers.places = () => ({ nope: true });
    await changed();
    expect(shell.told("danger")).toEqual(["Could not read the places: the backend answered something else"]);
    await changed();
    expect(shell.toasts()).toHaveLength(1);
    expect(shell.all("ui-table-row")).toHaveLength(2);
    expect(shell.text()).not.toContain("answered something else");
    expect(shell.text()).not.toContain("not loaded");
    expect(shell.reds()).toEqual([]);
    shell.handlers.places = () => { throw new Error("denied"); };
    await changed();
    expect(shell.told("danger")).toEqual(["Could not read the places: the backend answered something else", WHY]);
    // In another language the page is built again, the places it read still on it.
    shell.init("shell.tab", { tab: "map", path: [], query: {} }, "regular", "fr");
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.all("ui-table-row")).toHaveLength(2);
  });

  it("says Places not loaded again when the page is built again before any read worked", async () => {
    const handlers = setup();
    breaking(handlers, "places", "denied");
    await start("tab", handlers);
    shell.init("shell.tab", { tab: "map", path: [], query: {} }, "regular", "fr");
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.one("ui-empty").props).toEqual({ title: "Places not loaded" });
    expect(shell.toasts()).toHaveLength(1);
  });
});

describe("the tab when the map cannot be drawn", () => {
  it("tells it in a toast with Retry, once for the same failure, and asks for the same map again", async () => {
    await start("tab", setup([]));
    await act(image(), "error", BROKEN);
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "map-image", tone: "danger", text: "The map could not be drawn: broken", action: { label: "Retry" } })]);
    expect(shell.text()).not.toContain("could not be drawn");
    expect(shell.reds()).toEqual([]);
    // The map asked for at the next move fails the same: not told again.
    await act(shell.one("ui-page-toolbar"), "press", { key: "zoomIn" });
    await act(image(), "error", BROKEN);
    expect(shell.toasts()).toHaveLength(1);
    // The toast's Retry asks for the same map again; failing again, it is told in the toast's place.
    const fetches = shell.imageFetches.length;
    const { args, rev } = image().props;
    shell.pressToast("map-image");
    await shell.settle();
    expect(shell.imageFetches).toHaveLength(fetches + 1);
    expect(image().props.args).toEqual(args);
    expect(image().props.rev).not.toBe(rev);
    await act(image(), "error", BROKEN);
    expect(shell.toasts().map((t) => t.id)).toEqual(["map-image", "map-image"]);
    // Once a map came, the next failure is a new one.
    await act(image(), "load", { width: 1024, height: 640 });
    expect(shell.toasts()).toHaveLength(2);
    await act(image(), "error", BROKEN);
    expect(shell.told("danger")).toHaveLength(3);
  });
});

describe("the tab when a change is refused", () => {
  it("tells a field that is wrong, then a place not saved, and keeps the form open with no line of its own", async () => {
    await start("tab", setup([]));
    await act(shell.one("ui-page-toolbar"), "press", { key: "add" });
    await act(dialog(), "submit");
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "map-save", tone: "danger", text: "Give the place a name." })]);
    expect(last()?.action).toBeUndefined();
    expect(shell.calls.some((c) => c.handler === "add")).toBe(false);
    await act(field("Name"), "input", { value: "Lighthouse" });
    await act(field("Latitude"), "input", { value: "95" });
    await act(dialog(), "submit");
    expect(last()).toMatchObject({ id: "map-save", tone: "danger", text: "The latitude is a number from -90 to 90 (48.8566)." });
    await act(field("Latitude"), "input", { value: "47.5" });
    backend.refuse = "Could not write .papote/map/places.json: denied.";
    await act(dialog(), "submit");
    expect(last()).toMatchObject({ id: "map-save", tone: "danger", text: "Could not save Lighthouse: Could not write .papote/map/places.json: denied." });
    expect(last()?.action).toBeUndefined();
    expect(dialog().props).toMatchObject({ open: true, busy: null });
    expect(shell.text()).not.toContain("denied");
    expect(shell.reds()).toEqual([]);
    // Done again, it is saved: the form closes, the page says so, and no toast does.
    await act(dialog(), "submit");
    expect(backend.places.map((p) => p.name)).toEqual(["Lighthouse"]);
    expect(dialog().props.open).toBe(false);
    expect(shell.text()).toContain("Added Lighthouse.");
    expect(shell.toasts()).toHaveLength(3);
  });

  it("tells a place not deleted, and no longer says what the change before came to", async () => {
    await start("tab", setup());
    await act(iconButton("Edit Harbour"));
    await act(dialog(), "submit");
    expect(shell.text()).toContain("Saved Harbour.");
    await act(iconButton("Delete Office"));
    backend.refuse = "No place has the id p_a";
    await act(shell.one("ui-confirm"), "confirm");
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "map-delete", tone: "danger", text: "Could not delete Office: No place has the id p_a" })]);
    expect(last()?.action).toBeUndefined();
    expect(shell.one("ui-confirm").props).toMatchObject({ open: false, busy: null });
    expect(backend.places).toHaveLength(2);
    expect(shell.text()).not.toContain("No place has");
    expect(shell.text()).not.toContain("Saved Harbour.");
    expect(shell.reds()).toEqual([]);
    // Deleted once the backend takes it: said in the place of the failure's toast.
    await act(iconButton("Delete Office"));
    await act(shell.one("ui-confirm"), "confirm");
    expect(backend.places.map((p) => p.id)).toEqual(["p_b"]);
    expect(last()).toEqual(expect.objectContaining({ id: "map-delete", text: "Deleted Office." }));
    expect(last()?.tone).toBeUndefined();
  });
});

describe("a change that runs on", () => {
  it("says it started only once it has run for a while, then how it ended, in the same toast", async () => {
    const handlers = setup([office]);
    let answer: () => void = () => {};
    let failing = false;
    for (const name of ["add", "remove"]) {
      const real = handlers[name];
      if (!real) throw new Error(`no ${name}`);
      handlers[name] = (a) =>
        new Promise((resolve, reject) => {
          answer = () => (failing ? reject(new Error("denied")) : resolve(real(a)));
        });
    }
    await start("tab", handlers);
    // The timers are the test's from here: the change is held, and time moves when the test says.
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "Date"], now: Date.now() });
    // `ms` pass, then enough 1 ms turns for an answer and the reads that follow it to come and go
    // (a timer set while the clock ticks is due 1 ms later).
    const turn = async (ms = 0): Promise<void> => {
      await vi.advanceTimersByTimeAsync(ms);
      for (let i = 0; i < 12; i += 1) await vi.advanceTimersByTimeAsync(1);
    };
    const send = async (node: Node, name: string, payload: unknown = null): Promise<void> => {
      shell.event(node, name, payload);
      await turn();
    };
    const told = () => shell.toasts().map((t) => [t.id, t.tone, t.text]);
    const remove = async (name: string): Promise<void> => {
      await send(iconButton(`Delete ${name}`), "press");
      await send(shell.one("ui-confirm"), "confirm");
      expect(shell.calls.at(-1)?.handler).toBe("remove");
    };

    await send(shell.one("ui-page-toolbar"), "press", { key: "add" });
    await send(field("Name"), "input", { value: "Lighthouse" });
    await send(dialog(), "submit");
    expect(shell.calls.at(-1)?.handler).toBe("add");
    await turn(SLOW_MS / 2);
    expect(told()).toEqual([]);
    await turn(SLOW_MS / 2);
    expect(told()).toEqual([["map-save", "neutral", "Saving Lighthouse…"]]);
    expect(dialog().props).toMatchObject({ open: true, busy: true });
    answer();
    await turn();
    expect(told().at(-1)).toEqual(["map-save", undefined, "Added Lighthouse."]);
    expect(told()).toHaveLength(2);
    expect(dialog().props.open).toBe(false);

    // A delete that fails after its start was told takes the start's place.
    failing = true;
    await remove("Office");
    await turn(SLOW_MS);
    expect(told().at(-1)).toEqual(["map-delete", "neutral", "Deleting Office…"]);
    answer();
    await turn();
    expect(told().at(-1)).toEqual(["map-delete", "danger", "Could not delete Office: denied"]);
    expect(told()).toHaveLength(4);

    // One that ends sooner says only that it is done; one that runs on, both.
    failing = false;
    await remove("Office");
    answer();
    await turn();
    await turn(SLOW_MS);
    expect(told().slice(4)).toEqual([["map-delete", undefined, "Deleted Office."]]);
    await remove("Lighthouse");
    await turn(SLOW_MS);
    answer();
    await turn();
    expect(told().slice(5)).toEqual([["map-delete", "neutral", "Deleting Lighthouse…"], ["map-delete", undefined, "Deleted Lighthouse."]]);
    expect(backend.places).toEqual([]);
    expect(shell.reds()).toEqual([]);
    expect(shell.refused).toEqual([]);
  });
});

describe("the Places panel when the places cannot be read", () => {
  it("tells it in a toast with Retry, and says Places not loaded in their place", async () => {
    const handlers = setup([office]);
    const broken = breaking(handlers, "places", "denied");
    await start("panel", handlers);
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "map-panel-places", tone: "danger", text: WHY, action: { label: "Retry" } })]);
    expect(shell.text()).toBe("Places not loaded Retry");
    expect(shell.one("ui-text").props).toMatchObject({ emphasis: "low" });
    expect(shell.all("ui-spinner")).toEqual([]);
    expect(shell.reds()).toEqual([]);
    // Read again by itself, failing the same: not told twice. The person's Retry is.
    await changed();
    expect(shell.toasts()).toHaveLength(1);
    await act(shell.byText("ui-button", "Retry"));
    expect(shell.toasts().map((t) => t.id)).toEqual(["map-panel-places", "map-panel-places"]);
    broken.on = false;
    await act(shell.byText("ui-button", "Retry"));
    expect(shell.all("ui-image")).toHaveLength(1);
    expect(shell.text()).not.toContain("not loaded");
    // A later read that fails keeps the map and the places; the toast's Retry reads again.
    broken.on = true;
    await changed();
    expect(shell.toasts()).toHaveLength(3);
    expect(shell.all("ui-image")).toHaveLength(1);
    expect(shell.byText("ui-button", "Office")).toBeTruthy();
    expect(shell.text()).not.toContain("not loaded");
    expect(shell.reds()).toEqual([]);
    broken.on = false;
    const before = reads();
    shell.pressToast("map-panel-places");
    await shell.settle();
    expect(reads()).toBe(before + 1);
    expect(shell.toasts()).toHaveLength(3);
    // The panel reads at a change, never on a timer: no bell entry for a failure that would keep coming.
    expect(shell.sent("notify")).toEqual([]);
  });
});
