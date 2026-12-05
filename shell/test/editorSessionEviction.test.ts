// Evicting documents a plugin forgot to close (wiki: Code editor widget, "The document store
// outlives the node"): on a plugin's removal, and by a cap on clean documents no node shows.

import { beforeEach, describe, expect, it } from "vitest";
import type { Call } from "../src/editor/document";
import { closeDocument, closePluginDocuments, docKey, documentCount, documentLeft, findDocument, MAX_IDLE_DOCUMENTS, openDocument, trimDocuments } from "../src/editor/session";

const call: Call = () => Promise.resolve({ version: "v1", size: 1, lines: 1, eol: "\n", encoding: "utf-8", mode: "buffer", text: "a" });
const settle = () => new Promise<void>((resolve) => { setTimeout(resolve, 0); });

/** Opens `doc` of `plugin`, loaded; `shown` gives it a node's `emit`. */
async function make(plugin: string, doc: string, shown = false) {
  const key = docKey("w", plugin, doc);
  const d = openDocument(key, `${doc}.rs`, "ed", call);
  await settle();
  if (shown) d.emit = () => undefined;
  return d;
}

beforeEach(() => {
  for (let i = 0; i < 200; i++) closeDocument(docKey("w", "files", String(i)));
  for (const p of ["files", "other"]) for (const d of ["a", "b"]) closeDocument(docKey("w", p, d));
});

describe("a plugin's removal", () => {
  it("drops its documents, dirty ones too, and no other plugin's", async () => {
    const dirty = await make("files", "a");
    dirty.apply({ changes: { from: 0, to: 0, insert: "x" } });
    expect(dirty.info.dirty).toBe(true);
    await make("files", "b", true);
    await make("other", "a");
    closePluginDocuments("w", "files");
    expect(findDocument(docKey("w", "files", "a"))).toBeUndefined();
    expect(findDocument(docKey("w", "files", "b"))).toBeUndefined();
    expect(findDocument(docKey("w", "other", "a"))).toBeDefined();
  });

  it("leaves another workspace's documents of the same plugin", async () => {
    const d = openDocument(docKey("w2", "files", "a"), "a.rs", "ed", call);
    await settle();
    closePluginDocuments("w", "files");
    expect(findDocument(d.key)).toBe(d);
    closeDocument(d.key);
  });
});

describe("the cap on idle clean documents", () => {
  it("drops the least recently used past the cap on open", async () => {
    const first = await make("files", "0");
    for (let i = 1; i <= MAX_IDLE_DOCUMENTS; i++) await make("files", String(i));
    expect(findDocument(first.key)).toBeUndefined();
    expect(findDocument(docKey("w", "files", "1"))).toBeDefined();
    for (let i = 1; i <= MAX_IDLE_DOCUMENTS; i++) closeDocument(docKey("w", "files", String(i)));
  });

  it("counts a document a node just left as recently used", async () => {
    for (let i = 0; i < 3; i++) await make("files", String(i));
    documentLeft(docKey("w", "files", "0"));
    trimDocuments(undefined, 2);
    expect(findDocument(docKey("w", "files", "0"))).toBeDefined();
    expect(findDocument(docKey("w", "files", "1"))).toBeUndefined();
    expect(findDocument(docKey("w", "files", "2"))).toBeDefined();
  });

  it("never drops a dirty, shown or saving document", async () => {
    const dirty = await make("files", "0");
    dirty.apply({ changes: { from: 0, to: 0, insert: "x" } });
    const shown = await make("files", "1", true);
    const clean = await make("files", "2");
    trimDocuments(undefined, 0);
    expect(findDocument(dirty.key)).toBe(dirty);
    expect(findDocument(shown.key)).toBe(shown);
    expect(findDocument(clean.key)).toBeUndefined();
    expect(documentCount()).toBeGreaterThanOrEqual(2);
  });

  it("opens an evicted document again from disk for the next node", async () => {
    const d = await make("files", "0");
    trimDocuments(undefined, 0);
    expect(findDocument(d.key)).toBeUndefined();
    const again = await make("files", "0");
    expect(again).not.toBe(d);
    expect(again.info.phase.kind).toBe("ready");
  });
});
