// The Files tab at a viewed worktree (wiki: Files plugin › Following a viewed worktree), run in the
// tab view against a stand-in shell (fakeShell.ts): every call names the worktree, the banner, the
// editor's source and document, the tree's watch prefixed, the tabs kept per root, and the fall
// back to the main checkout when the worktree is gone.

import { afterEach, describe, expect, it, vi } from "vitest";
import { strings } from "../views/strings.ts";
import { FakeShell } from "./fakeShell.ts";
import "./loadTab.ts";

const s = strings("en");

/** Each root's files: the main checkout's and the worktree `fix-x`'s. */
const FILES: Record<string, string[]> = { "": ["a.txt", "main.txt"], "fix-x": ["a.txt", "wt.txt"] };

let shell: FakeShell;
let gone: Set<string>;
let watched: { id: string; paths: string[] }[];
/** While set, the main checkout's listings wait for the test to answer them. */
let heldMain: ((entries: string[]) => void)[] | null = null;

const rootOf = (args: Record<string, unknown>) => (typeof args.folder === "string" ? args.folder : "");

/** The backend: answers at the root `folder` names, or `worktree-gone` for a gone one. */
function backend(answer: (root: string, args: Record<string, unknown>) => unknown) {
  return (args: Record<string, unknown>) => {
    const root = rootOf(args);
    if (gone.has(root)) return Promise.reject(Object.assign(new Error(`worktree-gone: the worktree ${root} is not there`), { data: { reason: "worktree-gone" } }));
    return answer(root, args);
  };
}

const init = (worktree: string | null, path: string[] = []) => ({
  t: "init", api: 1, slot: "shell.tab", context: { tab: "files", path, query: {} }, theme: { mode: "light", tokens: {} }, locale: "en", size: "regular", worktree,
});

async function start(worktree: string | null, path: string[] = [], goneRoots: string[] = []): Promise<void> {
  gone = new Set(goneRoots);
  watched = [];
  heldMain = null;
  shell = new FakeShell({
    "tree.list": backend(async (root) => {
      const names = root === "" && heldMain ? await new Promise<string[]>((answer) => heldMain?.push(answer)) : (FILES[root] ?? []);
      return { path: "", entries: names.map((name) => ({ name, dir: false, size: 1 })) };
    }),
    "file.info": backend((root, { path }) =>
      (FILES[root] ?? []).includes(String(path)) ? { path, size: 1, binary: false, tooLarge: false, maxOpenMB: 8 } : Promise.reject(new Error(`${String(path)}: not found`)),
    ),
    "papote:watch": ({ id, paths }) => {
      watched.push({ id: String(id), paths: paths as string[] });
      return { id: `v1.${String(id)}` };
    },
  });
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.post(init(worktree, path));
  await shell.settle();
}

/** The shell tells the view the address now shows `worktree`. */
async function view(worktree: string | null): Promise<void> {
  shell.post(init(worktree));
  await shell.settle();
  // The switch lists the tree, then looks for the file: more turns than one settle waits for.
  for (let i = 0; i < 3; i++) await shell.settle();
}

async function open(path: string): Promise<void> {
  shell.post({ t: "context", context: { tab: "files", path: path.split("/"), query: {} } });
  await shell.settle();
}

function sent<T>(t: string): T[] {
  return shell.messages.filter((m) => (m as { t?: string }).t === t) as T[];
}
const callsOf = (handler: string) => shell.calls.filter((c) => c.handler === handler).map((c) => c.args);
const rows = () => shell.rows(shell.find("ui-tree", (n) => n.props.label === s.t("treeLabel")));
const tabKeys = () => {
  const strip = shell.all("ui-tabs").find((n) => n.props.label === s.t("tabsLabel"));
  return strip ? strip.children.map((id) => shell.nodes.get(id)?.props.key) : [];
};
const banner = () => shell.all("ui-callout").find((n) => n.props.icon === "git-branch");
const editor = () => shell.find("ui-code-editor");

afterEach(async () => {
  try {
    expect(shell.refused).toEqual([]);
    expect(sent("error")).toEqual([]);
  } finally {
    shell.post({ t: "dispose" });
    await shell.settle();
  }
});

