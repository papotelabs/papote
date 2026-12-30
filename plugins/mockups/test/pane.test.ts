// The Mockups pane (views/pane.ts) against a stand-in shell and backend: the tree's rows, the menu
// a mockup's row opens, and that only a click opens a row.

import { describe, expect, it, vi } from "vitest";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";
import "./loadPane.ts";

let shell: FakeShell;

const mockup = (id: string) => {
  const at = id.lastIndexOf("/");
  return { id, name: id.slice(at + 1), dir: at < 0 ? "" : id.slice(0, at), kind: "ui", path: `.papote/mockups/${id}.ui.json`, bytes: 10 };
};
const listing = (...ids: string[]) => ({ state: "ok", folder: ".papote/mockups", mockups: ids.map((id) => mockup(id)) });

async function start(handlers: Record<string, Handler>, path: string[] = []): Promise<void> {
  shell = new FakeShell(handlers);
  shell.install();
  vi.resetModules();
  await import("../views/pane.ts");
  shell.initPane(path);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** The tree's rows, as the shell would ask for them, by label. */
async function rows(): Promise<Map<string, Node>> {
  shell.event(shell.one("ui-tree"), "range", { from: 0, to: 20, seq: 1 });
  await shell.settle();
  expect(shell.refused).toEqual([]);
  return new Map(shell.all("ui-list-item").map((n) => [String(n.props.label), n]));
}

async function select(key: string, via: string): Promise<void> {
  shell.event(shell.one("ui-tree"), "select", { key, index: 0, via, mods: { ctrl: false, shift: false, alt: false }, selected: [key] });
  await shell.settle();
}

describe("what the pane follows", () => {
  it("marks the mockup the work area moves to, without reading the listing again", async () => {
    const list = vi.fn(() => listing("auth/Sign in", "Home"));
    await start({ list });
    expect(shell.one("ui-tree").props.selected).toEqual(["all"]);
    shell.goPane(["Home"]);
    await shell.settle();
    expect(shell.one("ui-tree").props.selected).toEqual(["mockup:Home"]);
    expect(list).toHaveBeenCalledTimes(1);
  });

  it("reads the listing again when the backend says it changed", async () => {
    const list = vi.fn(() => listing("Home"));
    await start({ list });
    shell.viewEvent("changed");
    await vi.waitFor(() => expect(list).toHaveBeenCalledTimes(2));
  });

  it("draws the tree again, from the listing it has, when the language changes", async () => {
    const list = vi.fn(() => listing("auth/Sign in"));
    await start({ list });
    const before = shell.one("ui-tree").id;
    shell.changePaneLocale("fr");
    await shell.settle();
    expect(shell.one("ui-tree").id).not.toBe(before);
    expect(list).toHaveBeenCalledTimes(1);
  });
});

describe("the pane's tree", () => {
  it("gives a mockup's row the menu the tab gives it, with its facts; a folder's row has none", async () => {
    await start({ list: () => listing("auth/Sign in", "Home") }, ["auth", "Sign in"]);
    expect(shell.one("ui-tree").props.menu).toBe("mockups.mockup");
    const byLabel = await rows();
    expect([...byLabel.keys()]).toEqual(["All mockups", "auth", "Sign in", "Home"]);
    expect(byLabel.get("Sign in")?.props.menuContext).toEqual({
      id: "auth/Sign in", name: "Sign in", dir: "auth", path: ".papote/mockups/auth/Sign in.ui.json", kind: "ui", link: "mockup:auth/Sign%20in",
    });
    expect(byLabel.get("Home")?.props.menuContext).toMatchObject({ id: "Home", dir: "" });
    expect(byLabel.get("auth")?.props.menuContext).toBeUndefined();
    expect(byLabel.get("All mockups")?.props.menuContext).toBeUndefined();
  });

  it("searches as the Wiki's pane does: each name found a link, then its folder, and no Open", async () => {
    await start({ list: () => listing("auth/Sign in", "Home") });
    const field = shell.one("ui-text-field", { label: "Search mockups" });
    expect(field.props).toMatchObject({ search: true, labelHidden: true, placeholder: "Search mockups" });
    shell.event(field, "input", { value: "sign" });
    await shell.settle();
    const row = shell.one("ui-list-item", { key: "auth/Sign in" });
    expect(row.props).toMatchObject({ detail: "auth" });
    expect(row.props.label).toBeUndefined();
    expect(shell.textOf(row)).toBe("Sign in");
    expect(shell.one("ui-link", { href: "papote:mockups/auth/Sign%20in" })).toBeTruthy();
    shell.event(field, "input", { value: "zzz" });
    await shell.settle();
    expect(shell.text()).toContain("No mockup matches “zzz”.");
  });

  it("opens a mockup on a click, not when a right-click or a key selects its row", async () => {
    await start({ list: () => listing("auth/Sign in", "Home") });
    await select("mockup:Home", "menu");
    await select("mockup:Home", "key");
    expect(shell.sent("navigate")).toEqual([]);
    await select("mockup:Home", "click");
    expect(shell.sent("navigate")).toHaveLength(1);
  });
});
