// The Wiki tab against a stand-in shell and backend (wiki: Wiki plugin › Tests, "The views"): the
// listing, a folder and its breadcrumb, New page, a page's settings refusing a duplicate name,
// the delete asked in place, the menus (the shell's Settings and Delete done in place or after going
// to the page, a folder card's and an unlisted page's), sources added and removed, unlisted pages, the `~folder` and
// `<id>/<heading>` addresses, and the states (no pages, no folder). What it does when something
// fails is in failures.test.ts.

import { beforeEach, describe, expect, it, vi } from "vitest";
import { FakeBackend } from "./fakeBackend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";
import "./loadTab.ts";

let shell: FakeShell;
let backend: FakeBackend;

async function start(b: FakeBackend, path: string[] = [], query: Record<string, string> = {}): Promise<void> {
  backend = b;
  shell = new FakeShell(b.handlers());
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(path, "wide", query);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function act(n: Node, name = "press", payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function type(label: string, value: string): Promise<void> {
  const field = shell.all("ui-text-field", { label }).concat(shell.all("ui-text-area", { label }));
  expect(field).toHaveLength(1);
  await act(field[0] as Node, "input", { value });
}

function sample(): FakeBackend {
  const b = new FakeBackend();
  b.add("Design principles", { id: "d1", description: "The aim of Papote.", documentation: "# Design", sources: [{ kind: "file", path: "README.md" }, { kind: "url", url: "https://x.dev", title: "Spec" }, { kind: "text", text: "Keep it short." }] });
  b.add("Release checklist", { id: "d2" });
  b.add("Restarts", { id: "d3", dir: "runner", documentation: "# Restarts\n\n## The restart button\n\nPress it." });
  b.add("Wiki plugin", { id: "d4", dir: "plugins/specs" });
  b.orphans = [{ page: ".papote/wiki/notes/draft.md", path: "wiki/notes/draft.md", title: "Draft" }];
  return b;
}

beforeEach(() => {
  vi.useRealTimers();
});

describe("the listing", () => {
  it("shows the folders, the pages with their sources and whether not written yet, and the unlisted pages", async () => {
    await start(sample());
    expect(shell.one("ui-page-header").props).toMatchObject({ title: "Wiki", icon: "book-open", meta: "4 pages · 2 folders" });
    expect(shell.all("ui-heading")).toEqual([]);
    expect(shell.byText("ui-link", "plugins").props.href).toBe("papote:wiki/~folder/plugins");
    expect(shell.text()).toContain("1 page · 1 folder");
    expect(shell.byText("ui-link", "Design principles").props.href).toBe("papote:wiki/d1");
    expect(shell.text()).toContain("3 sources");
    expect(shell.text()).not.toContain("3 sources · written");
    expect(shell.text()).toContain("No description.");
    expect(shell.text()).toContain("0 sources · Not written yet");
    expect(shell.one("ui-card", { title: "Unlisted pages" })).toBeTruthy();
    expect(shell.text()).toContain("wiki/notes/draft.md");
    expect(shell.all("ui-callout")).toEqual([]);
  });

  it("opens a page's file as Text from its card's Edit in Files, named for the page", async () => {
    await start(sample());
    await act(shell.one("ui-button", { label: "Edit in Files: Design principles" }));
    expect(shell.sent("navigate").at(-1)).toMatchObject({ route: "papote:files/.papote/wiki/design-principles.md?view=text" });
    expect(shell.calls.some((c) => c.handler === "update"), "a written page's file is there").toBe(false);
  });

  it("shows a folder with its breadcrumb, and says when no folder has the name", async () => {
    await start(sample(), ["~folder", "plugins", "specs"]);
    expect(shell.one("ui-page-header").props).toMatchObject({ title: "specs", icon: "folder", meta: "1 page" });
    expect(shell.one("ui-breadcrumb").props.items).toEqual([
      { key: "", label: "All pages" },
      { key: "plugins", label: "plugins" },
      { key: "plugins/specs", label: "specs" },
    ]);
    expect(shell.one("ui-breadcrumb").props.current).toBe(true);
    await act(shell.one("ui-breadcrumb"), "select", { key: "plugins" });
    expect(shell.sent("navigate").at(-1)).toMatchObject({ path: ["~folder", "plugins"] });
    expect(shell.byText("ui-link", "Wiki plugin")).toBeTruthy();
    expect(shell.text()).not.toContain("Unlisted pages");

    shell.context(["~folder", "nope"]);
    await shell.settle();
    expect(shell.one("ui-empty").props.title).toBe("No folder is named “nope”.");
  });

  it("asks before deleting a page, in its card, then deletes it", async () => {
    await start(sample());
    await act(shell.one("ui-icon-button", { label: "Delete Release checklist" }));
    expect(shell.one("ui-confirm").props).toMatchObject({
      title: "Delete Release checklist?",
      text: "The page and its file, .papote/wiki/release-checklist.md, are deleted. Links to it in other pages stay, and lead nowhere.",
      confirmLabel: "Delete page",
      cancelLabel: "Cancel",
      tone: "danger",
      busy: false,
    });
    await act(shell.one("ui-confirm"), "close", { reason: "button" });
    expect(shell.all("ui-confirm")).toEqual([]);
    expect(backend.docs).toHaveLength(4);

    await act(shell.one("ui-icon-button", { label: "Delete Release checklist" }));
    await act(shell.one("ui-confirm"), "confirm");
    expect(backend.docs.map((d) => d.name)).not.toContain("Release checklist");
    expect(shell.toasts().at(-1)).toMatchObject({ id: "wiki-delete", tone: "success", text: "Release checklist deleted" });
  });

  it("adds an unlisted page to the wiki, or deletes it after asking", async () => {
    const b = sample();
    b.orphans.push({ page: ".papote/wiki/old.md", path: "wiki/old.md", title: "old" });
    await start(b);
    await act(shell.one("ui-icon-button", { label: "Add wiki/notes/draft.md to the wiki" }));
    expect(backend.docs.map((d) => d.name)).toContain("Draft");
    expect(shell.told("success")).toEqual(["Draft added to the wiki"]);

    await act(shell.one("ui-icon-button", { label: "Delete wiki/old.md" }));
    expect(shell.one("ui-confirm").props).toMatchObject({ title: "Delete wiki/old.md?", text: "The file .papote/wiki/old.md is deleted. No page of the wiki lists it, so nothing else changes.", confirmLabel: "Delete file", cancelLabel: "Cancel" });
    await act(shell.one("ui-confirm"), "confirm");
    expect(shell.told("success").at(-1)).toBe("wiki/old.md deleted");
    expect(backend.orphans).toEqual([]);
    expect(shell.text()).not.toContain("Unlisted pages");
  });
});

describe("New page", () => {
  it("adds a page in the folder shown, and refuses a name another page has", async () => {
    await start(sample(), ["~folder", "runner"]);
    expect(shell.one("ui-page-toolbar").props.items).toMatchObject([
      { key: "refresh", label: "Read the wiki again", show: "auto" },
      { key: "new", label: "New page", tone: "primary" },
    ]);
    await act(shell.one("ui-page-toolbar"), "press", { key: "new" });
    expect(shell.one("ui-form-dialog").props).toMatchObject({ title: "New page", submitLabel: "Create page", cancelLabel: "Cancel", busy: false });
    expect(shell.one("ui-combobox", { label: "Folder" }).props.hint).toBe("Leave empty for the top level, or type a path such as backend/api.");
    await type("Name", "restarts");
    await act(shell.one("ui-form-dialog"), "submit");
    expect(shell.fieldError("Name")).toBe("A page named “Restarts” already exists: enter another name.");
    expect(shell.toasts()).toEqual([]);
    expect(backend.docs).toHaveLength(4);

    // Edited, the field's error goes.
    await type("Name", "Restart grace period");
    expect(shell.fieldError("Name")).toBeUndefined();
    await type("Description", "How long a run's old process may take.");
    await act(shell.one("ui-form-dialog"), "submit");
    const created = backend.docs.find((d) => d.name === "Restart grace period");
    expect(created?.dir).toBe("runner");
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "wiki-new-page", tone: "success", text: "Page created" })]);
    expect(shell.all("ui-form-dialog")).toEqual([]);
    // The new page opens.
    expect(shell.sent("navigate").at(-1)).toMatchObject({ path: [created?.id] });
  });

  it("opens from the address's hint, which it drops, and its close cancels", async () => {
    await start(sample(), [], { new: "1" });
    expect(shell.all("ui-text-field", { label: "Name" })).toHaveLength(1);
    expect(shell.sent("navigate").at(-1)).toMatchObject({ query: {}, replace: true });
    await act(shell.one("ui-form-dialog"), "close", { reason: "escape" });
    expect(shell.all("ui-text-field", { label: "Name" })).toEqual([]);
  });

});