describe("a view at a worktree", () => {
  it("lists, opens and edits under the worktree, and says so in a banner", async () => {
    await start("fix-x", ["wt.txt"]);
    expect(callsOf("tree.list")[0]).toEqual({ path: "", folder: "fix-x" });
    expect(rows()).toEqual(["a.txt", "wt.txt"]);
    expect(callsOf("file.info").at(-1)).toEqual({ path: "wt.txt", folder: "fix-x" });
    // The editor calls its handlers itself: its source and document carry the root.
    expect(editor().props).toMatchObject({ path: "wt.txt", doc: "wt:fix-x:wt.txt", source: "wt.sfix_x.editor" });
    const b = banner();
    expect(b).toBeDefined();
    expect(shell.text(b)).toContain(s.t("worktreeBanner", { slug: "fix-x" }));
    // The tree's watch names the worktree's folder from the workspace folder.
    expect(watched.filter((w) => w.id === "tree").at(-1)?.paths).toEqual([".papote/work/fix-x"]);
    expect(watched.at(-1)).toEqual({ id: "disk-1", paths: [".papote/work/fix-x/wt.txt"] });
  });

  it("goes back to the main checkout from the banner", async () => {
    await start("fix-x");
    const back = [...shell.walk(banner()?.id)].find((n) => n.tag === "ui-button");
    if (!back) throw new Error("no Back button");
    shell.event(back, "press", {});
    await shell.settle();
    expect(sent<{ worktree?: unknown }>("navigate").at(-1)?.worktree).toBeNull();
  });

  it("keeps a long name on one line, whole in a tooltip, with Back beside or under it", async () => {
    const slug = "redo-the-readme-to-be-formated-more-like";
    const name = s.t("worktreeBanner", { slug });
    await start(slug);
    const b = banner();
    if (!b) throw new Error("no banner");
    // The name and the button are the callout's own children: in a row or a stack the name could not shrink.
    const [text, back] = b.children.map((id) => shell.nodes.get(id));
    expect(text).toMatchObject({ tag: "ui-text", props: { truncate: true } });
    expect(shell.text(text)).toBe(name);
    expect(back?.tag).toBe("ui-button");
    expect(shell.text(back)).toBe(s.t("worktreeBack"));
    // Bordered, so its box lines up with the name when it wraps under it.
    expect(back?.props.emphasis).toBeUndefined();
    // The tooltip is on the box that holds the banner, and says the whole name.
    const box = shell.all("ui-stack").find((n) => n.children.includes(b.id));
    expect(shell.one("ui-tooltip", { for: box?.id }).props.text).toBe(name);
  });

  it("draws nothing for the main checkout, and calls without a folder", async () => {
    await start(null, ["main.txt"]);
    expect(banner()).toBeUndefined();
    expect(callsOf("tree.list")[0]).toEqual({ path: "" });
    expect(editor().props).toMatchObject({ doc: "main.txt", source: "editor" });
    expect(watched.filter((w) => w.id === "tree").at(-1)?.paths).toEqual(["."]);
    expect(watched.at(-1)?.paths).toEqual(["main.txt"]);
  });
});

describe("when the worktree changes", () => {
  it("keeps the tabs of each root, and the file in the address when the new root has it", async () => {
    await start(null);
    await open("main.txt");
    await open("a.txt");
    expect(tabKeys()).toEqual(["main.txt", "a.txt"]);

    await view("fix-x");
    // a.txt is in the worktree too: it stays open, there, in a tab of the worktree's own.
    expect(tabKeys()).toEqual(["a.txt"]);
    expect(editor().props).toMatchObject({ path: "a.txt", doc: "wt:fix-x:a.txt" });
    expect(rows()).toEqual(["a.txt", "wt.txt"]);
    expect(sent<{ path?: string[]; replace?: boolean }>("navigate").at(-1)).toMatchObject({ path: ["a.txt"], replace: true });
    await open("wt.txt");
    expect(tabKeys()).toEqual(["a.txt", "wt.txt"]);

    await view(null);
    // wt.txt is not in the main checkout: its last current tab comes back, and all its tabs.
    expect(tabKeys()).toEqual(["main.txt", "a.txt"]);
    expect(editor().props).toMatchObject({ path: "a.txt", doc: "a.txt", source: "editor" });
    expect(rows()).toEqual(["a.txt", "main.txt"]);

    await view("fix-x");
    expect(tabKeys()).toEqual(["a.txt", "wt.txt"]);
    expect(watched.filter((w) => w.id === "tree").at(-1)?.paths).toEqual([".papote/work/fix-x"]);
  });

  it("gives a row's Copy path and link the file's path from the workspace folder", async () => {
    await start("fix-x");
    const row = shell.all("ui-list-item").find((n) => n.props.key === "wt.txt");
    expect(row?.props.menuContext).toMatchObject({ path: "wt.txt", full_path: ".papote/work/fix-x/wt.txt", link: "file:.papote/work/fix-x/wt.txt" });
  });

  it("closes a Rename dialog asked at the root left, which then renames nothing", async () => {
    await start("fix-x");
    const tree = shell.find("ui-tree", (n) => n.props.label === s.t("treeLabel"));
    shell.event(tree, "key", { name: "F2", key: "a.txt" });
    await shell.settle();
    const dialog = () => shell.find("ui-form-dialog", (n) => n.props.title === s.t("renameTitle"));
    expect(dialog().props.open).toBe(true);
    await view(null);
    expect(dialog().props.open).toBe(false);
    shell.event(dialog(), "submit", null);
    await shell.settle();
    expect(callsOf("file.rename")).toEqual([]);
  });

  it("never fills the worktree's tree with a listing of the main checkout answered late", async () => {
    await start(null);
    heldMain = [];
    shell.event(shell.one("ui-icon-button", { label: s.t("refreshTree") }), "press", {});
    await shell.settle();
    const late = heldMain;
    heldMain = null;
    await view("fix-x");
    for (const answer of late) answer(["late.txt"]);
    for (let i = 0; i < 3; i++) await shell.settle();
    expect(rows()).toEqual(["a.txt", "wt.txt"]);
  });

  it("drops the hints of the address", async () => {
    await start(null);
    shell.post({ t: "context", context: { tab: "files", path: ["a.txt"], query: { line: "3" } } });
    await shell.settle();
    await view("fix-x");
    expect(sent<{ query?: unknown }>("navigate").at(-1)).toMatchObject({ path: ["a.txt"], query: {}, replace: true });
  });
});

