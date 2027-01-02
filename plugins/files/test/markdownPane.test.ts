// A Markdown file in the tab view (views/tab.ts, filePane.ts), run against a stand-in shell
// (fakeShell.ts): the Text | Rendered switch, the default mode, the memory per file, the address's
// hints, what Rendered shows with unsaved edits, the links of a rendered document, and that no
// record or command ever names a node the shell no longer holds.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { strings } from "../views/strings.ts";
import { FakeShell } from "./fakeShell.ts";
import "./loadTab.ts";

const s = strings("en");

const listings: Record<string, unknown> = {
  "": { path: "", entries: [{ name: "docs", dir: true }, { name: "src", dir: true }, { name: "README.md", dir: false, size: 10 }] },
  docs: { path: "docs", entries: [{ name: "b.md", dir: false, size: 10 }, { name: "big.md", dir: false, size: 10 }] },
  src: { path: "src", entries: [{ name: "main.rs", dir: false, size: 30 }] },
};
const texts: Record<string, string> = {
  "README.md": "# Readme\n\nSee [b](docs/b.md#usage).\n",
  "docs/b.md": "# B\n\n## Usage\n",
  "docs/new.md": "",
  "src/main.rs": "fn main() {}\n",
};
const DIRS = ["", "docs", "src"];

let shell: FakeShell;
/** A promise `editor.open` waits on, when a test holds it. */
let held: Promise<void> | null = null;

async function start(): Promise<void> {
  held = null;
  shell = new FakeShell({
    "tree.list": ({ path }) => listings[String(path)] ?? Promise.reject(new Error("no such folder")),
    "file.info": ({ path }) => {
      const p = String(path);
      if (DIRS.includes(p)) return { path: p, dir: true };
      if (p in texts || p === "docs/big.md") return { path: p, size: texts[p] === "" ? 0 : 10, binary: false, tooLarge: false, maxOpenMB: 8 };
      return Promise.reject(new Error(`${p} is not in the workspace folder`));
    },
    "editor.open": async ({ path }) => {
      if (held) await held;
      const p = String(path);
      if (p === "docs/big.md") return { version: "v1", size: 600_000, lines: 2, eol: "\n", encoding: "utf-8", mode: "buffer" };
      return { version: "v1", size: 10, lines: 3, eol: "\n", encoding: "utf-8", mode: "buffer", text: texts[p] };
    },
    "editor.read": ({ path, version, from, to }) => ({ version, from, to, text: path === "docs/big.md" ? "# Big\n\npart" : "" }),
  });
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init();
  await shell.settle();
}

async function open(path: string[], query: Record<string, string> = {}): Promise<void> {
  shell.post({ t: "context", context: { tab: "files", path, query } });
  await shell.settle();
}

const switcher = () => shell.find("ui-segmented");
const markdown = () => shell.find("ui-markdown");
const editor = () => shell.find("ui-code-editor");
const has = (tag: string) => shell.all(tag).length > 0;
const button = (label: string) => shell.all("ui-button").find((n) => shell.text(n) === label);

async function pick(mode: "text" | "rendered"): Promise<void> {
  shell.event(switcher(), "change", { value: mode });
  await shell.settle();
}

async function editorSays(name: string, payload: unknown): Promise<void> {
  shell.event(editor(), name, payload);
  await shell.settle();
}

function sent<T>(t: string): T[] {
  return shell.messages.filter((m) => (m as { t?: string }).t === t) as T[];
}
const closed = () => sent<{ name: string; node: string }>("command").filter((m) => m.name === "doc.close").map((m) => m.node);

beforeEach(start);

afterEach(async () => {
  try {
    // No path may name a node the shell no longer holds: the SDK throws (the view reports an
    // `error`), and the shell refuses a record or command for it.
    expect(sent("error")).toEqual([]);
    expect(shell.refused).toEqual([]);
    const live = new Set([...shell.walk()].map((n) => n.id));
    const late = sent<{ node: string; name: string }>("command").filter((c) => c.name !== "doc.close" && !live.has(c.node) && !closed().includes(c.node));
    expect(late).toEqual([]);
  } finally {
    // The view is closed as the shell closes it (as in diskSync.test.ts). Left running, its disk
    // watch looks again on a real timer (POLL_MS) during a later test: its `editor.version` call
    // goes to that test's shell, whose answer settles the new view's call of the same id (the
    // `editor.open` or `editor.read` of a rendered file, say) with an error.
    shell.post({ t: "dispose" });
    await shell.settle();
  }
});

