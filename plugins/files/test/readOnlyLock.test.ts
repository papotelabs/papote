// A file the editor opens read-only (views/editorEvents.ts, filePane.ts): its tab is locked, the
// header says Read-only, Save is not offered, and the reason is said once in a toast: the file is
// not UTF-8, or a line of it is too long for the editor to hold whole (`readOnlyReason` of the
// editor's `ready`, from `editor.open`), or it is over Files' size setting (the window mode), which
// the header's meta line keeps saying.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { strings } from "../views/strings.ts";
import { FakeShell } from "./fakeShell.ts";
import "./loadTab.ts";

const s = strings("en");
let shell: FakeShell;

async function open(path: string): Promise<void> {
  shell.post({ t: "context", context: { tab: "files", path: [path], query: {} } });
  await shell.settle();
}

const editor = () => shell.find("ui-code-editor");

/** The editor's `ready`, as the shell sends it for a file `editor.open` answered with `more`. */
async function ready(more: Record<string, unknown>): Promise<void> {
  shell.event(editor(), "ready", { version: "v1", size: 2_000_000, lines: 3, eol: "\n", encoding: "utf-8", mode: "buffer", readOnly: false, ...more });
  await shell.settle();
}

const toasts = () => shell.messages.filter((m) => (m as { t?: string }).t === "toast") as { text: string }[];
const tabs = () => shell.find("ui-tabs", (n) => n.props.label === s.t("tabsLabel")).children.map((id) => shell.nodes.get(id)?.props ?? {});
const lockOf = (key: string) => tabs().find((t) => t.key === key)?.lock;
const badge = () => shell.find("ui-page-header", (n) => n.props.icon === undefined).props.badge ?? null;
const meta = () => shell.find("ui-page-header", (n) => n.props.icon === undefined).props.meta ?? null;
const saveShown = () => shell.all("ui-button").some((n) => shell.text(n) === s.t("save"));

beforeEach(async () => {
  shell = new FakeShell({
    "tree.list": ({ path }) => ({ path, entries: [{ name: "min.js", dir: false, size: 2_000_000 }, { name: "b.txt", dir: false, size: 10 }] }),
    "file.info": ({ path }) => {
      if (path === "gone.js") throw new Error("file not found: gone.js");
      return { path, size: 10, binary: false, tooLarge: false, maxOpenMB: 20 };
    },
    "editor.options": () => ({ liveDebounceMs: 300, liveMaxKB: 1024 }),
    "editor.proposals": () => ({ proposals: [] }),
  });
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init();
  await shell.settle();
});

afterEach(async () => {
  shell.post({ t: "dispose" });
  await shell.settle();
});

describe("a file opened read-only", () => {
  it("is locked for a line too long to edit, and says why once, not the encoding's words", async () => {
    await open("min.js");
    expect(saveShown()).toBe(true);
    await ready({ readOnly: true, readOnlyReason: "long-line" });
    expect(lockOf("min.js")).toBe(true);
    expect(badge()).toEqual({ label: s.t("readOnly") });
    expect(saveShown()).toBe(false);
    expect(toasts().map((t) => t.text)).toEqual([s.t("longLine")]);
    expect(s.t("longLine")).toContain("1 MB");
    // The editor says `ready` again (a reload from disk): the lock stays, nothing is said twice.
    await ready({ readOnly: true, readOnlyReason: "long-line" });
    expect(lockOf("min.js")).toBe(true);
    expect(toasts()).toHaveLength(1);
    // Another file is not locked by it.
    await open("b.txt");
    await ready({});
    expect([lockOf("min.js"), lockOf("b.txt")]).toEqual([true, false]);
    expect(badge()).toBeNull();
    expect(saveShown()).toBe(true);
    expect(toasts()).toHaveLength(1);
  });

  it("says the encoding for a file that is not UTF-8, also when it has a long line", async () => {
    await open("min.js");
    await ready({ encoding: "latin-1", readOnly: true, readOnlyReason: "long-line" });
    expect(lockOf("min.js")).toBe(true);
    expect(toasts().map((t) => t.text)).toEqual([s.t("notUtf8", { encoding: "latin-1" })]);
  });

  it("says in the window mode that the file is over the setting, under its path too; and is not locked for a reason it does not know", async () => {
    await open("min.js");
    await ready({ mode: "window", readOnly: true });
    expect(lockOf("min.js")).toBe(true);
    // The size and the limit `file.info` gave, and the setting's name, said once and kept in the header.
    const why = s.t("overLimit", { size: s.size(10), limit: s.megabytes(20) });
    expect(why).toContain("Largest file the editor opens");
    expect(toasts().map((t) => t.text)).toEqual([why]);
    expect(meta()).toBe(why);
    await open("b.txt");
    await ready({ readOnlyReason: "something-new" });
    expect(lockOf("b.txt")).toBe(false);
    expect(toasts()).toHaveLength(1);
    expect(meta()).toBeNull();
  });

  it("never says the size of the file shown before, for one `file.info` did not describe", async () => {
    await open("min.js");
    await ready({ mode: "window", readOnly: true });
    // Gone from disk, its edits kept in the shell's store: the editor shows them, in the window mode.
    await open("gone.js");
    await ready({ mode: "window", readOnly: true });
    expect(meta()).toBe(s.t("overLimitPlain"));
  });
});
