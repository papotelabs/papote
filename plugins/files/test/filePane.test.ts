// The file pane (views/filePane.ts), run in the tab view against a stand-in shell (fakeShell.ts):
// no path may use the editor node again once a redraw removed it. The SDK throws for a removed
// node, which fails the view (the shell shows Reload), so each test checks that the view sent no
// `error`, that the shell refused no record, and which `doc.close` commands it sent.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { strings } from "../views/strings.ts";
import { FakeShell } from "./fakeShell.ts";
import "./loadTab.ts";

const s = strings("en");

const listings: Record<string, unknown> = {
  "": { path: "", entries: [{ name: "src", dir: true }, { name: "notes.txt", dir: false, size: 10 }] },
  src: { path: "src", entries: [{ name: "main.rs", dir: false, size: 30 }] },
};

const fileInfo = (path: string) => ({ path, size: 10, binary: false, tooLarge: false, maxOpenMB: 8 });

let shell: FakeShell;

async function start(): Promise<void> {
  shell = new FakeShell({
    "tree.list": ({ path }) => listings[String(path)] ?? Promise.reject(new Error("no such folder")),
    "file.info": ({ path }) => (path === "src" ? { path, dir: true } : fileInfo(String(path))),
  });
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init();
  await shell.settle();
}

async function open(...path: string[]): Promise<void> {
  shell.post({ t: "context", context: { tab: "files", path, query: {} } });
  await shell.settle();
}

const editor = () => shell.find("ui-code-editor");

async function editorSays(name: string, payload: unknown): Promise<void> {
  shell.event(editor(), name, payload);
  await shell.settle();
}

/** The editor nodes the view sent `doc.close` to, in order. */
function closed(): unknown[] {
  return shell.messages
    .filter((m): m is { t: string; node: string; name: string } => (m as { t?: string }).t === "command" && (m as { name?: string }).name === "doc.close")
    .map((m) => m.node);
}

function viewErrors(): unknown[] {
  return shell.messages.filter((m) => (m as { t?: string }).t === "error");
}

beforeEach(async () => {
  await start();
});

afterEach(async () => {
  shell.post({ t: "dispose" });
  await shell.settle();
});

describe("the editor node", () => {
  it("names the selection menu place, without a menuContext (the shell gives the facts)", async () => {
    await open("src", "main.rs");
    expect(editor().props.menu).toBe("files.editor-selection");
    expect(editor().props.menuContext).toBeUndefined();
  });
});

describe("the header", () => {
  // The file pane's header (not the Explorer's), and the box around it that carries its menu place.
  const header = () => shell.find("ui-page-header", (n) => n.props.icon === undefined);
  const headRow = () => shell.find("ui-stack", (n) => n.children.includes(header().id));

  it("is the place files.editor of the file shown, with its path and link", async () => {
    expect(headRow().props.menu ?? null).toBeNull();
    expect(header().props.title).toBe(s.t("noFile"));
    await open("src", "main.rs");
    expect(header().props).toMatchObject({ title: "src/main.rs", truncate: "middle" });
    expect(headRow().props.menu).toBe("files.editor");
    expect(headRow().props.menuContext).toEqual({ path: "src/main.rs", full_path: "src/main.rs", link: "file:src/main.rs" });
    await open("notes.txt");
    expect(headRow().props.menuContext).toEqual({ path: "notes.txt", full_path: "notes.txt", link: "file:notes.txt" });
    expect(viewErrors()).toEqual([]);
    expect(shell.refused).toEqual([]);
  });

  it("names no place once no file is shown", async () => {
    await open("src", "main.rs");
    await open();
    expect(headRow().props.menu ?? null).toBeNull();
    expect(headRow().props.menuContext ?? null).toBeNull();
  });

  it("holds the wand's slot in the toolbar's last control, so the wand is drawn there and not under the header", async () => {
    await open("src", "main.rs");
    const toolbar = shell.find("ui-page-toolbar", (n) => header().children.includes(n.id));
    const slot = shell.one("ui-row", { wandSlot: true });
    expect(shell.nodes.get(toolbar.children.at(-1) ?? "")?.children.at(-1)).toBe(slot.id);
    // The slot names no place of its own and holds nothing: the box around the header keeps the place and its right-click.
    expect(slot.props.menu).toBeUndefined();
    expect(slot.children).toEqual([]);
    expect(headRow().children).toEqual([header().id]);
    expect(headRow().props.menu).toBe("files.editor");
    // It stays with no file shown, where the box names no place and so no wand is drawn in it.
    await open();
    expect(shell.one("ui-row", { wandSlot: true }).id).toBe(slot.id);
    expect(headRow().props.menu ?? null).toBeNull();
    expect(shell.refused).toEqual([]);
  });

  it("keeps the wand in a row that never wraps, after the switch's box, so a narrow pane never leaves it alone on a row", async () => {
    await open("src", "main.rs");
    const toolbar = shell.find("ui-page-toolbar", (n) => header().children.includes(n.id));
    const slot = shell.one("ui-row", { wandSlot: true });
    const last = shell.nodes.get(toolbar.children.at(-1) ?? "");
    expect([last?.tag, last?.props.wrap ?? false, last?.children.length]).toEqual(["ui-row", false, 2]);
    // Before it, the switch's box (empty for this file): the wand goes with the switch, else with Save.
    expect(shell.nodes.get(last?.children[0] ?? "")?.tag).toBe("ui-stack");
    expect(last?.children[1]).toBe(slot.id);
    expect(toolbar.children).toHaveLength(3);
  });
});