describe("the place wiki.page (prepared conversations)", () => {
  it("is on each whole page card, with the page's facts, and the tools row holds the wand", async () => {
    await start(sample());
    const cards = shell.all("ui-stack", { menu: "wiki.page" });
    expect(shell.all("ui-row", { menu: "wiki.page" })).toEqual([]);
    expect(shell.all("ui-row", { wandSlot: true })).toHaveLength(2);
    expect(cards.map((n) => n.props.menuContext)).toEqual([
      { id: "d1", name: "Design principles", dir: "", path: ".papote/wiki/design-principles.md" },
      { id: "d2", name: "Release checklist", dir: "", path: ".papote/wiki/release-checklist.md" },
    ]);
  });

  it("is on the open page's whole container, once, with the wand in its header", async () => {
    await start(sample(), ["d3"]);
    expect(shell.all("ui-row", { wandSlot: true })).toEqual([]);
    expect(shell.one("ui-page-header", { wandSlot: true }).props.title).toBe("Restarts");
    expect(shell.one("ui-stack", { menu: "wiki.page" }).props.menuContext).toEqual({ id: "d3", name: "Restarts", dir: "runner", path: ".papote/wiki/runner/restarts.md" });
  });
});

describe("the menus", () => {
  const point = { x: 10, y: 20, via: "mouse" };
  const folderRow = (name: string) => shell.all("ui-row", { pad: 2 }).find((n) => shell.textOf(n).startsWith(name)) as Node;
  const orphanRow = () => shell.all("ui-stack", { gap: 1 }).find((n) => shell.textOf(n).includes("wiki/notes/draft.md")) as Node;

  it("does Settings and Delete from the shell's menu in place, when the page's card is shown", async () => {
    await start(sample());
    shell.viewEvent("action", { action: "settings", id: "d2" });
    await shell.settle();
    expect(shell.one("ui-form-dialog").props.title).toBe("Settings of Release checklist");
    await act(shell.one("ui-form-dialog"), "close", { reason: "button" });

    shell.viewEvent("action", { action: "delete", id: "d1" });
    await shell.settle();
    expect(shell.one("ui-confirm").props.title).toBe("Delete Design principles?");
    expect(shell.sent("navigate")).toEqual([]);
  });

  it("does them in place on the open page, and ignores what it does not know", async () => {
    await start(sample(), ["d3"]);
    shell.viewEvent("action", { action: "delete", id: "d3" });
    await shell.settle();
    expect(shell.one("ui-confirm").props.title).toBe("Delete Restarts?");
    shell.viewEvent("action", { action: "explode", id: "d3" });
    shell.viewEvent("action", { action: "delete", id: "nope" });
    shell.viewEvent("action", "junk");
    await shell.settle();
    expect(shell.sent("navigate")).toEqual([]);
    expect(shell.refused).toEqual([]);
  });

  it("goes to the page from another folder, then asks the delete once there", async () => {
    await start(sample(), ["~folder", "runner"]);
    shell.viewEvent("action", { action: "delete", id: "d1" });
    await shell.settle();
    expect(shell.sent("navigate").at(-1)).toMatchObject({ path: ["d1"] });
    shell.context(["d1"]);
    await shell.settle();
    expect(shell.one("ui-confirm").props.title).toBe("Delete Design principles?");

    shell.context(["d2"]);
    await shell.settle();
    expect(shell.all("ui-confirm")).toEqual([]);
  });

  it("goes to the page from another folder with its settings open", async () => {
    await start(sample(), ["~folder", "runner"]);
    shell.viewEvent("action", { action: "settings", id: "d1" });
    await shell.settle();
    expect(shell.sent("navigate").at(-1)).toMatchObject({ path: ["d1"] });
    shell.context(["d1"]);
    await shell.settle();
    expect(shell.one("ui-form-dialog").props.title).toBe("Settings of Design principles");
  });

  it("opens a folder card's menu at the point: Open goes to the folder", async () => {
    await start(sample());
    await act(folderRow("plugins"), "contextmenu", point);
    expect(shell.one("ui-menu").props).toMatchObject({ open: true, at: { x: 10, y: 20 }, label: "plugins: actions" });
    await act(shell.one("ui-menu-item", { label: "Open" }), "select");
    expect(shell.sent("navigate").at(-1)).toMatchObject({ path: ["~folder", "plugins"] });
    expect(shell.all("ui-menu")).toEqual([]);
  });

  it("New page here opens the form with the folder; closing the menu drops it", async () => {
    await start(sample());
    await act(folderRow("runner"), "contextmenu", point);
    await act(shell.one("ui-menu"), "close", { reason: "escape" });
    expect(shell.all("ui-menu")).toEqual([]);

    await act(folderRow("runner"), "contextmenu", point);
    await act(shell.one("ui-menu-item", { label: "New page here" }), "select");
    expect(shell.all("ui-menu")).toEqual([]);
    expect(shell.one("ui-combobox", { label: "Folder" }).props.value).toBe("runner");
  });

  it("opens an unlisted page's menu: Open file goes to Files", async () => {
    await start(sample());
    await act(orphanRow(), "contextmenu", point);
    expect(shell.one("ui-menu").props.label).toBe("Draft: actions");
    await act(shell.one("ui-menu-item", { label: "Open file" }), "select");
    expect(shell.sent("navigate").at(-1)).toMatchObject({ route: "papote:files/.papote/wiki/notes/draft.md" });
  });

  it("adds an unlisted page to the wiki, or asks to delete it, from its menu", async () => {
    await start(sample());
    await act(orphanRow(), "contextmenu", point);
    await act(shell.one("ui-menu-item", { label: "Delete…" }), "select");
    expect(shell.one("ui-confirm").props.title).toBe("Delete wiki/notes/draft.md?");
    expect(backend.orphans).toHaveLength(1);

    await act(orphanRow(), "contextmenu", point);
    await act(shell.one("ui-menu-item", { label: "Add to the wiki" }), "select");
    expect(backend.docs.map((d) => d.name)).toContain("Draft");
    expect(backend.orphans).toEqual([]);
  });
});

