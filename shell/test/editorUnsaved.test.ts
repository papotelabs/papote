// Unsaved buffers kept past a reload (editor/unsaved.ts): written when dirty, put back at the
// document's first load on the next page (dirty, told to the view), loaded at their base and
// rebased when the disk moved on, gone at once when saved, taken back, closed or never to be kept,
// bounded in size, count and age. Each "page" is a fresh load of the modules, as a reload is; the
// backend is the one they share (a map standing for IndexedDB).

import { afterEach, describe, expect, it, vi } from "vitest";
import type { BufferBackend, KeptBuffer } from "../src/editor/unsaved";

vi.mock("../src/state/serverStorage", () => ({ serverKeyPrefix: (name: string) => `papote.${name}.` }));

class MemoryBackend implements BufferBackend {
  readonly items = new Map<string, KeptBuffer>();
  refuse = false;
  /** `get` never answers (a storage that hangs). */
  hang = false;
  get(key: string): Promise<unknown> {
    if (this.hang) return new Promise(() => undefined);
    return this.refuse ? Promise.reject(new Error("refused")) : Promise.resolve(this.items.get(key));
  }
  put(record: KeptBuffer) {
    if (this.refuse) return Promise.reject(new Error("refused"));
    this.items.set(record.key, { ...record });
    return Promise.resolve();
  }
  delete(key: string) { this.items.delete(key); return Promise.resolve(); }
  list() { return Promise.resolve([...this.items.values()].map((r) => ({ key: r.key, at: r.at }))); }
}

/** The file on disk, as the fake backend's `open` answers it. */
const disk = { version: "v1", text: "one\ntwo\n" };
const calls: string[] = [];
function call(handler: string, args: Record<string, unknown>): Promise<unknown> {
  calls.push(handler);
  if (handler.endsWith(".open")) {
    return Promise.resolve({ version: disk.version, size: disk.text.length, lines: disk.text.split("\n").length, eol: "\n", encoding: "utf-8", mode: "buffer", text: disk.text });
  }
  if (handler.endsWith(".changes")) return Promise.resolve({ version: disk.version, reload: true });
  if (handler.endsWith(".save")) return Promise.resolve({ version: `${String(args.base)}+` });
  return Promise.reject(new Error(`no handler ${handler}`));
}

let clock = 1_000;
let backend = new MemoryBackend();

/** A fresh load of the modules (a reload), on the shared backend. */
async function page() {
  vi.resetModules();
  const session = await import("../src/editor/session");
  const unsaved = await import("../src/editor/unsaved");
  const sync = await import("../src/editor/sync");
  const kept = await import("../src/state/kept");
  unsaved.setBufferBackend(backend, () => clock);
  /** Opens `id` and waits for its load; `emit` hears its events from the start. */
  const open = async (id = "a", path = "a.ts", emit?: (name: string, payload: unknown) => void) => {
    const doc = session.openDocument(session.docKey("w", "files", id), path, "files.editor", call);
    if (emit) doc.emit = emit;
    await vi.waitFor(() => { expect(doc.info.phase.kind).toBe("ready"); });
    return doc;
  };
  return { session, unsaved, sync, kept, open };
}

/** A kept buffer under stored key `key`. */
const record = (key: string, text = "kept"): KeptBuffer => ({ key, path: "a.ts", source: "files.editor", version: "v1", base: "one\ntwo\n", text, at: clock });

const KEY = "papote.editor-unsaved.w\u0000files\u0000a";

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
  Object.assign(disk, { version: "v1", text: "one\ntwo\n" });
  calls.length = 0;
  backend = new MemoryBackend();
  clock = 1_000;
});

