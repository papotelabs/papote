// The Map's Dashboard panel (views/panel.ts) against a stand-in shell and backend: the small map,
// the places as links to the Map tab, and what it says when there is none or the read fails.

import { describe, expect, it, vi } from "vitest";
import type { Place } from "../shared/types.ts";
import { FakeBackend } from "./backend.ts";
import { FakeShell, type Handler } from "./fakeShell.ts";

const SLOT = "dashboard.panel";
const ctx = { instance: "p_1", dashboard: "d_first", columns: 2, rows: "fit", config: {} };

let shell: FakeShell;
let backend: FakeBackend;

const placeAt = (i: number): Place => ({ id: `p_${i}`, name: `Place ${i}`, note: "", lat: 40 + i, lon: i });

async function start(places: Place[], override: Record<string, Handler> = {}, size = "regular"): Promise<void> {
  backend = new FakeBackend(places);
  shell = new FakeShell({ ...backend.handlers(), ...override });
  backend.shell = shell;
  shell.install();
  vi.resetModules();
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
    // The backend's SVG carries "© OpenStreetMap contributors" (plugin_tests.rs); the panel adds no copy.
    expect(shell.text()).not.toContain("OpenStreetMap");
  });

  it("is smaller when narrow", async () => {
    await start([placeAt(1)], {}, "compact");
    expect(shell.one("ui-image").props.args).toMatchObject({ width: 320, height: 192 });
  });

  it("opens the Map tab on a place", async () => {
    await start([placeAt(1), placeAt(2)]);
    shell.event(shell.one("ui-button", { label: "Open Place 2 on the map" }), "press");
    await shell.settle();
    expect(shell.navigations).toEqual(["papote:map?place=p_2"]);
  });

  it("lists six places and counts the rest", async () => {
    await start([1, 2, 3, 4, 5, 6, 7, 8].map(placeAt));
    expect(shell.all("ui-button")).toHaveLength(6);
    expect(shell.text()).toContain("and 2 more");
  });

  it("offers the map when there is no place, and follows a change", async () => {
    await start([]);
    expect(shell.text()).toContain("No place yet: add some in the Map tab.");
    shell.event(shell.byText("ui-button", "Open the map"), "press");
    await shell.settle();
    expect(shell.navigations).toEqual(["papote:map"]);
    backend.places.push(placeAt(3));
    shell.viewEvent("places", {});
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.all("ui-image")).toHaveLength(1);
  });

  it("says why the places could not be read", async () => {
    await start([], { places: () => { throw new Error("denied"); } });
    expect(shell.text()).toContain("Could not read the places: denied");
  });

  it("is drawn again in another language", async () => {
    await start([placeAt(1)]);
    shell.init(SLOT, ctx, "regular", "fr");
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.all("ui-image")).toHaveLength(1);
  });
});
