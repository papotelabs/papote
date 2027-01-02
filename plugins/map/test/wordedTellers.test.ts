// The tellers bound to a plugin's words (@papote/plugin-common/failures), which every plugin's
// views/failures.ts makes with `wordedTellers` and this plugin's coverage counts: Retry is worded by
// the plugin's key, a failure is a danger toast (with Retry when one is given), and a place or a
// page that could not load names what is missing, by key, with a Retry that runs.

import { beforeEach, describe, expect, it, vi } from "vitest";
import type { WordedTellers } from "@papote/plugin-common/failures";
import { FakeShell } from "./fakeShell.ts";

type Key = "again" | "pagesNotLoaded";
const TEXTS: Record<Key, string> = { again: "Réessayer", pagesNotLoaded: "Pages non chargées" };
const w = { t: (key: Key) => TEXTS[key] };

let shell: FakeShell;
let view: typeof import("@papote/plugin/view");
let tellers: WordedTellers<Key>;

beforeEach(async () => {
  shell = new FakeShell();
  shell.install();
  vi.resetModules();
  view = await import("@papote/plugin/view");
  tellers = (await import("@papote/plugin-common/failures")).wordedTellers<Key>("again");
  view.onInit(() => undefined);
  shell.init("shell.tab", { tab: "map", path: [], query: {} });
  await shell.settle();
});

/** Draws `node` as the page, as a view would. */
async function draw(node: import("@papote/plugin/view").ElementNode): Promise<void> {
  view.send(view.insert(view.ROOT_ID, 0, node));
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

describe("wordedTellers", () => {
  it("words Retry with the plugin's key, and keeps what it runs", () => {
    const run = vi.fn();
    const retry = tellers.again(w, run);
    expect(retry.label).toBe("Réessayer");
    retry.run();
    expect(run).toHaveBeenCalledTimes(1);
  });

  it("tells a failure in a danger toast of its id, with no button unless a retry is given", async () => {
    tellers.tell(w, "save", "Could not save Office: denied");
    expect(shell.toasts()).toEqual([{ t: "toast", id: "save", text: "Could not save Office: denied", tone: "danger", cause: "Could not save Office: denied" }]);
    const retry = vi.fn();
    tellers.tell(w, "places", "Could not read the places: denied", retry);
    expect(shell.toasts().at(-1)).toEqual({ t: "toast", id: "places", text: "Could not read the places: denied", tone: "danger", cause: "Could not read the places: denied", action: { label: "Réessayer" } });
    shell.pressToast("places");
    await shell.settle();
    expect(retry).toHaveBeenCalledTimes(1);
  });

  it("draws a place that could not load: what is missing by its key, muted, and Retry", async () => {
    const retry = vi.fn();
    await draw(tellers.notLoaded(w, "pagesNotLoaded", retry));
    expect(shell.text(shell.one("ui-text", { emphasis: "low", size: "small" }))).toBe("Pages non chargées");
    const button = shell.byText("ui-button", "Réessayer");
    expect(button.props).toMatchObject({ size: "small", emphasis: "low", icon: "refresh-cw" });
    shell.event(button, "press");
    await shell.settle();
    expect(retry).toHaveBeenCalledTimes(1);
  });

  it("draws a page that could not load: the empty state titled by its key, with Retry alone", async () => {
    const retry = vi.fn();
    await draw(tellers.notLoadedPage(w, "pagesNotLoaded", retry));
    const empty = shell.one("ui-empty");
    expect(empty.props).toEqual({ title: "Pages non chargées" });
    expect(empty.children).toHaveLength(1);
    shell.event(shell.byText("ui-button", "Réessayer"), "press");
    await shell.settle();
    expect(retry).toHaveBeenCalledTimes(1);
  });

  it("passes a page's hint and its other ways out to the empty state", async () => {
    const back = view.el("ui-link", { href: "papote:map" }, ["All places"]);
    await draw(tellers.notLoadedPage(w, "pagesNotLoaded", () => undefined, { hint: "Is the folder there?", more: [back] }));
    const empty = shell.one("ui-empty");
    expect(empty.props).toEqual({ title: "Pages non chargées", text: "Is the folder there?" });
    expect(empty.children.map((id) => shell.nodes.get(id)?.tag)).toEqual(["ui-button", "ui-link"]);
  });
});