describe("a dirty buffer", () => {
  it("is written a second after its last change, with its base and version", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const { open, unsaved } = await page();
    const doc = await open();
    doc.apply({ changes: { from: 0, to: 3, insert: "ONE" } });
    await vi.advanceTimersByTimeAsync(unsaved.UNSAVED_WRITE_MS - 10);
    expect(backend.items.size).toBe(0);
    await vi.advanceTimersByTimeAsync(20);
    expect(backend.items.get(KEY)).toMatchObject({ path: "a.ts", source: "files.editor", version: "v1", base: "one\ntwo\n", text: "ONE\ntwo\n" });
  });

  it("comes back dirty at the next page's first load, and the view is told so", async () => {
    const first = await page();
    const doc = await first.open();
    doc.apply({ changes: { from: 0, to: 0, insert: "// " } });
    first.unsaved.flushUnsaved();
    await vi.waitFor(() => { expect(backend.items.has(KEY)).toBe(true); });

    const second = await page();
    const heard: [string, unknown][] = [];
    const again = await second.open("a", "a.ts", (name, payload) => { heard.push([name, payload]); });
    expect(again.state?.doc.toString()).toBe("// one\ntwo\n");
    expect(again.info.dirty).toBe(true);
    expect(again.base).toBe("v1");
    expect(heard.map(([name]) => name)).toEqual(["ready", "dirty"]);
    expect(heard[1]?.[1]).toMatchObject({ dirty: true });
    // Saved, it is gone at once.
    await second.sync.saveSynced(again);
    expect(again.info.dirty).toBe(false);
    expect(backend.items.has(KEY)).toBe(false);
  });

  it("is loaded at its base and rebased when the disk changed meanwhile: the view hears a conflict, nothing is overwritten", async () => {
    const first = await page();
    const doc = await first.open();
    doc.apply({ changes: { from: 0, to: 0, insert: "mine " } });
    first.unsaved.flushUnsaved();
    await vi.waitFor(() => { expect(backend.items.has(KEY)).toBe(true); });

    Object.assign(disk, { version: "v2", text: "theirs\n" });
    const second = await page();
    const heard: [string, unknown][] = [];
    const again = await second.open("a", "a.ts", (name, payload) => { heard.push([name, payload]); });
    expect(again.state?.doc.toString()).toBe("mine one\ntwo\n");
    expect(again.base).toBe("v1");
    await vi.waitFor(() => { expect(heard.some(([name]) => name === "conflict")).toBe(true); });
    expect(heard.find(([name]) => name === "conflict")?.[1]).toEqual({ theirs: "v2" });
    expect(calls).not.toContain("files.editor.save");
  });

  it("is dropped at once when taken back to the disk's text or closed", async () => {
    const { open, unsaved, session } = await page();
    const doc = await open();
    doc.apply({ changes: { from: 0, to: 0, insert: "x" } });
    unsaved.flushUnsaved();
    await vi.waitFor(() => { expect(backend.items.has(KEY)).toBe(true); });
    doc.apply({ changes: { from: 0, to: 1, insert: "" } });
    expect(backend.items.has(KEY)).toBe(false);

    doc.apply({ changes: { from: 0, to: 0, insert: "y" } });
    unsaved.flushUnsaved();
    await vi.waitFor(() => { expect(backend.items.has(KEY)).toBe(true); });
    session.closeDocument(doc.key);
    expect(backend.items.has(KEY)).toBe(false);
  });

  it("is not put back, and goes, when it was kept for another path", async () => {
    backend.items.set(KEY, { key: KEY, path: "other.ts", source: "files.editor", version: "v1", base: "one\ntwo\n", text: "changed", at: clock });
    const { open } = await page();
    const doc = await open();
    expect(doc.info.dirty).toBe(false);
    await vi.waitFor(() => { expect(backend.items.has(KEY)).toBe(false); });
  });
});

describe("what is never kept", () => {
  it("keeps nothing of a document a conversation's card shows, and drops what was kept", async () => {
    backend.items.set(KEY, { key: KEY, path: "a.ts", source: "files.editor", version: "v1", base: "one\ntwo\n", text: "kept", at: clock });
    const { session, unsaved } = await page();
    const doc = session.openDocument(session.docKey("w", "files", "a"), "a.ts", "files.editor", call);
    unsaved.neverKeep(doc);
    await vi.waitFor(() => { expect(doc.info.phase.kind).toBe("ready"); });
    expect(doc.info.dirty).toBe(false);
    expect(backend.items.has(KEY)).toBe(false);
    doc.apply({ changes: { from: 0, to: 0, insert: "x" } });
    unsaved.flushUnsaved();
    expect(backend.items.size).toBe(0);
  });

  it("keeps nothing over the size bound, and forgets the smaller one kept before", async () => {
    const { open, unsaved } = await page();
    const doc = await open();
    doc.apply({ changes: { from: 0, to: 0, insert: "x" } });
    unsaved.flushUnsaved();
    await vi.waitFor(() => { expect(backend.items.has(KEY)).toBe(true); });
    doc.apply({ changes: { from: 0, to: 0, insert: "y".repeat(unsaved.UNSAVED_MAX_CHARS) } });
    unsaved.flushUnsaved();
    await vi.waitFor(() => { expect(backend.items.has(KEY)).toBe(false); });
  });

  it("keeps at most the bound over all documents, the least recently written and the too old going first", async () => {
    const { open, unsaved, session } = await page();
    backend.items.set("papote.editor-unsaved.old", { key: "papote.editor-unsaved.old", path: "o", source: "s", version: "v", base: "", text: "x", at: clock - unsaved.UNSAVED_MAX_AGE_MS - 1 });
    clock += 1;
    for (let i = 0; i <= unsaved.UNSAVED_MAX_DOCS; i += 1) {
      clock += 1;
      const doc = await open(String(i), `${i}.ts`);
      doc.apply({ changes: { from: 0, to: 0, insert: "x" } });
      unsaved.flushUnsaved();
      await vi.waitFor(() => { expect(backend.items.has(`papote.editor-unsaved.${session.docKey("w", "files", String(i))}`)).toBe(true); });
    }
    await vi.waitFor(() => { expect(backend.items.size).toBe(unsaved.UNSAVED_MAX_DOCS); });
    expect(backend.items.has("papote.editor-unsaved.old")).toBe(false);
    expect(backend.items.has(`papote.editor-unsaved.${session.docKey("w", "files", "0")}`)).toBe(false);
  });

  it("never throws when the backend refuses: the document loads from disk", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => undefined);
    backend.refuse = true;
    const { open, unsaved } = await page();
    const doc = await open();
    expect(doc.state?.doc.toString()).toBe("one\ntwo\n");
    doc.apply({ changes: { from: 0, to: 0, insert: "x" } });
    unsaved.flushUnsaved();
    await vi.waitFor(() => { expect(warn).toHaveBeenCalled(); });
  });
});

