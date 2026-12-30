// The Map's Dashboard panel (views/panel.ts) against a stand-in shell and backend: the small map,
// the places as links to the Map tab, what it shows before its first read ends, and what it says
// when there is none (a read that fails: test/failures.test.ts).

import { describe, expect, it, vi } from "vitest";
import type { Place } from "../shared/types.ts";
import { FakeBackend } from "./backend.ts";
import { FakeShell, type Handler } from "./fakeShell.ts";
import "./loadPanel.ts";

const SLOT = "dashboard.panel";
const ctx = { instance: "p_1", dashboard: "d_first", columns: 2, rows: "fit", config: {} };

let shell: FakeShell;
let backend: FakeBackend;

const placeAt = (i: number): Place => ({ id: `p_${i}`, name: `Place ${i}`, note: "", lat: 40 + i, lon: i });

function stand(places: Place[]): void {
  backend = new FakeBackend(places);
  shell = new FakeShell(backend.handlers());
  backend.shell = shell;
  shell.install();
  vi.resetModules();
}

async function start(places: Place[], size = "regular"): Promise<void> {
  stand(places);
  await import("../views/panel.ts");
  shell.init(SLOT, ctx, size);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

describe("the Places panel", () => {
  it("shows the places on a small map without names, its attribution drawn once, inside the image", async () => {
    await start([placeAt(1), placeAt(2)]);
    const image = shell.one("ui-image");
    expect(image.props.args).toMatchObject({ width: 512, height: 256, labels: false });
    expect(String(image.props.label)).toContain("2 places");
    // Its centre in the tab's short form: four decimals at most.
    expect(String(image.props.label)).toMatch(/^Map centred on -?\d+(\.\d{1,4})?, -?\d+(\.\d{1,4})?, zoom/);
    // The backend's SVG carries "© OpenStreetMap contributors" (plugin_tests.rs); the panel adds no copy.
    expect(shell.text()).not.toContain("OpenStreetMap");
  });

  it("is smaller when narrow", async () => {
    await start([placeAt(1)], "compact");
    expect(shell.one("ui-image").props.args).toMatchObject({ width: 320, height: 192 });
  });

  it("links each place to the Map tab on it, named by its name, one a line so a long name wraps", async () => {
    const long = { ...placeAt(2), name: "Warehouse and returns centre of the northern logistics district, gate 12" };
    await start([placeAt(1), long]);
    const links = shell.all("ui-link");
    expect(links.map((l) => [shell.textOf(l), l.props.href])).toEqual([["Place 1", "papote:map?place=p_1"], [long.name, "papote:map?place=p_2"]]);
    // A link's accessible name is its text: no label that would say something else, nothing cut.
    expect(links.every((l) => l.props.label === undefined && l.props.truncate === undefined)).toBe(true);
    // In a stack that aligns nothing, where a link hugs its text and wraps; never a button, which does not wrap.
    const list = shell.find("ui-stack", (n) => n.children.includes(links[0]?.id ?? ""));
    expect(list.props.align).toBeUndefined();
    expect(shell.all("ui-button")).toEqual([]);
  });

  it("lists six places and counts the rest", async () => {
    await start([1, 2, 3, 4, 5, 6, 7, 8].map(placeAt));
    expect(shell.all("ui-link")).toHaveLength(6);
    expect(shell.text()).toContain("and 2 more");
  });

  it("says it reads the places until its first read ends", async () => {
    stand([placeAt(1)]);
    const real = shell.handlers.places as Handler;
    let answer = (): void => undefined;
    shell.handlers.places = (args) => new Promise((done) => { answer = () => done(real(args)); });
    await import("../views/panel.ts");
    shell.init(SLOT, ctx, "regular");
    // `settle` would wait for the read held above: wait for the read to be asked instead.
    await vi.waitFor(() => expect(shell.calls.map((c) => c.handler)).toEqual(["places"]));
    expect(shell.refused).toEqual([]);
    expect(shell.one("ui-spinner").props.label).toBe("Reading the places…");
    expect(shell.one("ui-empty")).toMatchObject({ props: { title: "Reading the places…" }, children: [shell.one("ui-spinner").id] });
    answer();
    await shell.settle();
    expect(shell.all("ui-spinner")).toEqual([]);
    expect(shell.all("ui-link")).toHaveLength(1);
  });

  it("offers the map when there is no place, and follows a change", async () => {
    await start([]);
    expect(shell.one("ui-empty").props).toEqual({ icon: "map-pin", title: "No place yet", text: "Places you add in the Map tab show here." });
    expect(shell.all("ui-button").map((b) => [shell.textOf(b), b.props.tone])).toEqual([["Open Map", "primary"]]);
    shell.event(shell.byText("ui-button", "Open Map"), "press");
    await shell.settle();
    expect(shell.navigations).toEqual(["papote:map"]);
    backend.places.push(placeAt(3));
    shell.viewEvent("places", {});
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.all("ui-image")).toHaveLength(1);
  });

  it("is drawn again in another language", async () => {
    await start([placeAt(1)]);
    shell.init(SLOT, ctx, "regular", "fr");
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.all("ui-image")).toHaveLength(1);
  });
});
