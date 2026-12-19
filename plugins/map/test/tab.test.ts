// The Map tab (views/tab.ts) against a stand-in shell and backend: the map it asks for, panning and
// zooming, the places table, adding, editing and deleting a place, and the address's `?place=`.

import { describe, expect, it, vi } from "vitest";
import type { Place } from "../shared/types.ts";
import { FakeBackend } from "./backend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";

const SLOT = "shell.tab";
const office: Place = { id: "p_a", name: "Office", note: "Third floor", lat: 48.8566, lon: 2.3522 };
const harbour: Place = { id: "p_b", name: "Harbour", note: "", lat: 43.2965, lon: 5.3698 };

let shell: FakeShell;
let backend: FakeBackend;

async function start(places: Place[] = [office, harbour], query: Record<string, string> = {}, size = "regular"): Promise<void> {
  backend = new FakeBackend(places);
  shell = new FakeShell(backend.handlers());
  backend.shell = shell;
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(SLOT, { tab: "map", path: [], query }, size);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function act(node: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(node, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const image = () => shell.one("ui-image");
const args = () => image().props.args as Record<string, unknown>;
const iconButton = (label: string) => shell.one("ui-icon-button", { label });
const field = (label: string) => shell.all("ui-text-field", { label })[0] ?? shell.one("ui-text-area", { label });
const dialog = () => shell.one("ui-form-dialog");

async function type(label: string, value: string): Promise<void> {
  await act(field(label), "input", { value });
}

describe("the Map tab", () => {
  it("frames the places on a map with the attribution, and lists them", async () => {
    await start();
    expect(image().props).toMatchObject({ source: "image", fit: "contain" });
    expect(args()).toMatchObject({ width: 768, height: 512, crosshair: true });
    expect(args().zoom).toBeGreaterThan(3);
    expect(String(image().props.label)).toContain("2 places");
    expect(shell.one("ui-link").props.href).toBe("https://www.openstreetmap.org/copyright");
    expect(shell.text()).toContain("© OpenStreetMap contributors");
    expect(shell.all("ui-table-row").map((r) => r.props.key)).toEqual(["p_a", "p_b"]);
    expect(shell.text()).toContain("Saved in .papote/map/places.json.");
  });

  it("shows the world and an empty state with no place", async () => {
    await start([]);
    expect(args()).toMatchObject({ lat: 30, lon: 0, zoom: 2 });
    expect(shell.one("ui-empty").props.title).toBe("No place yet");
  });

  it("never asks for a map without a centre, from the first draw on", async () => {
    await start([]);
    expect(shell.imageFetches.length).toBeGreaterThan(0);
    for (const fetched of shell.imageFetches) {
      expect(fetched).toMatchObject({ lat: expect.any(Number), lon: expect.any(Number), zoom: expect.any(Number) });
    }
    expect(shell.imageFetches[0]).toMatchObject({ lat: 30, lon: 0, zoom: 2 });
    expect(shell.text()).not.toContain("could not be drawn");
  });

  it("sizes the map by the size class", async () => {
    await start([], {}, "compact");
    expect(args()).toMatchObject({ width: 384, height: 384 });
  });

  it("zooms and pans, and the image follows", async () => {
    await start([]);
    const rev = image().props.rev;
    await act(iconButton("Zoom in"), "press");
    expect(args().zoom).toBe(3);
    expect(image().props.rev).not.toBe(rev);
    await act(iconButton("Zoom out"), "press");
    await act(iconButton("Zoom out"), "press");
    expect(args().zoom).toBe(1);
    await act(iconButton("Move east"), "press");
    // Half of 768 pixels, in a world of 512 at zoom 1: 270° east, so 90° west.
    expect(args().lon).toBe(-90);
    await act(iconButton("Move west"), "press");
    expect(args().lon).toBe(0);
    await act(iconButton("Move north"), "press");
    expect(Number(args().lat)).toBeGreaterThan(30);
    await act(iconButton("Move south"), "press");
    await act(iconButton("Move south"), "press");
    expect(Number(args().lat)).toBeLessThan(30);
    expect(shell.text()).toContain("zoom 1");
  });

  it("centres on a place picked in the list, and frames them all again", async () => {
    await start();
    await act(shell.one("ui-table"), "select", { key: "p_b" });
    expect(args()).toMatchObject({ lat: 43.2965, lon: 5.3698, zoom: 14, selected: "p_b" });
    expect(shell.one("ui-table").props.selected).toBe("p_b");
    await act(shell.byText("ui-button", "Show all places"), "press");
    expect(Number(args().zoom)).toBeLessThan(14);
  });

  it("centres on the place the address names, at start and later", async () => {
    await start([office, harbour], { place: "p_a" });
    expect(args()).toMatchObject({ lat: 48.8566, lon: 2.3522, selected: "p_a" });
    shell.context({ tab: "map", path: [], query: { place: "p_b" } });
    await shell.settle();
    expect(args()).toMatchObject({ selected: "p_b" });
    shell.context({ tab: "map", path: [], query: { place: "gone" } });
    await shell.settle();
    expect(shell.text()).toContain("That place is no longer on the map.");
    shell.context({ tab: "map", path: [], query: {} });
    await shell.settle();
    expect(args()).toMatchObject({ selected: "p_b" });
  });

  it("adds a place where the cross stands", async () => {
    await start([]);
    await act(shell.byText("ui-button", "Add place here"), "press");
    expect(dialog().props).toMatchObject({ open: true, title: "Add a place", submitLabel: "Add" });
    expect(field("Latitude").props.value).toBe("30");
    expect(field("Longitude").props.value).toBe("0");
    await act(dialog(), "submit");
    expect(dialog().props.error).toBe("Give the place a name.");
    await type("Name", "Lighthouse");
    await type("Note", "Open on Sundays");
    await type("Latitude", "47,5");
    await act(dialog(), "submit");
    expect(backend.places).toEqual([{ id: "p_1", name: "Lighthouse", note: "Open on Sundays", lat: 47.5, lon: 0 }]);
    expect(dialog().props.open).toBe(false);
    expect(shell.text()).toContain("Added Lighthouse.");
    expect(shell.all("ui-table-row").map((r) => r.props.key)).toEqual(["p_1"]);
    expect(args().selected).toBe("p_1");
  });

  it("edits a place, and keeps the dialog open with the backend's reason when it refuses", async () => {
    await start();
    await act(iconButton("Edit Office"), "press");
    expect(dialog().props).toMatchObject({ open: true, title: "Edit Office", submitLabel: "Save" });
    expect(field("Name").props.value).toBe("Office");
    expect(field("Note").props.value).toBe("Third floor");
    await type("Name", "Head office");
    backend.refuse = "Could not write .papote/map/places.json: denied.";
    await act(dialog(), "submit");
    expect(dialog().props).toMatchObject({ open: true, error: "Not saved: Could not write .papote/map/places.json: denied." });
    await act(dialog(), "submit");
    expect(backend.places[0]?.name).toBe("Head office");
    expect(dialog().props.open).toBe(false);
    expect(shell.text()).toContain("Saved Head office.");
  });

  it("closes the dialog on Cancel", async () => {
    await start();
    await act(iconButton("Edit Office"), "press");
    await act(dialog(), "close", { reason: "cancel" });
    expect(dialog().props.open).toBe(false);
  });

  it("deletes a place after asking", async () => {
    await start();
    await act(iconButton("Delete Harbour"), "press");
    const confirm = shell.one("ui-confirm");
    expect(confirm.props).toMatchObject({ open: true, title: "Delete Harbour?", tone: "danger" });
    await act(confirm, "close", { reason: "cancel" });
    expect(backend.places).toHaveLength(2);
    await act(iconButton("Delete Harbour"), "press");
    await act(shell.one("ui-confirm"), "confirm");
    expect(backend.places.map((p) => p.id)).toEqual(["p_a"]);
    expect(shell.toasts).toEqual(["Deleted Harbour."]);
    expect(shell.one("ui-confirm").props.open).toBe(false);
    expect(shell.all("ui-table-row")).toHaveLength(1);
  });

  it("says why a delete failed", async () => {
    await start();
    await act(iconButton("Delete Office"), "press");
    backend.refuse = "No place has the id p_a";
    await act(shell.one("ui-confirm"), "confirm");
    expect(shell.text()).toContain("Not saved: No place has the id p_a");
  });

  it("says why the places or the map could not be read", async () => {
    backend = new FakeBackend();
    shell = new FakeShell({ ...backend.handlers(), places: () => ({ nope: true }) });
    shell.install();
    vi.resetModules();
    await import("../views/tab.ts");
    shell.init(SLOT, { tab: "map", path: [], query: {} });
    await shell.settle();
    expect(shell.text()).toContain("Could not read the places: the backend answered something else");
    await act(image(), "error", { code: "decode", message: "broken" });
    expect(shell.text()).toContain("The map could not be drawn: broken");
    await act(iconButton("Zoom in"), "press");
    expect(shell.text()).not.toContain("could not be drawn");
  });

  it("is drawn again in another language, and follows a new size", async () => {
    await start();
    shell.init(SLOT, { tab: "map", path: [], query: {} }, "wide", "fr");
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.all("ui-image")).toHaveLength(1);
    expect(args()).toMatchObject({ width: 1024, height: 640 });
    expect(shell.all("ui-table-row")).toHaveLength(2);
  });
});
