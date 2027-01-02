// The Files tab under 40rem (views/turns.ts, tab.ts), against a stand-in shell (fakeShell.ts): the
// list side and the file page take turns through `ui-splitter`'s `narrow`. Opening a file (from the
// tree, a search result, an address) shows the page with a button back to the list; what stays in
// the list (selecting, expanding a folder) does not; no file shown shows the list.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { strings } from "../views/strings.ts";
import { FakeShell } from "./fakeShell.ts";
import "./loadTab.ts";

const s = strings("en");
let shell: FakeShell;

const listings: Record<string, { name: string; dir: boolean; size?: number }[]> = {
  "": [{ name: "src", dir: true }, { name: "a.txt", dir: false, size: 2 }, { name: "b.txt", dir: false, size: 2 }],
  src: [{ name: "c.txt", dir: false, size: 2 }],
};

beforeEach(async () => {
  shell = new FakeShell({
    "tree.list": ({ path }) => ({ path, entries: listings[String(path)] ?? [] }),
    "file.info": ({ path }) => (path === "src" ? { path, dir: true } : { path, size: 2, binary: false, tooLarge: false, maxOpenMB: 8 }),
    "search.run": () => ({ files: [{ path: "b.txt", count: 1 }], matches: 1 }),
    "search.file": ({ path }) => ({ path, total: 1, matches: [{ line: 1, text: "hi" }] }),
  });
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init();
  await shell.settle();
});

afterEach(async () => {
  try {
    expect(shell.refused).toEqual([]);
  } finally {
    shell.post({ t: "dispose" });
    await shell.settle();
  }
});

const split = () => shell.find("ui-splitter");
const turn = () => split().props.narrow;
const back = () => shell.all("ui-button").find((n) => shell.text(n).startsWith("Back to"));
/** The button back's words, or null while it is not drawn. */
const backText = () => {
  const b = back();
  return b ? shell.text(b) : null;
};
const tree = () => shell.find("ui-tree", (n) => n.props.label !== s.t("searchResults"));

async function narrow(on: boolean): Promise<void> {
  shell.event(split(), "narrow", { narrow: on });
  await shell.settle();
}

/** The shell follows the view's last `navigate`: the address now names what it asked. */
async function followAddress(): Promise<void> {
  const last = shell.messages.filter((m) => (m as { t?: string }).t === "navigate").at(-1) as { path?: string[]; query?: Record<string, string> };
  shell.post({ t: "context", context: { tab: "files", path: last.path ?? [], query: last.query ?? {} } });
  await shell.settle();
}

describe("the Files tab under 40rem", () => {
  it("opens a file on its page with Back to Explorer, and the button shows the list again", async () => {
    expect(turn()).toBe("first");
    await narrow(true);
    expect(back()).toBeUndefined();
    shell.select(tree(), "a.txt");
    await shell.settle();
    expect(turn()).toBe("second");
    await followAddress();
    expect(shell.all("ui-code-editor")).toHaveLength(1);
    expect(backText()).toBe(s.t("backToPane", { pane: s.t("explorer") }));
    shell.event(shell.find("ui-button", (n) => shell.text(n) === backText()), "press", {});
    await shell.settle();
    expect(turn()).toBe("first");
    expect(back()).toBeUndefined();
    // The file stays open behind the list.
    expect(shell.all("ui-code-editor")).toHaveLength(1);
  });

  it("stays on the list to select, or to open a folder", async () => {
    await narrow(true);
    shell.select(tree(), "src");
    await shell.settle();
    shell.event(tree(), "activate", { key: "src" });
    await shell.settle();
    shell.select(tree(), "b.txt", "click", { ctrl: true });
    await shell.settle();
    expect(turn()).toBe("first");
  });

  it("opens a search result on its page, with Back to Search", async () => {
    await narrow(true);
    shell.event(shell.find("ui-tabs", (n) => n.props.label === s.t("sideLabel")), "select", { key: "search" });
    await shell.settle();
    shell.event(shell.find("ui-text-field", (n) => n.props.label === s.t("searchLabel")), "submit", { value: "hi" });
    await shell.settle();
    const results = () => shell.find("ui-tree", (n) => n.props.label === s.t("searchResults"));
    shell.event(results(), "toggle", { key: "b.txt", expanded: true });
    await shell.settle();
    expect(turn()).toBe("first");
    shell.event(results(), "activate", { key: "b.txt\u00001" });
    await shell.settle();
    expect(turn()).toBe("second");
    expect(backText()).toBe(s.t("backToPane", { pane: s.t("search") }));
  });

  it("shows the page for an address that names a file, and the list once its last tab closes", async () => {
    await narrow(true);
    shell.post({ t: "context", context: { tab: "files", path: ["a.txt"], query: {} } });
    await shell.settle();
    expect(turn()).toBe("second");
    shell.post({ t: "view-event", name: "action", data: { action: "tab-close", path: "a.txt" } });
    await shell.settle();
    expect(turn()).toBe("first");
  });

  it("stays on the list when the file shown is renamed from it, and its address follows", async () => {
    shell.handlers["file.rename"] = ({ from, to }) => ({ from, to });
    await narrow(true);
    shell.post({ t: "context", context: { tab: "files", path: ["a.txt"], query: {} } });
    await shell.settle();
    shell.event(shell.find("ui-button", (n) => shell.text(n) === backText()), "press", {});
    await shell.settle();
    shell.post({ t: "view-event", name: "action", data: { action: "rename", path: "a.txt" } });
    await shell.settle();
    const dialog = shell.find("ui-form-dialog", (n) => n.props.title === s.t("renameTitle"));
    shell.event(shell.find("ui-text-field", (n) => n.props.label === s.t("pathLabel")), "input", { value: "d.txt" });
    shell.event(dialog, "submit", null);
    await shell.settle();
    await followAddress();
    expect(shell.messages.filter((m) => (m as { t?: string }).t === "navigate").at(-1)).toMatchObject({ path: ["d.txt"], replace: true });
    expect(turn()).toBe("first");
  });

  it("wide, shows no button back, and keeps the turn for when it narrows again", async () => {
    await narrow(false);
    shell.post({ t: "context", context: { tab: "files", path: ["a.txt"], query: {} } });
    await shell.settle();
    expect([turn(), back()]).toEqual(["second", undefined]);
    await narrow(true);
    expect(back()).toBeDefined();
    await narrow(false);
    expect(back()).toBeUndefined();
  });
});
