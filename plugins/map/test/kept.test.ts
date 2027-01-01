// What the Map tab keeps (views/kept.ts, tab.ts, placeForm.ts): the view is stopped (a tab switch)
// and started again on what it kept and its last address: the map stands where it was left, the
// place selected is in the address, and the form comes back with what was typed; a link to another
// place still centres on it, and a kept value that names something gone falls back.

import { describe, expect, it, vi } from "vitest";
import type { Place } from "../shared/types.ts";
import { FakeBackend } from "./backend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";
import "./loadTab.ts";

const office: Place = { id: "p_a", name: "Office", note: "Third floor", lat: 48.8566, lon: 2.3522 };
const harbour: Place = { id: "p_b", name: "Harbour", note: "", lat: 43.2965, lon: 5.3698 };

let shell: FakeShell;

async function start(query: Record<string, unknown> = {}, kept: Map<string, unknown> = new Map()): Promise<void> {
  const backend = new FakeBackend([office, harbour]);
  shell = new FakeShell(backend.handlers());
  backend.shell = shell;
  for (const [k, v] of kept) shell.kept.set(k, v);
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init("shell.tab", { tab: "map", path: [], query });
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** The tab is left and shown again: a new view on what the last one kept, at its last address. */
async function comeBack(): Promise<void> {
  shell.post({ t: "dispose" });
  await shell.settle();
  await start(shell.queries.at(-1) ?? {}, new Map(shell.kept));
}

async function act(node: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(node, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const camera = () => {
  const args = shell.one("ui-image").props.args as Record<string, unknown>;
  return { lat: Number(args.lat), lon: Number(args.lon), zoom: Number(args.zoom) };
};
const press = (key: string) => act(shell.one("ui-page-toolbar"), "press", { key });
const field = (label: string) => shell.all("ui-text-field", { label })[0] ?? shell.one("ui-text-area", { label });
const dialog = () => shell.one("ui-form-dialog");

describe("where the map stands", () => {
  it("comes back where it was left, with the place selected in the address", async () => {
    await start();
    await act(shell.one("ui-table"), "select", { key: "p_b" });
    expect(shell.queries.at(-1)).toEqual({ place: "p_b" });
    await press("zoomOut");
    const left = camera();
    await comeBack();
    expect(camera()).toEqual(left);
    expect(shell.one("ui-table").props).toMatchObject({ selected: "p_b", keep: "places" });
    expect(shell.queries).toEqual([]);
  });

  it("stands where it was left with nothing selected, and does not frame the places again", async () => {
    await start({}, new Map<string, unknown>([["map.camera", { lat: 10, lon: 20, zoom: 6, place: null }]]));
    expect(camera()).toEqual({ lat: 10, lon: 20, zoom: 6 });
    expect(shell.one("ui-table").props.selected).toBeUndefined();
  });

  it("centres on a place a link names, though the map was kept elsewhere", async () => {
    await start({ place: "p_a" }, new Map<string, unknown>([["map.camera", { lat: 10, lon: 20, zoom: 6, place: null }]]));
    expect(camera()).toMatchObject({ lat: office.lat, lon: office.lon });
    expect(camera().zoom).toBeGreaterThanOrEqual(14);
  });

  it("frames the places when what is kept is not a map it can stand at", async () => {
    await start({}, new Map<string, unknown>([["map.camera", { lat: 10, lon: 20, zoom: 99, place: null }]]));
    expect(camera().zoom).toBeGreaterThan(3);
    expect(camera().lat).not.toBe(10);
  });

  it("says in the address that a place deleted is no longer selected", async () => {
    await start({ place: "p_a" });
    await act(shell.one("ui-icon-button", { label: "Delete Office" }), "press");
    await act(shell.one("ui-confirm"), "confirm");
    expect(shell.queries.at(-1)).toEqual({});
  });
});

describe("the place form", () => {
  it("opens again with what was typed, and forgets it once closed", async () => {
    await start();
    await press("add");
    await act(field("Name"), "input", { value: "Half typed" });
    await comeBack();
    expect(dialog().props).toMatchObject({ open: true, title: "Add a place" });
    expect(field("Name").props.value).toBe("Half typed");
    await act(dialog(), "close");
    expect(shell.kept.has("place.draft")).toBe(false);
  });

  it("opens an Edit form again on its place, and forgets it once saved", async () => {
    await start();
    await act(shell.one("ui-icon-button", { label: "Edit Harbour" }), "press");
    await act(field("Note"), "input", { value: "Boats" });
    await comeBack();
    expect(dialog().props).toMatchObject({ open: true, title: "Edit Harbour" });
    expect(field("Note").props.value).toBe("Boats");
    expect(field("Name").props.value).toBe("Harbour");
    await act(dialog(), "submit");
    expect(shell.calls.find((c) => c.handler === "update")?.args).toMatchObject({ id: "p_b", note: "Boats" });
    expect(shell.kept.has("place.draft")).toBe(false);
  });

  it("drops the form of a place that is gone", async () => {
    const text = { name: "X", note: "", lat: "1", lon: "2" };
    await start({}, new Map<string, unknown>([["place.draft", { editing: "p_gone", text }]]));
    expect(dialog().props.open).toBe(false);
    expect(shell.kept.has("place.draft")).toBe(false);
  });
});
