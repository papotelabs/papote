// A text a reply was sent in the tab view (views/tab.ts, sent.ts), run against a stand-in shell
// (fakeShell.ts): the address `?sent=<fingerprint>` opens a read-only tab of its own, shown as Text
// or Rendered from the backend's `sent.*`, with nothing of a file (no path to copy, no save, no
// look at the disk); a reply without a kept text says so; the tab is picked and closed as a file's.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { strings } from "../views/strings.ts";
import { FakeShell } from "./fakeShell.ts";
import "./loadTab.ts";
import type { Node } from "@papote/plugin-common/testing";

const s = strings("en");

/** A file's text, the whole instruction set, a reply made before texts were kept, and a text Files dropped. */
const [FILE, WHOLE, OLD, LOST] = ["a", "b", "c", "d"].map((c) => c.repeat(40)) as [string, string, string, string];
const TEXT = "# Rules\n\nAnswer plainly.\n";
const AT = Date.UTC(2026, 11, 20, 12);
const DAY = s.date(AT);
/** The files of the workspace: one is named as a text's document once was. */
const FILES = ["README.md", `sent:${FILE}`];

const listings: Record<string, unknown> = {
  "": { path: "", entries: [{ name: "README.md", dir: false, size: 10 }] },
};

let shell: FakeShell;
let states: Record<string, unknown>;

