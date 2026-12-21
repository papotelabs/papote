// The Mockups tab against a stand-in shell and backend: what the Source view gives to copy, and
// loads that overlap (a navigation while a write's reload is still on its way).

import { afterEach, describe, expect, it, vi } from "vitest";
import { FakeShell, type Handler } from "./fakeShell.ts";

let shell: FakeShell;

const mockup = (id: string, kind = "ui") => {
  const at = id.lastIndexOf("/");
  return { id, name: id.slice(at + 1), dir: at < 0 ? "" : id.slice(0, at), kind, path: `.papote/mockups/${id}.ui.json`, bytes: 10 };
};
const SOURCE = '{ "tag": "ui-text", "children": ["Hello"] }';
const listing = (...ids: string[]) => ({ state: "ok", folder: ".papote/mockups", mockups: ids.map((id) => mockup(id)) });

async function start(handlers: Record<string, Handler>, path: string[] = []): Promise<void> {
  shell = new FakeShell(handlers);
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(path);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

afterEach(() => vi.clearAllTimers());

describe("a mockup's source", () => {
  it("gives a link that works for a name with a space", async () => {
    await start({ list: () => listing("auth/Sign in"), get: () => ({ ...mockup("auth/Sign in"), source: SOURCE }) }, ["auth", "Sign in"]);
    shell.event(shell.one("ui-segmented"), "change", { value: "source" });
    await shell.settle();
    expect(shell.text()).toContain("[Sign in](mockup:auth/Sign%20in)");
    expect(shell.text()).not.toContain("(mockup:auth/Sign in)");
  });

  it("offers its menu the encoded link for the prepared prompts", async () => {
    await start({ list: () => listing("auth/Sign in"), get: () => ({ ...mockup("auth/Sign in"), source: SOURCE }) }, ["auth", "Sign in"]);
    const withMenu = shell.all("ui-stack").find((n) => n.props.menu === "mockups.mockup");
    expect((withMenu?.props.menuContext as Record<string, string>).link).toBe("mockup:auth/Sign%20in");
  });
});

describe("the headers", () => {
  it("name a folder with its count, Refresh and New mockup", async () => {
    await start({ list: () => listing("auth/Sign in", "auth/Sign up", "Home"), get: () => null }, ["~folder", "auth"]);
    expect(shell.one("ui-page-header").props).toMatchObject({ title: "auth", icon: "folder" });
    expect(shell.all("ui-heading")).toEqual([]);
    const bar = shell.one("ui-page-toolbar");
    expect((bar.props.items as { key: string }[]).map((i) => i.key)).toEqual(["refresh", "new"]);
    shell.event(bar, "press", { key: "new" });
    await shell.settle();
    expect(shell.one("ui-form-dialog")).toBeTruthy();
  });

  it("name an open mockup with its kind, the mode switch, the wand's slot and its tools", async () => {
    await start({ list: () => listing("auth/Sign in"), get: () => ({ ...mockup("auth/Sign in"), source: SOURCE }) }, ["auth", "Sign in"]);
    const header = shell.one("ui-page-header");
    expect(header.props).toMatchObject({ title: "Sign in", badge: { label: "Papote UI" } });
    const bar = shell.one("ui-page-toolbar");
    expect(bar.children.map((id) => shell.nodes.get(id)?.tag)).toEqual(["ui-segmented", "ui-row"]);
    expect(shell.one("ui-row", { wandSlot: true })).toBeTruthy();
    expect((bar.props.items as { key: string }[]).map((i) => i.key)).toEqual(["edit", "move", "delete"]);
    shell.event(bar, "press", { key: "edit" });
    await shell.settle();
    expect(String(shell.sent("navigate").at(-1)?.route)).toMatch(/^papote:files\/\.papote\/mockups\/auth\/Sign(%20| )in\.ui\.json$/);
    shell.event(bar, "press", { key: "delete" });
    await shell.settle();
    expect(shell.one("ui-confirm")).toBeTruthy();
  });
});

describe("the live page", () => {
  it("scrolls as one box holding the breadcrumb and the mockup, so a mockup that fills the tab is never squeezed", async () => {
    await start({ list: () => listing("auth/Sign in"), get: () => ({ ...mockup("auth/Sign in"), source: SOURCE }) }, ["auth", "Sign in"]);
    const scroll = shell.one("ui-scroll", { label: "Sign in, scrollable" });
    const inside = (tag: string): boolean => {
      const walk = (id: string): boolean => shell.nodes.get(id)?.tag === tag || (shell.nodes.get(id)?.children ?? []).some(walk);
      return scroll.children.some(walk);
    };
    expect(inside("ui-breadcrumb")).toBe(true);
    expect(inside("ui-panel")).toBe(true);
    expect(inside("ui-page-header")).toBe(false);
    shell.event(shell.one("ui-segmented"), "change", { value: "source" });
    await shell.settle();
    expect(shell.all("ui-scroll", { label: "Sign in, scrollable" })).toHaveLength(0);
  });
});

describe("loads that overlap", () => {
  it("never draw an older listing over a newer one", async () => {
    let release: (value: unknown) => void = () => undefined;
    let calls = 0;
    await start({
      list: () => {
        calls += 1;
        // The first answer is held until the second load has drawn.
        return calls === 2 ? new Promise((r) => { release = r; }) : listing("New one");
      },
      get: () => ({ ...mockup("New one"), source: SOURCE }),
    });
    shell.viewEvent("changed");
    await shell.settle();
    shell.go([]);
    await shell.settle();
    expect(shell.text()).toContain("New one");
    release(listing("Old one"));
    await shell.settle();
    expect(shell.text()).toContain("New one");
    expect(shell.text()).not.toContain("Old one");
  });
});
