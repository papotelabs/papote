// A view's `unsavedDocuments()` as the shell answers it (editor/unsavedList.ts, the `unsaved-docs`
// message): the store's dirty documents and the kept buffers not loaded in this page, of the
// asking view's own workspace and plugin on this server only, never a card's, within the read
// bound when the storage does not answer.

import { afterEach, describe, expect, it, vi } from "vitest";
import type { BufferBackend, KeptBuffer } from "../src/editor/unsaved";

vi.mock("../src/state/serverStorage", () => ({ serverKeyPrefix: (name: string) => `papote.${name}.` }));

class MemoryBackend implements BufferBackend {
  readonly items = new Map<string, KeptBuffer>();
  hang = false;
  get(key: string): Promise<unknown> { return Promise.resolve(this.items.get(key)); }
  put(record: KeptBuffer) { this.items.set(record.key, { ...record }); return Promise.resolve(); }
  delete(key: string) { this.items.delete(key); return Promise.resolve(); }
  list(): Promise<{ key: string; at: number; path?: string }[]> {
    if (this.hang) return new Promise(() => undefined);
    return Promise.resolve([...this.items.values()].map((r) => ({ key: r.key, at: r.at, path: r.path })));
  }
}

const TEXT = "one\n";
function call(handler: string, args: Record<string, unknown>): Promise<unknown> {
  if (handler.endsWith(".open")) return Promise.resolve({ version: "v1", size: TEXT.length, lines: 2, eol: "\n", encoding: "utf-8", mode: "buffer", text: TEXT });
  if (handler.endsWith(".save")) return Promise.resolve({ version: `${String(args.base)}+` });
  return Promise.reject(new Error(`no handler ${handler}`));
}

let backend = new MemoryBackend();
const NOW = 10_000_000_000;

async function page() {
  vi.resetModules();
  const session = await import("../src/editor/session");
  const unsaved = await import("../src/editor/unsaved");
  const list = await import("../src/editor/unsavedList");
  const sync = await import("../src/editor/sync");
  unsaved.setBufferBackend(backend, () => NOW);
  const open = async (workspace: string, plugin: string, id: string) => {
    const doc = session.openDocument(session.docKey(workspace, plugin, id), id, "files.editor", call);
    await vi.waitFor(() => { expect(doc.info.phase.kind).toBe("ready"); });
    return doc;
  };
  const ask = (slot = "shell.tab", workspace = "w", plugin = "files") => list.unsavedDocumentsOf({ workspace, plugin, slot }, () => NOW);
  return { session, unsaved, list, sync, open, ask };
}

const stored = (key: string, at = NOW): KeptBuffer => ({ key, path: key.split("\u0000").at(-1) ?? "", source: "files.editor", version: "v1", base: TEXT, text: "kept", at });
const keyOf = (workspace: string, plugin: string, doc: string, server = "papote.") => `${server}editor-unsaved.${workspace}\u0000${plugin}\u0000${doc}`;

afterEach(() => {
  vi.useRealTimers();
  backend = new MemoryBackend();
});

describe("unsavedDocumentsOf", () => {
  it("lists the view's own dirty documents in memory, not a clean one nor another plugin's or workspace's", async () => {
    const { open, ask, session, list } = await page();
    const dirty = await open("w", "files", "a.ts");
    dirty.apply({ changes: { from: 0, to: 0, insert: "x" } });
    await open("w", "files", "clean.ts");
    for (const [w, p] of [["w", "git"], ["w2", "files"]] as const) (await open(w, p, "a.ts")).apply({ changes: { from: 0, to: 0, insert: "y" } });
    expect(await ask()).toEqual([{ doc: "a.ts", path: "a.ts", loaded: true }]);
    expect(list.docKeyPrefix("w", "files")).toBe(session.docKey("w", "files", ""));
  });

  it("lists a kept buffer not loaded yet, not another server's, another workspace's or a too old one", async () => {
    backend.items.set(keyOf("w", "files", "k.ts"), stored(keyOf("w", "files", "k.ts")));
    backend.items.set(keyOf("w", "files", "o.ts"), stored(keyOf("w", "files", "o.ts"), 1));
    backend.items.set(keyOf("w2", "files", "k.ts"), stored(keyOf("w2", "files", "k.ts")));
    backend.items.set(keyOf("w", "git", "k.ts"), stored(keyOf("w", "git", "k.ts")));
    backend.items.set(keyOf("w", "files", "r.ts", "papote.@host/"), stored(keyOf("w", "files", "r.ts", "papote.@host/")));
    const { ask } = await page();
    expect(await ask()).toEqual([{ doc: "k.ts", path: "k.ts", loaded: false }]);
  });

  it("does not list one saved, taken back or closed, nor a kept buffer whose document is loaded clean", async () => {
    const { open, ask, session, sync, unsaved } = await page();
    const saved = await open("w", "files", "s.ts");
    saved.apply({ changes: { from: 0, to: 0, insert: "x" } });
    const back = await open("w", "files", "b.ts");
    back.apply({ changes: { from: 0, to: 0, insert: "x" } });
    const closed = await open("w", "files", "c.ts");
    closed.apply({ changes: { from: 0, to: 0, insert: "x" } });
    unsaved.flushUnsaved();
    await vi.waitFor(() => { expect(backend.items.size).toBe(3); });
    await sync.saveSynced(saved);
    back.apply({ changes: { from: 0, to: 1, insert: "" } });
    session.closeDocument(closed.key);
    await vi.waitFor(() => { expect(backend.items.size).toBe(0); });
    // A loaded, clean document with a buffer kept (not put in: the storage was late, say).
    await open("w", "files", "l.ts");
    backend.items.set(keyOf("w", "files", "l.ts"), stored(keyOf("w", "files", "l.ts")));
    expect(await ask()).toEqual([]);
  });

  it("answers with the documents in memory when the storage does not answer within the bound", async () => {
    const { open, ask, list } = await page();
    const dirty = await open("w", "files", "a.ts");
    dirty.apply({ changes: { from: 0, to: 0, insert: "x" } });
    backend.hang = true;
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const asked = ask();
    await vi.advanceTimersByTimeAsync(list.UNSAVED_READ_MS);
    await expect(asked).resolves.toEqual([{ doc: "a.ts", path: "a.ts", loaded: true }]);
  });

  it("gives a view in a conversation's card, or with no workspace, nothing", async () => {
    backend.items.set(keyOf("w", "files", "k.ts"), stored(keyOf("w", "files", "k.ts")));
    const { open, ask } = await page();
    (await open("w", "files", "a.ts")).apply({ changes: { from: 0, to: 0, insert: "x" } });
    expect(await ask("conversation.card")).toEqual([]);
    expect(await ask("shell.tab", "")).toEqual([]);
  });
});