async function start(): Promise<void> {
  states = { [FILE]: { state: "kept", size: TEXT.length }, [WHOLE]: { state: "kept", size: TEXT.length }, [OLD]: { state: "not-stored" } };
  shell = new FakeShell({
    "tree.list": ({ path }) => listings[String(path)] ?? Promise.reject(new Error("no such folder")),
    "editor.options": () => ({}),
    "editor.dirty": () => null,
    // Only a file of the workspace: a call naming a text sent would fail the test's view.
    "file.info": ({ path }) => (FILES.includes(String(path)) ? { path, size: 10, binary: false, maxOpenMB: 8 } : Promise.reject(new Error(`${String(path)} is not in the workspace folder`))),
    "editor.open": ({ path }) => (path === "README.md" ? { version: "v1", size: 10, lines: 2, eol: "\n", encoding: "utf-8", mode: "buffer", text: "# Readme\n" } : Promise.reject(new Error("no such file"))),
    "sent.info": ({ fingerprint }) => states[String(fingerprint)] ?? { state: "unknown" },
    "sent.open": ({ path }) => (states[String(path)] ? { version: "v1", size: TEXT.length, lines: 4, eol: "\n", encoding: "utf-8", mode: "buffer", readOnly: true, text: TEXT } : Promise.reject(new Error("this text is not kept in Files"))),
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

const openFile = (fingerprint = FILE) => open([], { sent: fingerprint, name: ".papote/instructions.md", at: String(AT) });

const editor = () => shell.find("ui-code-editor");
const has = (tag: string) => shell.all(tag).length > 0;
const header = () => shell.find("ui-page-header", (n) => n.props.icon === undefined);
const toolbar = () => shell.find("ui-page-toolbar", (n) => header().children.includes(n.id));
const strip = () => shell.find("ui-tabs", (n) => n.props.label === s.t("tabsLabel"));
const tabs = () => strip().children.map((id) => shell.nodes.get(id) as Node);
const tabOf = (key: string) => tabs().find((t) => t.props.key === key) as Node;
const key = (fingerprint: string) => `/sent/${fingerprint}.md`;
const says = (words: string) => shell.all("ui-text").some((n) => shell.text(n) === words);

function sent<T>(t: string): T[] {
  return shell.messages.filter((m) => (m as { t?: string }).t === t) as T[];
}
/** The editor nodes the view sent `doc.close` to, in order. */
const closedDocs = () => sent<{ name: string; node: string }>("command").filter((c) => c.name === "doc.close").map((c) => c.node);
const navigations = () => sent<{ path?: string[]; query?: Record<string, string>; replace?: boolean }>("navigate").map(({ path, query, replace }) => ({ path, query, replace }));
/** The handlers called with something naming `fingerprint` or its key. */
const callsNaming = (fingerprint: string) => shell.calls.filter((c) => JSON.stringify(c.args).includes(fingerprint)).map((c) => c.handler);

async function pick(mode: "text" | "rendered"): Promise<void> {
  shell.event(shell.find("ui-segmented"), "change", { value: mode });
  await shell.settle();
}

beforeEach(start);

afterEach(async () => {
  try {
    // Nothing the view sent was refused, and it reported no error of its own.
    expect(sent("error")).toEqual([]);
    expect(shell.refused).toEqual([]);
  } finally {
    shell.post({ t: "dispose" });
    await shell.settle();
  }
});

describe("a text a reply was sent, in the Files tab", () => {
  it("opens as its exact text in a read-only editor fed by the backend's `sent` source", async () => {
    await openFile();
    expect(editor().props).toEqual({ doc: key(FILE), path: FILE, source: "sent", language: "markdown", readOnly: true });
    expect(header().props).toMatchObject({ title: `.papote/instructions.md · sent ${DAY}`, badge: { label: s.t("readOnly") } });
    expect(shell.find("ui-segmented").props).toMatchObject({ value: "text" });
    // The address is the document: nothing is dropped from it.
    expect(navigations()).toEqual([]);
  });

  it("has a tab of its own: its name and day, a lock, a ✕, and no file menu", async () => {
    await openFile();
    expect(tabs().map((t) => t.props.key)).toEqual([key(FILE)]);
    expect(tabOf(key(FILE)).props).toEqual({ key: key(FILE), label: `instructions.md · sent ${DAY}`, icon: "file-text", dot: false, lock: true, closable: true, current: true });
  });

  it("has nothing of a file: no path to copy, no Save, no Refresh, and no call about a path or the disk", async () => {
    await openFile();
    shell.event(editor(), "ready", { version: "v1", mode: "buffer", lines: 4, eol: "\n", encoding: "utf-8" });
    await shell.settle();
    expect(toolbar().props.items).toEqual([]);
    expect([has("ui-copy-button"), [...shell.walk(toolbar().id)].some((n) => n.tag === "ui-button")]).toEqual([false, false]);
    expect(header().props.badge).toEqual({ label: s.t("readOnly") });
    expect(callsNaming(FILE)).toEqual(["sent.info"]);
    expect(shell.calls.map((c) => c.handler).filter((h) => h.startsWith("editor.") && h !== "editor.options")).toEqual([]);
  });

  it("hears Ctrl S and saves nothing", async () => {
    await openFile();
    expect(editor().events).toContain("save");
    shell.event(editor(), "save", { rev: 0 });
    await shell.settle();
    expect(sent<{ name: string }>("command").filter((c) => c.name === "save.run")).toEqual([]);
  });

  it("is shown Rendered from the same text, without a path for its links, and back as Text", async () => {
    await openFile();
    const first = editor().id;
    await pick("rendered");
    expect(shell.find("ui-markdown").props).toEqual({ text: TEXT });
    expect(has("ui-code-editor")).toBe(false);
    expect(shell.calls.filter((c) => c.handler === "sent.open").map((c) => c.args)).toEqual([{ path: FILE }]);
    expect(sent<{ name: string; node: string }>("command").filter((c) => c.name === "doc.close").map((c) => c.node)).toEqual([first]);
    expect(header().props.badge).toEqual({ label: s.t("readOnly") });
    await pick("text");
    expect([has("ui-markdown"), editor().props.doc]).toEqual([false, key(FILE)]);
  });

  it("names the whole instruction set when the address gives no file", async () => {
    await open([], { sent: WHOLE });
    expect(header().props.title).toBe(s.t("sentWhole"));
    expect(tabOf(key(WHOLE)).props.label).toBe(s.t("sentWhole"));
    expect(editor().props.path).toBe(WHOLE);
  });

  it("says that Papote kept no text for an older reply, in a tab that closes", async () => {
    await openFile(OLD);
    expect(says(s.t("sentNotStored"))).toBe(true);
    expect([has("ui-code-editor"), has("ui-segmented"), has("ui-markdown")]).toEqual([false, false, false]);
    expect(header().props.title).toBe(`.papote/instructions.md · sent ${DAY}`);
    shell.event(strip(), "close", { key: key(OLD) });
    await shell.settle();
    expect(shell.all("ui-tabs").some((n) => n.props.label === s.t("tabsLabel"))).toBe(false);
    expect(navigations().at(-1)).toEqual({ path: [], query: {}, replace: true });
  });

  it("says when Files no longer has the text, and shows it once the shell hands it again", async () => {
    await openFile(LOST);
    expect(says(s.t("sentUnknown"))).toBe(true);
    expect(has("ui-code-editor")).toBe(false);
    states[LOST] = { state: "kept", size: TEXT.length };
    await openFile(LOST);
    expect([says(s.t("sentUnknown")), editor().props.path]).toEqual([false, LOST]);
  });

  it("keeps its address when its tab is picked again, and a file's tab keeps its own", async () => {
    await open(["README.md"]);
    await openFile();
    expect(tabs().map((t) => [t.props.key, t.props.current, t.props.menu])).toEqual([["README.md", false, "files.editor-tab"], [key(FILE), true, undefined]]);
    shell.event(strip(), "select", { key: "README.md" });
    await shell.settle();
    expect(navigations().at(-1)).toEqual({ path: ["README.md"], query: {}, replace: false });
    expect(header().props).toMatchObject({ title: "README.md" });
    expect(has("ui-copy-button")).toBe(true);
    shell.event(strip(), "select", { key: key(FILE) });
    await shell.settle();
    expect(navigations().at(-1)).toEqual({ path: [], query: { sent: FILE, name: ".papote/instructions.md", at: String(AT) }, replace: false });
    expect(editor().props.doc).toBe(key(FILE));
    // Closing it goes back to the file, whose address has no trace of it.
    shell.event(strip(), "close", { key: key(FILE) });
    await shell.settle();
    expect(tabs().map((t) => t.props.key)).toEqual(["README.md"]);
    expect(navigations().at(-1)).toEqual({ path: ["README.md"], query: {}, replace: true });
  });

  it("stays shown, in the address too, when a command's hint comes to the tab", async () => {
    await openFile();
    await open([], { do: "search-files" });
    expect(navigations().at(-1)).toEqual({ path: [], query: { sent: FILE, name: ".papote/instructions.md", at: String(AT) }, replace: true });
    expect(editor().props.doc).toBe(key(FILE));
  });

  it("is another document than a file named as its fingerprint, whose unsaved edits stay when the text is left", async () => {
    // Such a name is a file's on Linux and macOS; the shell keeps a view's documents by their `doc`.
    const twin = `sent:${FILE}`;
    await open([twin]);
    const file = editor();
    expect(file.props.doc).toBe(twin);
    shell.event(file, "dirty", { dirty: true });
    await shell.settle();
    await openFile();
    const text = editor();
    expect([text.props.doc, text.props.source, text.id === file.id]).toEqual([key(FILE), "sent", false]);
    // Back to the file: only the text's document is closed, and the file's editor names its own again.
    shell.event(strip(), "select", { key: twin });
    await shell.settle();
    expect(closedDocs()).toEqual([text.id]);
    expect([editor().props.doc, editor().props.source, tabOf(twin).props.dot]).toEqual([twin, "editor", true]);
  });

  it("takes the name and the day a later address gives the same text, in its header and its tab, keeping its editor", async () => {
    await openFile();
    const first = editor().id;
    const later = AT + 3 * 86_400_000;
    await open([], { sent: FILE, name: "docs/rules.md", at: String(later) });
    expect(header().props.title).toBe(`docs/rules.md · sent ${s.date(later)}`);
    expect(tabOf(key(FILE)).props.label).toBe(`rules.md · sent ${s.date(later)}`);
    // The same editor, on the same document: its cursor and scroll are the shell's, untouched.
    expect([editor().id, closedDocs(), tabs().length]).toEqual([first, [], 1]);
    // The whole instruction set with that text, and no day: the header follows again.
    await open([], { sent: FILE });
    expect([header().props.title, tabOf(key(FILE)).props.label, editor().id]).toEqual([s.t("sentWhole"), s.t("sentWhole"), first]);
    expect(navigations()).toEqual([]);
  });

  it("is read in parts when Rendered, to its last line", async () => {
    const lines = ["# Rules", "", "Answer plainly.", "", "The end."];
    shell.handlers["sent.open"] = () => ({ version: "v2", size: 900_000, lines: lines.length, eol: "\n", encoding: "utf-8", mode: "buffer", readOnly: true });
    // Two lines a part at most, as the backend stops a part at 1 MiB.
    shell.handlers["sent.read"] = ({ version, from, to }) => {
      const last = Math.min(Number(to), Number(from) + 1);
      return { version, from, to: last, text: lines.slice(Number(from) - 1, last).join("\n") };
    };
    await openFile();
    await pick("rendered");
    expect(shell.find("ui-markdown").props.text).toBe(lines.join("\n"));
    expect(shell.calls.filter((c) => c.handler === "sent.read").map((c) => c.args)).toEqual([1, 3, 5].map((from) => ({ path: FILE, version: "v2", from, to: 5 })));
  });

  it("says so when the backend answers something else about it, naming it by its title", async () => {
    states[FILE] = { state: "kept" };
    await openFile();
    expect(has("ui-code-editor")).toBe(false);
    const failed = shell.all("ui-text").map((n) => shell.text(n)).find((words) => words.startsWith("Could not open"));
    expect(failed).toContain(`.papote/instructions.md · sent ${DAY}`);
    expect(failed).not.toContain("/sent/");
  });

  it("keeps the place of its editor, walks the history from it, and says a failure to load it", async () => {
    await openFile();
    shell.event(editor(), "ready", { version: "v1", mode: "buffer", lines: 4, eol: "\n", encoding: "utf-8" });
    shell.event(editor(), "scroll", { first: 3, last: 4, top: 0 });
    shell.event(editor(), "selection", { anchor: { line: 3, col: 0 }, head: { line: 3, col: 2 }, lines: 1, chars: 2 });
    shell.event(editor(), "history", { direction: "back" });
    shell.event(editor(), "error", { code: "unavailable", message: "this text is not kept in Files" });
    await shell.settle();
    const toasts = sent<{ text: string }>("toast").map((t) => t.text);
    expect(toasts).toEqual([s.t("openFailed", { path: `instructions.md · sent ${DAY}`, reason: "this text is not kept in Files" })]);
    // Left for a file and picked again: its new editor goes back to the line it was at.
    await open(["README.md"]);
    shell.event(strip(), "select", { key: key(FILE) });
    await shell.settle();
    shell.event(editor(), "ready", { version: "v1", mode: "buffer", lines: 4, eol: "\n", encoding: "utf-8" });
    await shell.settle();
    const reveals = sent<{ name: string; node: string; args: { line?: number } }>("command").filter((c) => c.name === "reveal" && c.node === editor().id);
    expect(reveals.map((c) => c.args.line)).toEqual([3]);
  });

  it("opens at a line the address rings, keeping itself in the address", async () => {
    await open([], { sent: FILE, name: "rules.md", line: "3" });
    expect(navigations()).toEqual([{ path: [], query: { sent: FILE, name: "rules.md" }, replace: true }]);
    expect(sent<{ name: string; args: unknown }>("command").filter((c) => c.name === "reveal").map((c) => c.args)).toEqual([{ line: 3, to: 3, ring: true }]);
  });
});