describe("a page", () => {
  it("shows its Markdown, its tools and its sources folded", async () => {
    await start(sample(), ["d1"]);
    expect(shell.one("ui-markdown").props).toMatchObject({ text: "# Design", path: ".papote/wiki/design-principles.md" });
    expect(shell.one("ui-page-header").props).toMatchObject({ title: "Design principles", icon: "file-text", meta: "The aim of Papote." });
    expect(shell.all("ui-heading"), "the page's own # heading stays in its Markdown").toEqual([]);
    await act(shell.one("ui-page-toolbar"), "press", { key: "edit" });
    expect(shell.sent("navigate").at(-1), "Edit opens the file as Text, not Rendered").toMatchObject({ route: "papote:files/.papote/wiki/design-principles.md?view=text" });
    expect(shell.one("ui-disclosure").props).toMatchObject({ label: "Sources (3)", open: false });
    expect(shell.text()).not.toContain("README.md");

    await act(shell.one("ui-disclosure"), "toggle", { open: true });
    expect(shell.byText("ui-link", "README.md").props.href).toBe("file:README.md");
    expect(shell.byText("ui-link", "Spec").props.href).toBe("https://x.dev");
    expect(shell.text()).toContain("Keep it short.");
    // One icon a row: a file's link is a chip with its own.
    expect(shell.all("ui-badge").map((n) => n.props.icon)).toEqual(["globe", "message-square"]);
    expect(shell.one("ui-scroll").props.label).toBe("Sources of Design principles");
    await act(shell.byText("ui-button", "Edit list in Files"));
    expect(shell.sent("navigate").at(-1)).toMatchObject({ route: "papote:files/.papote/wiki.json?view=text" });
  });

  it("opens a file whose name has a space as Text too, each segment encoded", async () => {
    const b = sample();
    b.add("My notes", { id: "d5", documentation: "# Notes" }).page = ".papote/wiki/old notes/My notes.md";
    await start(b, ["d5"]);
    await act(shell.one("ui-page-toolbar"), "press", { key: "edit" });
    expect(shell.sent("navigate").at(-1)).toMatchObject({ route: "papote:files/.papote/wiki/old%20notes/My%20notes.md?view=text" });
  });

  it("asks the shell to open wiki links and does not open a link twice", async () => {
    await start(sample(), ["d1"]);
    expect(shell.one("ui-markdown").props.wikiLinks).toBe(true);
    const before = shell.sent("navigate").length;
    await act(shell.one("ui-markdown"), "link", { href: "wiki:restarts" });
    expect(shell.sent("navigate").length, "the shell opened the chip itself").toBe(before);
  });

  it("is found by name too, and scrolls to the heading the address names, or says it has none", async () => {
    await start(sample(), ["restarts", "the-restart-button"]);
    expect(shell.one("ui-markdown").props.scrollTo).toMatchObject({ anchor: "the-restart-button" });

    shell.context(["d3", "nope"]);
    await shell.settle();
    expect(shell.text()).toContain("Restarts has no heading “nope”.");
    expect(shell.one("ui-markdown").props.scrollTo).toBeUndefined();
  });

  it("finds a heading named by its words, in any case, as well as by its anchor", async () => {
    await start(sample(), ["d3", "The Restart Button"]);
    expect(shell.one("ui-markdown").props.scrollTo).toMatchObject({ anchor: "the-restart-button" });
    expect(shell.text()).not.toContain("has no heading");

    shell.context(["d3", "The restart button!"]);
    await shell.settle();
    expect(shell.one("ui-markdown").props.scrollTo).toMatchObject({ anchor: "the-restart-button" });

    shell.context(["d3", "The missing one"]);
    await shell.settle();
    expect(shell.text()).toContain("Restarts has no heading “The missing one”.");
  });

  it("opens the page a link names, at its heading", async () => {
    await start(sample(), ["d1"]);
    await act(shell.one("ui-markdown"), "link", { href: "runner/restarts.md#the-restart-button", path: ".papote/wiki/runner/restarts.md", anchor: "the-restart-button" });
    expect(shell.sent("navigate").at(-1)).toMatchObject({ path: ["d3", "the-restart-button"] });
    await act(shell.one("ui-markdown"), "link", { href: "runner/restarts.md", path: ".papote/wiki/runner/restarts.md" });
    expect(shell.sent("navigate").at(-1)).toMatchObject({ path: ["d3"] });
  });

  it("links an http source, as well as an https one", async () => {
    const b = sample();
    b.add("Old sources", { id: "d5", sources: [{ kind: "url", url: "http://old.dev", title: "Old" }] });
    await start(b, ["d5"]);
    await act(shell.one("ui-disclosure"), "toggle", { open: true });
    expect(shell.byText("ui-link", "Old").props.href).toBe("http://old.dev");
  });

  it("shows its name as the title when its text has no # heading of its own", async () => {
    await start(sample(), ["d2"]);
    expect(shell.one("ui-page-header").props.title).toBe("Release checklist");
    expect(shell.one("ui-page-header").props.meta).toBeUndefined();
    expect(shell.one("ui-empty").props).toMatchObject({ title: "This page is not written yet", text: "Write its text in Files, or ask the agent to write it from the code." });
  });

  it("says when no page has the name, with a way back", async () => {
    await start(sample(), ["Backlinks"]);
    expect(shell.one("ui-empty").props.title).toBe("No page is named “Backlinks” in this workspace's wiki.");
    expect(shell.byText("ui-button", "All pages")).toBeTruthy();
  });

  it("adds a source from the dialog and removes one", async () => {
    await start(sample(), ["d1"]);
    await act(shell.one("ui-disclosure"), "toggle", { open: true });
    await act(shell.byText("ui-button", "Add source"));
    await act(shell.one("ui-segmented"), "change", { value: "url" });
    await act(shell.one("ui-form-dialog"), "submit");
    expect(shell.fieldError("Address")).toBe("Enter an address.");
    await type("Address", "example.com");
    await act(shell.one("ui-form-dialog"), "submit");
    const why = "source 4 (url) is not valid: a URL must start with http:// or https:// and name a host";
    expect(shell.one("ui-form-dialog").props).toMatchObject({ error: `Could not add the source: ${why}`, cause: why, busy: false });
    expect(shell.toasts()).toEqual([]);
    await type("Address", "https://example.com/doc");
    await act(shell.one("ui-form-dialog"), "submit");
    expect(backend.docs[0]?.sources.at(-1)).toEqual({ kind: "url", url: "https://example.com/doc", title: "" });
    expect(shell.all("ui-form-dialog")).toEqual([]);
    expect(shell.one("ui-disclosure").props).toMatchObject({ label: "Sources (4)", open: true });

    await act(shell.one("ui-icon-button", { label: "Remove the source README.md" }));
    expect(backend.docs[0]?.sources.map((s) => s.kind)).toEqual(["url", "text", "url"]);
    expect(shell.told("success")).toEqual(["Source added", "Source removed"]);
  });

  it("keeps a source an agent added since the page opened, when one is added or removed here", async () => {
    await start(sample(), ["d1"]);
    const doc = backend.docs[0] as (typeof backend.docs)[number];
    const agents = { kind: "text", text: "Added by an agent." } as const;
    doc.sources = [...doc.sources, agents];
    await act(shell.one("ui-disclosure"), "toggle", { open: true });
    await act(shell.byText("ui-button", "Add source"));
    await act(shell.one("ui-segmented"), "change", { value: "url" });
    await type("Address", "https://example.com/doc");
    await act(shell.one("ui-form-dialog"), "submit");
    expect(doc.sources.map((s) => s.kind)).toEqual(["file", "url", "text", "text", "url"]);
    expect(doc.sources).toContainEqual(agents);

    const later = { kind: "file", path: "src/later.rs" } as const;
    doc.sources = [...doc.sources, later];
    await act(shell.one("ui-icon-button", { label: "Remove the source README.md" }));
    expect(doc.sources).toEqual([{ kind: "url", url: "https://x.dev", title: "Spec" }, { kind: "text", text: "Keep it short." }, agents, { kind: "url", url: "https://example.com/doc" }, later]);
  });

  it("renames in its settings, refusing a name another page has", async () => {
    await start(sample(), ["d3"]);
    await act(shell.one("ui-page-toolbar"), "press", { key: "settings" });
    expect(shell.one("ui-form-dialog").props).toMatchObject({ title: "Settings of Restarts", submitLabel: "Save" });
    await type("Name", "design PRINCIPLES");
    await act(shell.one("ui-form-dialog"), "submit");
    expect(shell.fieldError("Name")).toBe("A page named “Design principles” already exists: enter another name.");
    expect(shell.toasts()).toEqual([]);

    await type("Name", "Restarting a run");
    await act(shell.one("ui-form-dialog"), "submit");
    expect(backend.docs.find((d) => d.id === "d3")?.name).toBe("Restarting a run");
    expect(shell.all("ui-form-dialog")).toEqual([]);
    expect(shell.told("success")).toEqual(["Saved"]);
  });
});

