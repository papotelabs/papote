// The Map tab (views/tab.ts) against a stand-in shell and backend: the map it asks for, panning and
// zooming, the places table, adding, editing and deleting a place, and the address's `?place=`.
// What it does when something fails: test/failures.test.ts.

import { describe, expect, it, vi } from "vitest";
import type { Place } from "../shared/types.ts";
import { FakeBackend } from "./backend.ts";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";
import "./loadTab.ts";
import { pointAt, project } from "../views/geo.ts";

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
const camera = () => ({ lat: Number(args().lat), lon: Number(args().lon), zoom: Number(args().zoom) });
const box = () => ({ width: Number(args().width), height: Number(args().height) });
const press = (key: string) => act(shell.one("ui-page-toolbar"), "press", { key });
const meta = () => String(shell.one("ui-page-header").props.meta);
const iconButton = (label: string) => shell.one("ui-icon-button", { label });
const keys = { shift: false, ctrl: false, alt: false, meta: false };
const field = (label: string) => shell.all("ui-text-field", { label })[0] ?? shell.one("ui-text-area", { label });
const dialog = () => shell.one("ui-form-dialog");

async function type(label: string, value: string): Promise<void> {
  await act(field(label), "input", { value });
}

describe("the Map tab", () => {
  it("frames the places on a map under a compact header, with a licence link, and lists them", async () => {
    await start();
    expect(shell.one("ui-page-header").props).toMatchObject({ title: "Map", icon: "map" });
    // First in the root stack: the shell keeps it in view as the tab scrolls.
    expect(shell.find("ui-stack", (n) => n.children[0] === shell.one("ui-page-header").id)).toBeTruthy();
    expect(shell.all("ui-heading", { level: 1 })).toEqual([]);
    expect(image().props).toMatchObject({ source: "image", fit: "contain" });
    expect(image().events).toEqual(expect.arrayContaining(["error", "click", "drag", "dragend", "wheel"]));
    expect(args()).toMatchObject({ width: 1024, height: 640, crosshair: true });
    expect(args().zoom).toBeGreaterThan(3);
    expect(meta()).toContain(`zoom ${args().zoom}`);
    expect(String(image().props.label)).toContain("2 places");
    // The credit is drawn in the image (the backend's); under it, the licence, worded otherwise.
    const link = shell.one("ui-link");
    expect([link.props.href, shell.textOf(link)]).toEqual(["https://www.openstreetmap.org/copyright", "Map licence"]);
    expect(shell.text()).not.toContain("OpenStreetMap contributors");
    expect(shell.all("ui-table-row").map((r) => r.props.key)).toEqual(["p_a", "p_b"]);
    expect(shell.text()).toContain("Saved in .papote/map/places.json.");
  });

  it("fits the table to every width: the note under the name, the short coordinates, the actions", async () => {
    await start([office, harbour], {}, "compact");
    const table = shell.one("ui-table");
    expect(table.props.columns).toEqual([{ label: "Name" }, { label: "Coordinates" }, { label: "Actions", align: "end" }]);
    // No note, no second line.
    expect(shell.all("ui-table-row").map((r) => shell.textOf(r))).toEqual(["Office Third floor 48.8566, 2.3522", "Harbour 43.2965, 5.3698"]);
    expect(shell.all("ui-text", { size: "small", emphasis: "low" }).map((n) => shell.textOf(n))).toContain("Third floor");
    expect(String(image().props.label)).toMatch(/^Map centred on 46\.1467, 3\.861, zoom/);
  });

  it("shows the world and an empty state with no place", async () => {
    await start([]);
    expect(args()).toMatchObject({ lat: 30, lon: 0, zoom: 2 });
    expect(shell.one("ui-empty").props).toEqual({ title: "No place yet", icon: "map-pin", text: expect.stringContaining(".papote/map/places.json") });
    expect(shell.text()).not.toContain("Saved in");
  });

  it("says it reads the places until the first read ends", async () => {
    backend = new FakeBackend([office]);
    shell = new FakeShell(backend.handlers());
    backend.shell = shell;
    shell.install();
    let answer = (): void => undefined;
    const real = shell.handlers.places as Handler;
    shell.handlers.places = (a) => new Promise((done) => { answer = () => done(real(a)); });
    vi.resetModules();
    await import("../views/tab.ts");
    shell.init(SLOT, { tab: "map", path: [], query: {} }, "regular");
    await vi.waitFor(() => expect(shell.calls.map((c) => c.handler)).toEqual(["places"]));
    const empty = shell.one("ui-empty");
    expect(empty.props).toEqual({ title: "Reading the places…" });
    expect(shell.one("ui-spinner").props.label).toBe("Reading the places…");
    expect(empty.children).toEqual([shell.one("ui-spinner").id]);
    answer();
    await shell.settle();
    expect(shell.all("ui-spinner")).toEqual([]);
    expect(shell.all("ui-table-row")).toHaveLength(1);
  });

  it("never asks for a map without a centre, from the first draw on", async () => {
    await start([]);
    expect(shell.imageFetches.length).toBeGreaterThan(0);
    for (const fetched of shell.imageFetches) {
      expect(fetched).toMatchObject({ lat: expect.any(Number), lon: expect.any(Number), zoom: expect.any(Number) });
    }
    expect(shell.imageFetches[0]).toMatchObject({ lat: 30, lon: 0, zoom: 2 });
    expect(shell.toasts()).toEqual([]);
  });

  it("sizes the map by the size class", async () => {
    await start([], {}, "compact");
    expect(args()).toMatchObject({ width: 640, height: 640 });
  });

  it("zooms and pans from the header's actions, and the image follows", async () => {
    await start([]);
    const rev = image().props.rev;
    await press("zoomIn");
    expect(args().zoom).toBe(3);
    expect(image().props.rev).not.toBe(rev);
    await press("east");
    // Half of 1024 pixels, in a world of 2048 at zoom 3: 90° east.
    expect(args().lon).toBe(90);
    await press("west");
    expect(args().lon).toBe(0);
    await press("north");
    expect(Number(args().lat)).toBeGreaterThan(30);
    await press("south");
    await press("south");
    expect(Number(args().lat)).toBeLessThan(30);
    await press("zoomOut");
    await press("zoomOut");
    expect(args().zoom).toBe(1);
    expect(meta()).toContain("zoom 1");
    await press("unknown");
    expect(args().zoom).toBe(1);
  });

  it("pans east and west by a quarter of the world where half the map is more", async () => {
    await start([]);
    // At zoom 2 the world is as wide as the map, 1024 pixels: half the map would land 180° away,
    // the same place either way.
    await press("east");
    expect(args()).toMatchObject({ lon: 90, zoom: 2 });
    await press("west");
    await press("west");
    expect(args().lon).toBe(-90);
    await press("east");
    // At zoom 1 half the map is the whole world, at zoom 0 two of them: neither would move at all.
    for (const zoom of [1, 0]) {
      await press("zoomOut");
      await press("east");
      expect(args()).toMatchObject({ lon: 90, zoom });
      await press("west");
      expect(args().lon).toBe(0);
      await press("west");
      expect(args().lon).toBe(-90);
      await press("east");
    }
  });

  it("zooms on the wheel around the pointer", async () => {
    await start([]);
    await act(image(), "wheel", { x: 512, y: 320, deltaY: -1, ...keys });
    expect(args()).toMatchObject({ lat: 30, lon: 0, zoom: 3 });
    const before = camera();
    const under = pointAt(before, box(), 800, 100);
    await act(image(), "wheel", { x: 800, y: 100, deltaY: -1, ...keys });
    expect(args().zoom).toBe(4);
    const after = pointAt(camera(), box(), 800, 100);
    expect(after.lat).toBeCloseTo(under.lat, 3);
    expect(after.lon).toBeCloseTo(under.lon, 3);
    await act(image(), "wheel", { x: 800, y: 100, deltaY: 1, ...keys });
    expect(args().zoom).toBe(3);
    expect(Number(args().lon)).toBeCloseTo(before.lon, 3);
  });

  it("pans by a drag once it ends, saying where it goes meanwhile", async () => {
    await start([]);
    const fetches = shell.imageFetches.length;
    // At zoom 2 the world is 1024 pixels: 256 is 90°.
    await act(image(), "drag", { x: 600, y: 320, dx: 256, dy: 0, ...keys });
    expect(shell.imageFetches.length).toBe(fetches);
    expect(meta()).toContain("-90");
    await act(image(), "dragend", { x: 700, y: 320, dx: 256, dy: 0, ...keys });
    expect(args()).toMatchObject({ lon: -90, zoom: 2 });
    expect(shell.imageFetches.length).toBe(fetches + 1);
  });

  it("opens the add form at the point clicked, and ignores other buttons", async () => {
    await start([]);
    await act(image(), "click", { x: 512, y: 320, button: 2, ...keys });
    expect(dialog().props.open).toBe(false);
    await act(image(), "click", { x: 768, y: 320, button: 0, ...keys });
    expect(dialog().props).toMatchObject({ open: true, title: "Add a place" });
    expect(field("Latitude").props.value).toBe("30");
    expect(field("Longitude").props.value).toBe("90");
  });

  it("selects the place whose pin is clicked, leaving the map where it is", async () => {
    await start();
    const at = project(camera(), box(), harbour.lat, harbour.lon);
    const before = camera();
    await act(image(), "click", { x: at.x + 5, y: at.y - 5, button: 0, ...keys });
    expect(args().selected).toBe("p_b");
    expect(camera()).toEqual(before);
    expect(shell.one("ui-table").props.selected).toBe("p_b");
    expect(dialog().props.open).toBe(false);
  });

  it("centres on a place picked in the list, and frames them all again", async () => {
    await start();
    await act(shell.one("ui-table"), "select", { key: "p_b" });
    expect(args()).toMatchObject({ lat: 43.2965, lon: 5.3698, zoom: 14, selected: "p_b" });
    expect(shell.one("ui-table").props.selected).toBe("p_b");
    await press("showAll");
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
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "map-missing-place", tone: "warning", text: "That place is no longer on the map." })]);
    expect(shell.text()).not.toContain("no longer");
    shell.context({ tab: "map", path: [], query: {} });
    await shell.settle();
    expect(args()).toMatchObject({ selected: "p_b" });
  });

  it("adds a place where the cross stands, from the header", async () => {
    await start([]);
    await press("add");
    expect(dialog().props).toMatchObject({ open: true, title: "Add a place", submitLabel: "Add place" });
    expect(field("Name").props).toMatchObject({ hint: "Up to 80 characters." });
    expect(field("Name").props.maxLength).toBeUndefined();
    expect(field("Latitude").props.value).toBe("30");
    expect(field("Longitude").props.value).toBe("0");
    await type("Name", "Lighthouse");
    await type("Note", "Open on Sundays");
    await type("Latitude", "47,5");
    await act(dialog(), "submit");
    expect(backend.places).toEqual([{ id: "p_1", name: "Lighthouse", note: "Open on Sundays", lat: 47.5, lon: 0 }]);
    expect(dialog().props.open).toBe(false);
    // Told once, in a toast: nothing of it stays in the page.
    expect(shell.told()).toEqual(["Added Lighthouse."]);
    expect(shell.text()).not.toContain("Added");
    expect(shell.all("ui-table-row").map((r) => r.props.key)).toEqual(["p_1"]);
    expect(args().selected).toBe("p_1");
  });

  it("edits a place", async () => {
    await start();
    await act(iconButton("Edit Office"), "press");
    expect(dialog().props).toMatchObject({ open: true, title: "Edit Office", submitLabel: "Save" });
    expect(field("Name").props.value).toBe("Office");
    expect(field("Note").props.value).toBe("Third floor");
    await type("Name", "Head office");
    await act(dialog(), "submit");
    expect(backend.places[0]?.name).toBe("Head office");
    expect(dialog().props.open).toBe(false);
    expect(shell.told()).toEqual(["Saved Head office."]);
  });

  it("tells what is wrong under each wrong field, a long name as it is typed, and cuts nothing", async () => {
    await start([]);
    await press("add");
    const long = `${"Gare de Lyon, the railway station in the 12th arrondissement of Paris, ".repeat(2)}gate B`;
    await type("Name", long);
    expect(field("Name").props.error).toBe("Shorten the name to 80 characters or fewer.");
    await type("Latitude", "95");
    await type("Longitude", "east");
    await act(dialog(), "submit");
    expect(backend.places).toEqual([]);
    expect(field("Name").props.error).toBe("Shorten the name to 80 characters or fewer.");
    expect(field("Latitude").props.error).toBe("Enter a latitude from -90 to 90, such as 48.8566.");
    expect(field("Longitude").props.error).toBe("Enter a longitude from -180 to 180, such as 2.3522.");
    expect(field("Note").props.error ?? null).toBeNull();
    expect(dialog().props.open).toBe(true);
    expect(shell.toasts()).toEqual([]);
    // Each error goes when its field is edited; a name still too long keeps its own.
    await type("Latitude", "47");
    expect(field("Latitude").props.error).toBeNull();
    expect(field("Longitude").props.error).toBe("Enter a longitude from -180 to 180, such as 2.3522.");
    await type("Name", "Gare de Lyon");
    expect(field("Name").props.error).toBeNull();
    await type("Name", "");
    await type("Note", "x".repeat(501));
    await act(dialog(), "submit");
    expect(field("Name").props.error).toBe("Give the place a name.");
    expect(field("Note").props.error).toBe("Shorten the note to 500 characters or fewer.");
    // Opened again, the form has no error left.
    await act(dialog(), "close", { reason: "cancel" });
    await press("add");
    expect(["Name", "Note", "Latitude", "Longitude"].map((l) => field(l).props.error)).toEqual([null, null, null, null]);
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
    expect(confirm.props).toMatchObject({
      open: true, title: "Delete Harbour?", tone: "danger", confirmLabel: "Delete place",
      text: "The place Harbour goes from the map and from .papote/map/places.json. The other places stay.",
    });
    await act(confirm, "close", { reason: "cancel" });
    expect(backend.places).toHaveLength(2);
    await act(iconButton("Delete Harbour"), "press");
    await act(shell.one("ui-confirm"), "confirm");
    expect(backend.places.map((p) => p.id)).toEqual(["p_a"]);
    expect(shell.told()).toEqual(["Deleted Harbour."]);
    expect(shell.one("ui-confirm").props.open).toBe(false);
    expect(shell.all("ui-table-row")).toHaveLength(1);
  });

  it("is drawn again in another language, and follows a new size", async () => {
    await start();
    shell.init(SLOT, { tab: "map", path: [], query: {} }, "wide", "fr");
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.all("ui-image")).toHaveLength(1);
    expect(args()).toMatchObject({ width: 1536, height: 864 });
    expect(shell.all("ui-table-row")).toHaveLength(2);
    expect(shell.all("ui-page-header")).toHaveLength(1);
  });
});