describe("forgetUnsavedOf", () => {
  const forget = (list: typeof import("../src/editor/unsavedList"), doc: unknown, slot = "shell.tab", workspace = "w", plugin = "files") =>
    list.answerUnsavedAsk({ t: "unsaved-forget", doc }, { workspace, plugin, slot });

  it("drops a loaded dirty document and a kept-only one, and they are no longer listed", async () => {
    backend.items.set(keyOf("w", "files", "k.ts"), stored(keyOf("w", "files", "k.ts")));
    const { open, ask, list, session, unsaved } = await page();
    const dirty = await open("w", "files", "a.ts");
    session.documentLeft(dirty.key);
    dirty.apply({ changes: { from: 0, to: 0, insert: "x" } });
    unsaved.flushUnsaved();
    await vi.waitFor(() => { expect(backend.items.has(keyOf("w", "files", "a.ts"))).toBe(true); });
    await expect(forget(list, "a.ts")).resolves.toBeNull();
    await expect(forget(list, "k.ts")).resolves.toBeNull();
    expect(session.findDocument(dirty.key)).toBeUndefined();
    expect(backend.items.size).toBe(0);
    expect(await ask()).toEqual([]);
  });

  it("leaves another plugin's, workspace's or server's document of the same id", async () => {
    for (const key of [keyOf("w", "git", "k.ts"), keyOf("w2", "files", "k.ts"), keyOf("w", "files", "k.ts", "papote.@host/")]) backend.items.set(key, stored(key));
    const { list, open, session } = await page();
    const other = await open("w", "git", "k.ts");
    other.apply({ changes: { from: 0, to: 0, insert: "y" } });
    await forget(list, "k.ts");
    expect(backend.items.size).toBe(3);
    expect(session.findDocument(other.key)).toBe(other);
  });

  it("drops nothing for a card, a missing workspace or a bad id, and refuses a shown document", async () => {
    backend.items.set(keyOf("w", "files", "k.ts"), stored(keyOf("w", "files", "k.ts")));
    const { list, open, session } = await page();
    await expect(forget(list, "k.ts", "conversation.card")).rejects.toMatchObject({ code: "refused" });
    await expect(forget(list, "k.ts", "shell.tab", "")).rejects.toMatchObject({ code: "refused" });
    await expect(forget(list, "")).rejects.toMatchObject({ code: "refused" });
    await expect(forget(list, 4)).rejects.toMatchObject({ code: "refused" });
    expect(backend.items.size).toBe(1);
    const shown = await open("w", "files", "s.ts");
    shown.emit = () => undefined;
    await expect(forget(list, "s.ts")).rejects.toMatchObject({ code: "shown" });
    expect(session.findDocument(shown.key)).toBe(shown);
  });

  it("answers unsaved-docs with the list", async () => {
    const { list } = await page();
    await expect(list.answerUnsavedAsk({ t: "unsaved-docs" }, { workspace: "w", plugin: "files", slot: "shell.tab" })).resolves.toEqual({ docs: [] });
  });
});

describe("the unsaved messages", () => {
  it("are read with their id, and dropped without one", async () => {
    const { parseWorkerMessage } = await import("../src/plugins/protocol");
    expect(parseWorkerMessage({ t: "unsaved-docs", id: 4 })).toEqual({ t: "unsaved-docs", id: 4 });
    expect(parseWorkerMessage({ t: "unsaved-docs", id: "4" })).toBeNull();
    expect(parseWorkerMessage({ t: "unsaved-forget", id: 5, doc: "a.ts" })).toEqual({ t: "unsaved-forget", id: 5, doc: "a.ts" });
    expect(parseWorkerMessage({ t: "unsaved-forget", id: 5, doc: 3 })).toEqual({ t: "unsaved-forget", id: 5, doc: "" });
    expect(parseWorkerMessage({ t: "unsaved-forget", doc: "a.ts" })).toBeNull();
  });
});