describe("the states", () => {
  it("shows the newest of overlapping loads, even when an older one answers last", async () => {
    await start(sample());
    const tick = () => new Promise((resolve) => setTimeout(resolve, 20));
    let release: () => void = () => undefined;
    backend.holdList = new Promise<void>((resolve) => {
      release = resolve;
    });
    shell.viewEvent("changed", {});
    await tick();
    backend.holdList = null;
    backend.add("Written by an agent");
    shell.viewEvent("changed", {});
    await tick();
    release();
    await shell.settle();
    expect(shell.byText("ui-link", "Written by an agent")).toBeTruthy();
    expect(shell.all("ui-spinner")).toEqual([]);
  });

  it("says there are no pages yet, and that a workspace without a folder has no wiki", async () => {
    await start(new FakeBackend());
    expect(shell.one("ui-empty").props).toMatchObject({ title: "No pages yet", text: "Add one, or have the agent write them from the code." });
    const noFolder = new FakeBackend();
    noFolder.noFolder = true;
    await start(noFolder);
    expect(shell.one("ui-empty").props.title).toBe("This workspace has no folder");
    // Its one action: where the workspace's folder is chosen.
    expect(shell.all("ui-link").map((n) => [shell.textOf(n), n.props.href])).toEqual([["Choose a folder…", "papote:settings/this-workspace#workspace-folder"]]);
    expect(shell.all("ui-button")).toEqual([]);
  });

  it("reads the wiki again when the backend says it changed", async () => {
    await start(sample());
    backend.add("Written by an agent");
    shell.viewEvent("changed", {});
    await shell.settle();
    expect(shell.byText("ui-link", "Written by an agent")).toBeTruthy();
  });
});