describe("the Save button", () => {
  const save = () => shell.find("ui-button", (n) => shell.text(n) === s.t("save"));

  it("stays the same node while the file's unsaved mark changes, only its disabled prop moving", async () => {
    await open("notes.txt");
    const first = save().id;
    expect(save().props.disabled).toBe(true);
    await editorSays("dirty", { dirty: true });
    expect(save().id).toBe(first);
    expect(save().props.disabled).toBe(false);
    const badge = () => shell.find("ui-page-header", (n) => n.props.icon === undefined).props.badge ?? null;
    expect(badge()).toEqual({ label: s.t("unsaved"), tone: "warning" });
    await editorSays("dirty", { dirty: false });
    expect(save().id).toBe(first);
    expect(save().props.disabled).toBe(true);
    expect(badge()).toBeNull();
    expect(viewErrors()).toEqual([]);
    expect(shell.refused).toEqual([]);
  });

  // The focus is kept by the shell's ui-button, so the plugin only has to keep the node.
  it("is disabled once saved, after a press, and is still the same node", async () => {
    await open("notes.txt");
    await editorSays("dirty", { dirty: true });
    const first = save().id;
    shell.event(save(), "press", {});
    await shell.settle();
    await editorSays("dirty", { dirty: false });
    expect(save().id).toBe(first);
    expect(save().props.disabled).toBe(true);
    expect(viewErrors()).toEqual([]);
    expect(shell.refused).toEqual([]);
  });
});

describe("an editor error that says the file cannot be shown", () => {
  const says = (text: string) => shell.all("ui-text").some((n) => shell.text(n) === text);

  it("draws the binary sentence, without a type when none is known", async () => {
    await open("notes.txt");
    await editorSays("error", { code: "binary", message: "" });
    expect(says(s.t("binaryNoType", { size: s.size(10) }))).toBe(true);
  });

  it("draws the too-large sentence with the size and the limit, not the raw code", async () => {
    await open("notes.txt");
    await editorSays("error", { code: "too-large", message: "" });
    expect(says(s.t("tooLarge", { size: s.size(10), limit: s.megabytes(8) }))).toBe(true);
    expect(says(s.t("openFailed", { path: "notes.txt", reason: "too-large" }))).toBe(false);
  });
});

describe("the file pane after the editor is removed", () => {
  for (const code of ["binary", "too-large"]) {
    it(`closes the document on an editor error \`${code}\` and opens another file without failing`, async () => {
      await open("notes.txt");
      const first = editor().id;
      await editorSays("error", { code, message: "" });
      expect(shell.all("ui-code-editor")).toEqual([]);
      await open("src", "main.rs");
      expect(viewErrors()).toEqual([]);
      expect(shell.refused).toEqual([]);
      expect(editor().props.doc).toBe("src/main.rs");
      // Closed while it was still in the tree, and not named again once removed.
      expect(closed()).toEqual([first]);
    });
  }

  it("keeps an unsaved buffer on an editor error (no doc.close) and still opens another file", async () => {
    await open("notes.txt");
    await editorSays("dirty", { dirty: true });
    await editorSays("error", { code: "binary", message: "" });
    await open("src", "main.rs");
    expect(closed()).toEqual([]);
    expect(viewErrors()).toEqual([]);
    expect(shell.refused).toEqual([]);
  });

  it("reopens the same file after an editor error without failing", async () => {
    await open("notes.txt");
    await editorSays("error", { code: "too-large", message: "" });
    await open("notes.txt");
    expect(viewErrors()).toEqual([]);
    expect(shell.refused).toEqual([]);
    expect(editor().props.doc).toBe("notes.txt");
  });

  it("keeps the editor through a clash and its compare, then opens another file without failing", async () => {
    await open("notes.txt");
    const first = editor().id;
    await editorSays("dirty", { dirty: true });
    await editorSays("conflict", { theirs: "v2" });
    shell.event(shell.find("ui-button", (n) => shell.text(n) === s.t("compare")), "press", {});
    await shell.settle();
    expect(editor().id).toBe(first);
    expect(shell.all("ui-diff")).toHaveLength(1);
    // Unsaved: kept in the store, so not closed when left.
    await open("src", "main.rs");
    expect(closed()).toEqual([]);
    expect(shell.all("ui-diff")).toEqual([]);
    expect(viewErrors()).toEqual([]);
    expect(shell.refused).toEqual([]);
  });

  it("closes a clean editor once when leaving for a folder, then for nothing", async () => {
    await open("notes.txt");
    const first = editor().id;
    await open("src");
    await open();
    expect(closed()).toEqual([first]);
    expect(viewErrors()).toEqual([]);
    expect(shell.refused).toEqual([]);
  });
});
