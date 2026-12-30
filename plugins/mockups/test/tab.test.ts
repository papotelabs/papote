// The Mockups tab against a stand-in shell and backend: the headers and cards, the live page's
// scroll boxes, what the Source view gives to copy, and loads that overlap (a navigation while a
// write's reload is still on its way).

import { afterEach, describe, expect, it, vi } from "vitest";
import { FakeShell, type Handler } from "./fakeShell.ts";
import "./loadTab.ts";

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

  it("name an open mockup with its kind and file, the mode switch, its tools, and hold the wand", async () => {
    await start({ list: () => listing("auth/Sign in"), get: () => ({ ...mockup("auth/Sign in"), source: SOURCE }) }, ["auth", "Sign in"]);
    const header = shell.one("ui-page-header");
    expect(header.props).toMatchObject({ title: "Sign in", badge: { label: "Papote UI" }, meta: ".papote/mockups/auth/Sign in.ui.json", wandSlot: true });
    const bar = shell.one("ui-page-toolbar");
    expect(bar.children.map((id) => shell.nodes.get(id)?.tag)).toEqual(["ui-segmented"]);
    expect(shell.all("ui-row", { wandSlot: true })).toEqual([]);
    expect(bar.props.items).toMatchObject([
      { key: "edit", label: "Edit in Files", show: "auto" },
      { key: "move", label: "Rename or move", show: "auto" },
      { key: "delete", label: "Delete mockup", show: "auto" },
    ]);
    shell.event(bar, "press", { key: "edit" });
    await shell.settle();
    expect(shell.sent("navigate").at(-1)?.route).toBe("papote:files/.papote/mockups/auth/Sign%20in.ui.json?view=text");
    shell.event(bar, "press", { key: "delete" });
    await shell.settle();
    expect(shell.one("ui-confirm").props).toMatchObject({ title: "Delete Sign in?", confirmLabel: "Delete mockup", cancelLabel: "Cancel", busy: false });
  });

  it("keep the same line under the title in every mode, the mode's note in the body", async () => {
    await start({ list: () => listing("Home"), get: () => ({ ...mockup("Home"), source: SOURCE }) }, ["Home"]);
    const metas: unknown[] = [];
    for (const value of ["live", "picture", "source"]) {
      shell.event(shell.one("ui-segmented"), "change", { value });
      await shell.settle();
      metas.push(shell.one("ui-page-header").props.meta);
    }
    expect(new Set(metas)).toEqual(new Set([".papote/mockups/Home.ui.json"]));
    shell.event(shell.one("ui-segmented"), "change", { value: "picture" });
    await shell.settle();
    expect(shell.text()).toContain("As it is shown in a Wiki page, a reply or a note.");
  });
});

describe("New mockup", () => {
  it("takes the kind chosen, and Enter in a field submits", async () => {
    const create = vi.fn((a: Record<string, unknown>) => ({ ...mockup(String(a.name), String(a.kind)), kind: a.kind }));
    await start({ list: () => listing("Home"), get: () => null, create }, ["~folder", "auth"]);
    shell.event(shell.one("ui-page-toolbar"), "press", { key: "new" });
    await shell.settle();
    expect(shell.one("ui-combobox", { label: "Folder" }).props).toMatchObject({ value: "auth", hint: "Leave empty for the top level, or type a path such as auth/sign-in." });
    shell.event(shell.one("ui-radio-group"), "change", { value: "wireframe" });
    shell.event(shell.one("ui-text-field", { label: "Name" }), "input", { value: "Sketch" });
    shell.event(shell.one("ui-text-field", { label: "Name" }), "submit");
    await shell.settle();
    expect(create).toHaveBeenCalledWith(expect.objectContaining({ name: "Sketch", dir: "auth", kind: "wireframe" }));
  });
});

describe("the listing's cards", () => {
  it("say the kind in words, not the file, and open the file as Text from Edit in Files", async () => {
    await start({ list: () => listing("Home"), get: () => null });
    expect(shell.text()).toContain("Papote UI");
    expect(shell.text()).not.toContain(".papote/mockups/Home.ui.json");
    shell.event(shell.one("ui-button", { label: "Edit in Files: Home" }), "press");
    await shell.settle();
    expect(shell.sent("navigate").at(-1)?.route).toBe("papote:files/.papote/mockups/Home.ui.json?view=text");
  });
});

describe("the live page", () => {
  it("holds the mockup in one box laid out at its own width, which the shell scrolls both ways when it is taller than the room left", async () => {
    await start({ list: () => listing("auth/Sign in"), get: () => ({ ...mockup("auth/Sign in"), source: SOURCE }) }, ["auth", "Sign in"]);
    expect(shell.all("ui-scroll")).toHaveLength(1);
    expect(shell.one("ui-scroll", { label: "Sign in at its own width" }).props.contentWidth).toBe(960);
    shell.event(shell.one("ui-segmented"), "change", { value: "source" });
    await shell.settle();
    expect(shell.all("ui-scroll")).toHaveLength(0);
  });
});

describe("the source", () => {
  it("is one wrapped block to copy, which holds the whole source, under a heading", async () => {
    await start({ list: () => listing("Home"), get: () => ({ ...mockup("Home"), source: SOURCE }) }, ["Home"]);
    shell.event(shell.one("ui-segmented"), "change", { value: "source" });
    await shell.settle();
    expect(shell.all("ui-markdown")).toEqual([]);
    expect(shell.byText("ui-heading", "Source, ready to paste")).toBeTruthy();
    const block = shell.one("ui-code-block");
    expect(block.props).toMatchObject({ wrap: true, label: "Source of Home, as a block to paste", copyLabel: "Copy the block" });
    expect(String(block.props.text)).toContain(SOURCE);
    expect(String(block.props.text)).toContain("mockup-ui");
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