describe("a storage that never answers", () => {
  it("opens the file from disk after the bound, leaves the kept buffer, and keeps the person's own edits over it", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    vi.spyOn(console, "warn").mockImplementation(() => undefined);
    backend.items.set(KEY, record(KEY));
    backend.hang = true;
    const { session, unsaved } = await page();
    const doc = session.openDocument(session.docKey("w", "files", "a"), "a.ts", "files.editor", call);
    await vi.advanceTimersByTimeAsync(unsaved.UNSAVED_READ_MS - 10);
    expect(doc.info.phase.kind).toBe("loading");
    await vi.advanceTimersByTimeAsync(20);
    expect(doc.info.phase.kind).toBe("ready");
    expect(doc.state?.doc.toString()).toBe("one\ntwo\n");
    expect(doc.info.dirty).toBe(false);
    // Slow is not gone: the kept buffer stays, a clean document deletes nothing.
    expect(backend.items.get(KEY)?.text).toBe("kept");
    doc.apply({ changes: { from: 0, to: 0, insert: "new " } });
    await vi.advanceTimersByTimeAsync(unsaved.UNSAVED_WRITE_MS);
    expect(backend.items.get(KEY)?.text).toBe("new one\ntwo\n");
  });
});

describe("a workspace gone", () => {
  const other = "papote.@host:1/editor-unsaved.gone\u0000files\u0000a";
  const keyOf = (workspace: string) => `papote.editor-unsaved.${workspace}\u0000files\u0000a`;
  const seed = () => { for (const k of [keyOf("gone"), keyOf("w"), other]) backend.items.set(k, record(k)); };

  it("takes this server's buffers of a deleted workspace with its kept state, not another's", async () => {
    seed();
    const { kept } = await page();
    kept.forgetKeptWorkspace("gone");
    await vi.waitFor(() => { expect(backend.items.has(keyOf("gone"))).toBe(false); });
    expect(backend.items.has(keyOf("w"))).toBe(true);
    expect(backend.items.has(other)).toBe(true);
  });

  it("takes those of the workspaces a list no longer holds", async () => {
    seed();
    const { kept } = await page();
    kept.pruneKeptWorkspaces((slug) => slug === "w");
    await vi.waitFor(() => { expect(backend.items.has(keyOf("gone"))).toBe(false); });
    expect([...backend.items.keys()].sort()).toEqual([other, keyOf("w")].sort());
  });

  it("drops a write still waiting for a gone workspace, and never throws when the storage refuses", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const warn = vi.spyOn(console, "warn").mockImplementation(() => undefined);
    const { open, kept, unsaved } = await page();
    const doc = await open();
    doc.apply({ changes: { from: 0, to: 0, insert: "x" } });
    kept.forgetKeptWorkspace("w");
    await vi.advanceTimersByTimeAsync(unsaved.UNSAVED_WRITE_MS * 2);
    expect(backend.items.size).toBe(0);
    backend.list = () => Promise.reject(new Error("refused"));
    await unsaved.pruneUnsaved(() => false);
    expect(warn).toHaveBeenCalled();
  });
});

describe("readKept", () => {
  it("takes a well-formed record of its key, nothing else", async () => {
    const { unsaved } = await page();
    const good = { key: "k", path: "p", source: "s", version: "v", base: "b", text: "t", at: 1 };
    expect(unsaved.readKept(good, "k")).toEqual(good);
    expect(unsaved.readKept(good, "other")).toBeNull();
    expect(unsaved.readKept({ ...good, at: Number.NaN }, "k")).toBeNull();
    expect(unsaved.readKept({ ...good, text: 3 }, "k")).toBeNull();
    expect(unsaved.readKept({ ...good, base: "x".repeat(unsaved.UNSAVED_MAX_CHARS + 1) }, "k")).toBeNull();
    expect(unsaved.readKept("nope", "k")).toBeNull();
  });
});