describe("a Markdown file in the Files tab", () => {
  it("opens Rendered, with the switch and no heading of its own", async () => {
    await open(["README.md"]);
    expect(markdown().props).toEqual({ text: texts["README.md"], path: "README.md" });
    expect(switcher().props).toMatchObject({ value: "rendered", label: s.t("modeLabel") });
    expect((switcher().props.options as { label: string }[]).map((o) => o.label)).toEqual([s.t("modeText"), s.t("modeRendered")]);
    expect([has("ui-code-editor"), has("ui-heading"), button(s.t("save"))]).toEqual([false, false, undefined]);
  });

  it("names the file in its page header, with Copy path, Save and the switch in its toolbar and Refresh as its action", async () => {
    await open(["README.md"]);
    const header = shell.find("ui-page-header", (n) => n.props.icon === undefined);
    expect(header.props).toMatchObject({ title: "README.md", truncate: "middle" });
    const toolbar = shell.find("ui-page-toolbar", (n) => header.children.includes(n.id));
    expect(toolbar.props).toMatchObject({ label: s.t("fileActions"), items: [{ key: "refresh", label: s.t("refreshFile"), iconOnly: true }] });
    expect(toolbar.children).toHaveLength(3);
    const tagsIn = (id: string | undefined) =>
      [...shell.walk(id ?? "~")].map((n) => n.tag).filter((tag) => tag === "ui-copy-button" || tag === "ui-button" || tag === "ui-segmented" || tag === "ui-icon-button");
    // Save and the switch are each in a row that never wraps, a place for the wand after them.
    const [copyBox, saveRow, switchRow] = toolbar.children;
    const [saveBox, bySave] = shell.nodes.get(saveRow ?? "")?.children ?? [];
    const [switchBox, bySwitch] = shell.nodes.get(switchRow ?? "")?.children ?? [];
    const slots = () => [bySave, bySwitch].map((id) => shell.nodes.get(id ?? "")?.props.wandSlot);
    expect(shell.nodes.get(switchRow ?? "")?.props.wrap ?? false).toBe(false);
    expect(slots()).toEqual([false, true]);
    expect([tagsIn(copyBox), tagsIn(saveBox), tagsIn(switchBox)]).toEqual([["ui-copy-button"], [], ["ui-segmented"]]);
    await pick("text");
    expect([tagsIn(copyBox), tagsIn(saveBox), tagsIn(switchBox)]).toEqual([["ui-copy-button"], ["ui-button"], ["ui-segmented"]]);
    expect(slots()).toEqual([false, true]);
    // A file with no switch: the wand goes beside Save; back here, beside the switch again.
    await open(["src", "main.rs"]);
    expect(slots()).toEqual([true, false]);
    await open(["README.md"]);
    expect(slots()).toEqual([false, true]);
    await pick("rendered");
    const padded = () => shell.all("ui-stack").filter((n) => n.props.padInline !== undefined || n.props.pad !== undefined);
    const inside = (tag: string) => padded().some((box) => [...shell.walk(box.id)].some((n) => n.tag === tag));
    expect(inside("ui-markdown")).toBe(false);
    await pick("text");
    expect([has("ui-code-editor"), inside("ui-code-editor")]).toEqual([true, false]);
  });

  it("opens a new or empty Markdown file in Text, unless the person chose Rendered for it", async () => {
    await open(["docs", "new.md"]);
    expect([editor().props.doc, has("ui-markdown"), switcher().props.value]).toEqual(["docs/new.md", false, "text"]);
    await pick("rendered");
    await open(["src", "main.rs"]);
    await open(["docs", "new.md"]);
    // Rendered, it says it is empty rather than show a blank pane, and offers Text.
    expect([has("ui-code-editor"), has("ui-markdown"), switcher().props.value]).toEqual([false, false, "rendered"]);
    expect(shell.find("ui-empty").props.title).toBe(s.t("emptyDoc"));
    shell.event(shell.find("ui-button", (n) => shell.text(n) === s.t("emptyDocEdit")), "press", {});
    await shell.settle();
    expect([editor().props.doc, has("ui-empty"), switcher().props.value]).toEqual(["docs/new.md", false, "text"]);
  });

  it("opened to edit (`view=text`, what another plugin's Edit link asks) shows Text, the switch still there to go to Rendered and back", async () => {
    await open(["README.md"], { view: "text" });
    expect([editor().props.doc, has("ui-markdown"), switcher().props.value]).toEqual(["README.md", false, "text"]);
    await pick("rendered");
    expect([has("ui-markdown"), switcher().props.value]).toEqual([true, "rendered"]);
    await pick("text");
    expect([editor().props.doc, switcher().props.value]).toEqual(["README.md", "text"]);
  });

  it("has no switch for another file", async () => {
    await open(["src", "main.rs"]);
    expect([has("ui-segmented"), has("ui-markdown"), has("ui-code-editor")]).toEqual([false, false, true]);
    const toolbar = shell.find("ui-page-toolbar", (n) => n.props.label === s.t("fileActions"));
    expect([...shell.walk(toolbar.id)].filter((n) => n.tag === "ui-button").map((n) => shell.text(n))).toEqual([s.t("save")]);
  });

  it("switches to Text and back, closing the clean document before its editor goes", async () => {
    await open(["README.md"]);
    const sw = switcher().id;
    await pick("text");
    const first = editor();
    expect([first.props.doc, has("ui-markdown"), switcher().id, switcher().props.value]).toEqual(["README.md", false, sw, "text"]);
    expect(button(s.t("save"))).toBeDefined();
    await pick("rendered");
    expect([has("ui-code-editor"), markdown().props.text, switcher().id]).toEqual([false, texts["README.md"], sw]);
    expect(closed()).toEqual([first.id]);
    await pick("text");
    expect(editor().id).not.toBe(first.id);
  });

  it("keeps an unsaved buffer while Rendered, says its edits are not shown, and takes it back in Text", async () => {
    await open(["README.md"], { view: "text" });
    await editorSays("dirty", { dirty: true, rev: 1 });
    await pick("rendered");
    expect(closed()).toEqual([]);
    expect(markdown().props.text).toBe(texts["README.md"]);
    expect(shell.all("ui-text").some((n) => shell.text(n) === s.t("renderedUnsaved"))).toBe(true);
    expect(shell.find("ui-page-header", (n) => n.props.icon === undefined).props.badge).toEqual({ label: s.t("unsaved"), tone: "warning" });
    await pick("text");
    expect(editor().props.doc).toBe("README.md");
    expect(button(s.t("save"))?.props.disabled).toBe(false);
    expect(shell.all("ui-text").some((n) => shell.text(n) === s.t("renderedUnsaved"))).toBe(false);
    // Leaving the file keeps the buffer; nothing was closed.
    await open(["src", "main.rs"]);
    expect(closed()).toEqual([]);
  });

  it("Rendered with unsaved edits offers Save and hears Ctrl S: saved in Text, then Rendered again", async () => {
    const saves = () => sent<{ name: string }>("command").filter((c) => c.name === "save.run").length;
    for (const how of ["button", "key"] as const) {
      await open(["README.md"], { view: "text" });
      await editorSays("dirty", { dirty: true, rev: 1 });
      await pick("rendered");
      expect(button(s.t("save"))?.props.disabled).toBe(false);
      const before = saves();
      if (how === "button") shell.event(button(s.t("save")) ?? editor(), "press", {});
      else shell.event(shell.find("ui-stack", (n) => Array.isArray(n.props.keys) && n.props.keys.includes("Mod+S")), "key", { name: "Mod+S" });
      await shell.settle();
      // The editor is back to save the buffer it takes from the shell's store.
      expect([saves(), switcher().props.value]).toEqual([before + 1, "text"]);
      await editorSays("dirty", { dirty: true, rev: 1 });
      await editorSays("saved", { version: "v2", rev: 1 });
      expect([has("ui-code-editor"), has("ui-markdown"), switcher().props.value]).toEqual([false, true, "rendered"]);
      expect(button(s.t("save"))).toBeUndefined();
      await open(["src", "main.rs"]);
    }
  });

  it("remembers each file's mode for the session", async () => {
    await open(["README.md"]);
    await pick("text");
    await open(["src", "main.rs"]);
    await open(["docs", "b.md"]);
    expect(switcher().props.value).toBe("rendered");
    await open(["README.md"]);
    expect([switcher().props.value, editor().props.doc]).toEqual(["text", "README.md"]);
  });

  it("takes the address's view hint, Text for lines, and drops the hints", async () => {
    await open(["README.md"], { view: "text" });
    expect(editor().props.doc).toBe("README.md");
    await open(["README.md"], { view: "rendered" });
    expect(has("ui-markdown")).toBe(true);
    await open(["README.md"], { line: "3" });
    const reveal = sent<{ name: string; node: string; args: unknown }>("command").filter((c) => c.name === "reveal");
    expect(reveal).toEqual([{ t: "command", node: editor().id, name: "reveal", args: { line: 3, to: 3, ring: true } }]);
    const drops = sent<{ query?: unknown; replace?: boolean }>("navigate").filter((n) => n.replace);
    expect(drops).toHaveLength(3);
    expect(drops.every((n) => JSON.stringify(n.query) === "{}")).toBe(true);
  });

  it("draws the first part of a file over 512 KiB from editor.read", async () => {
    await open(["docs", "big.md"]);
    expect(markdown().props.text).toBe("# Big\n\npart");
  });

  it("drops a slow text when the person moved on, without naming a removed node", async () => {
    let release = () => {};
    held = new Promise((r) => (release = r));
    await open(["README.md"]);
    await pick("text");
    await open(["src", "main.rs"]);
    release();
    await shell.settle();
    expect([has("ui-markdown"), editor().props.doc]).toEqual([false, "src/main.rs"]);
  });

  it("follows its links: a file, a folder, a missing path, none", async () => {
    await open(["README.md"]);
    const navigations = () => sent<{ path?: string[]; query?: unknown; replace?: boolean }>("navigate").filter((n) => !n.replace);
    shell.event(markdown(), "link", { href: "docs/b.md#usage", path: "docs/b.md", anchor: "usage" });
    await shell.settle();
    expect(navigations()).toEqual([{ t: "navigate", path: ["docs", "b.md"], query: { view: "rendered" } }]);
    shell.event(markdown(), "link", { href: "src/main.rs", path: "src/main.rs" });
    await shell.settle();
    expect(navigations()[1]).toEqual({ t: "navigate", path: ["src", "main.rs"], query: {} });
    shell.event(markdown(), "link", { href: "src/", path: "src" });
    await shell.settle();
    expect(navigations()).toHaveLength(2);
    expect(shell.find("ui-tree").props.selected).toEqual(["src"]);
    shell.event(markdown(), "link", { href: "gone.md", path: "gone.md" });
    await shell.settle();
    expect(sent<{ text: string; tone?: string }>("toast").map((t) => t.tone)).toEqual(["warning"]);
    const before = shell.messages.length;
    shell.event(markdown(), "link", { href: "#nowhere", anchor: "nowhere" });
    await shell.settle();
    // Nothing but drawing, and the view's store catching up with the row selected above (kept.ts).
    expect(shell.messages.slice(before).filter((m) => !["mutations", "state-set"].includes(String((m as { t?: string }).t)))).toEqual([]);
  });

  it("closing its tab with unsaved edits shown Rendered goes to Text, where Don't save drops them", async () => {
    await open(["README.md"]);
    await pick("text");
    await editorSays("dirty", { dirty: true, rev: 1 });
    await pick("rendered");
    expect(has("ui-code-editor")).toBe(false);
    shell.event(shell.find("ui-tabs", (n) => n.props.label === s.t("tabsLabel")), "close", { key: "README.md" });
    await shell.settle();
    const dialog = shell.find("ui-dialog", (n) => n.props.title === s.t("closeTitle", { name: "README.md" }));
    const discard = [...shell.walk(dialog.id)].find((n) => n.tag === "ui-button" && shell.text(n) === s.t("closeDiscard"));
    if (!discard) throw new Error("no Don't save");
    shell.event(discard, "press", {});
    await shell.settle();
    // The Text editor built for the drop, once, while in the tree.
    expect(closed()).toHaveLength(1);
    expect(has("ui-code-editor")).toBe(false);
    expect(shell.all("ui-tabs").some((n) => n.props.label === s.t("tabsLabel"))).toBe(false);
  });
});