describe("unsaved buffers", () => {
  it("stay with their root: kept in the shell's store, told to the backend at their root", async () => {
    await start("fix-x", ["a.txt"]);
    shell.event(editor(), "dirty", { dirty: true, rev: 1 });
    await shell.settle();
    expect(callsOf("editor.dirty").at(-1)).toEqual({ path: "a.txt", dirty: true, folder: "fix-x" });
    const kept = editor().id;
    await view(null);
    // Left unsaved: its document is not closed, and the main checkout's a.txt is another one.
    expect(sent<{ name: string; node: string }>("command").filter((c) => c.name === "doc.close" && c.node === kept)).toEqual([]);
    expect(editor().props).toMatchObject({ path: "a.txt", doc: "a.txt" });
    await view("fix-x");
    expect(editor().props).toMatchObject({ doc: "wt:fix-x:a.txt" });
  });

  it("of a gone worktree stay in memory, and the toast counts them", async () => {
    await start("fix-x", ["a.txt"]);
    shell.event(editor(), "dirty", { dirty: true, rev: 1 });
    await shell.settle();
    gone.add("fix-x");
    // The next listing finds it gone (a folder opened, the Refresh button, a watch).
    shell.event(shell.find("ui-tree", (n) => n.props.label === s.t("treeLabel")), "toggle", { key: "nowhere", expanded: true });
    for (let i = 0; i < 3; i++) await shell.settle();
    expect(sent<{ text: string }>("toast").map((t) => t.text)).toContain(s.plural("worktreeGoneUnsaved", 1, { slug: "fix-x" }));
    expect(tabKeys()).toEqual([]);
  });

  it("of the main checkout are not touched by a close asked at a worktree that goes", async () => {
    await start(null, ["a.txt"]);
    shell.event(editor(), "dirty", { dirty: true, rev: 1 });
    await shell.settle();
    const main = editor().id;
    await view("fix-x");
    shell.event(editor(), "dirty", { dirty: true, rev: 1 });
    await shell.settle();
    const strip = shell.all("ui-tabs").find((n) => n.props.label === s.t("tabsLabel"));
    if (!strip) throw new Error("no tab strip");
    shell.event(strip, "close", { key: "a.txt" });
    await shell.settle();
    const dialog = () => shell.find("ui-dialog", (n) => n.props.title === s.t("closeTitle", { name: "a.txt" }));
    expect(dialog().props.open).toBe(true);
    gone.add("fix-x");
    shell.event(shell.find("ui-tree", (n) => n.props.label === s.t("treeLabel")), "toggle", { key: "nowhere", expanded: true });
    for (let i = 0; i < 4; i++) await shell.settle();
    // The question was about the worktree's a.txt: it goes, and the main checkout's stays as it was.
    expect(dialog().props.open).toBe(false);
    expect(sent<{ name: string; node: string }>("command").filter((c) => c.name === "doc.close" && c.node === main)).toEqual([]);
    expect(tabKeys()).toEqual(["a.txt"]);
    expect(editor().props).toMatchObject({ doc: "a.txt" });
  });
});

describe("a worktree that is gone", () => {
  it("falls back to the main checkout with a toast, without its file of the same path", async () => {
    await start(null);
    gone.add("fix-x");
    await view("fix-x");
    expect(sent<{ worktree?: unknown; replace?: boolean; path?: string[] }>("navigate")).toContainEqual(expect.objectContaining({ worktree: null, replace: true, path: [] }));
    expect(sent<{ text: string }>("toast").map((t) => t.text)).toContain(s.t("worktreeGone", { slug: "fix-x" }));
    expect(banner()).toBeUndefined();
    expect(rows()).toEqual(["a.txt", "main.txt"]);
    expect(callsOf("tree.list").at(-1)).toEqual({ path: "" });
  });

  it("falls back at the start too, and never opens the main checkout's file of the address", async () => {
    await start("fix-x", ["a.txt"], ["fix-x"]);
    expect(sent<{ text: string }>("toast").map((t) => t.text)).toContain(s.t("worktreeGone", { slug: "fix-x" }));
    expect(banner()).toBeUndefined();
    expect(callsOf("file.info")).not.toContainEqual({ path: "a.txt" });
    expect(shell.all("ui-code-editor")).toEqual([]);
    expect(rows()).toEqual(["a.txt", "main.txt"]);
  });
});
