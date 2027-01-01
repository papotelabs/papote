// @vitest-environment jsdom
// An unsaved buffer put back into an editor that is drawn (editor/unsaved.ts): the view hears
// `ready` first. The surface is drawn as soon as the text is loaded; an edit sent through it would
// tell the view `scroll` (the top of a file just drawn) before `ready`, and a view that keeps each
// file's place (Files) would keep the top over the place it is about to bring back.

import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { CodeEditor } from "../src/editor/CodeEditor";
import { docKey } from "../src/editor/session";
import { setBufferBackend, type KeptBuffer } from "../src/editor/unsaved";
import { unsavedServerPrefix } from "../src/editor/unsavedList";
import { cleanMounts, keepTrack, mountPart, names, stubLayout, viewIn, type Answer } from "./editorMount";

beforeAll(stubLayout);
afterEach(() => {
  cleanMounts();
  setBufferBackend(null);
});

const TEXT = `${Array.from({ length: 40 }, (_, i) => `line ${String(i + 1)}`).join("\n")}\n`;
const open = (text: string): Answer => () => ({ version: "v1", size: text.length, lines: text.split("\n").length, eol: "\n", encoding: "utf-8", mode: "buffer", text });

/** An editor of `doc`, whose file on disk is `disk` and whose kept buffer is `kept`. */
function restored(doc: string, disk: string, kept: { base: string; text: string }) {
  keepTrack(doc);
  const key = unsavedServerPrefix() + docKey("w", "p", doc);
  const items = new Map<string, KeptBuffer>([[key, { key, path: "a.txt", source: "ed", version: "v1", ...kept, at: Date.now() }]]);
  setBufferBackend({
    get: (k) => Promise.resolve(items.get(k)),
    put: (record) => { items.set(record.key, record); return Promise.resolve(); },
    delete: (k) => { items.delete(k); return Promise.resolve(); },
    list: () => Promise.resolve([...items.values()].map((r) => ({ key: r.key, at: r.at, path: r.path }))),
  });
  return mountPart(CodeEditor, "ui-code-editor", { doc, path: "a.txt", source: "ed" }, {
    "ed.open": open(disk),
    "ed.changes": () => ({ version: "v1", reload: true }),
  });
}

describe("an unsaved buffer put back into a drawn editor", () => {
  it("tells the view `ready`, then `dirty`, before anything of the drawn text", async () => {
    const m = restored("restored1", TEXT, { base: TEXT, text: `${TEXT}typed and not saved` });
    await vi.waitFor(() => { expect(names(m.events)).toContain("dirty"); });
    expect(viewIn(m.host).state.doc.toString()).toBe(`${TEXT}typed and not saved`);
    expect(names(m.events).slice(0, 2)).toEqual(["ready", "dirty"]);
    expect(m.events[1]?.[1]).toMatchObject({ dirty: true });
  });

  it("is still one undo step for the person", async () => {
    const m = restored("restored2", TEXT, { base: TEXT, text: `first line\n${TEXT}` });
    await vi.waitFor(() => { expect(names(m.events)).toContain("dirty"); });
    const v = viewIn(m.host);
    expect(v.state.doc.toString()).toBe(`first line\n${TEXT}`);
    const { undo } = await import("@codemirror/commands");
    expect(undo(v)).toBe(true);
    expect(v.state.doc.toString()).toBe(TEXT);
    expect(undo(v)).toBe(false);
  });
});
