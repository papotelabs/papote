// `unsavedDocuments()` (packages/plugin/src/editor.ts, view/view.ts): the message posted (no
// workspace, no plugin: the shell fills in the view's own), the answer read and checked, an empty
// list for a refusal or no answer in time, and `disposed` as the only rejection.

import { afterEach, describe, expect, it, vi } from "vitest";
import { readUnsavedDocuments, UNSAVED_DOC_ID_MAX, UNSAVED_DOCUMENTS_MAX, UNSAVED_DOCUMENTS_WAIT_MS } from "../src/editor";
import { createView } from "../src/view/view";
import { fakePort } from "./fakePort";

const init = { t: "init", api: 1, slot: "shell.tab", context: { tab: "t", path: [], query: {} }, theme: { mode: "light", tokens: {} }, locale: "en", size: "regular" } as const;

function started() {
  const { port, posted, shell } = fakePort();
  const v = createView(port);
  shell(init);
  return { v, posted, shell };
}

afterEach(() => { vi.useRealTimers(); });

describe("readUnsavedDocuments", () => {
  it("keeps well-formed entries, the path when it is one, at most the bound", () => {
    expect(readUnsavedDocuments({ docs: [{ doc: "a.ts", path: "a.ts", loaded: true }, { doc: "b", loaded: false, path: "" }, { doc: "", loaded: true }, { doc: "c" }, null, "x"] }))
      .toEqual([{ doc: "a.ts", path: "a.ts", loaded: true }, { doc: "b", loaded: false }]);
    expect(readUnsavedDocuments(null)).toEqual([]);
    expect(readUnsavedDocuments({ docs: "no" })).toEqual([]);
    const many = Array.from({ length: UNSAVED_DOCUMENTS_MAX + 5 }, (_, i) => ({ doc: `d${i}`, loaded: true }));
    expect(readUnsavedDocuments({ docs: many })).toHaveLength(UNSAVED_DOCUMENTS_MAX);
  });
});

describe("unsavedDocuments", () => {
  it("posts one unsaved-docs ask and resolves with the shell's list", async () => {
    const { v, posted, shell } = started();
    const asked = v.unsavedDocuments();
    expect(posted.at(-1)).toEqual({ t: "unsaved-docs", id: 1 });
    shell({ t: "result", id: 1, ok: true, value: { docs: [{ doc: "a.ts", path: "a.ts", loaded: false }] } });
    await expect(asked).resolves.toEqual([{ doc: "a.ts", path: "a.ts", loaded: false }]);
  });

  it("answers an empty list for a refusal and for no answer in time", async () => {
    vi.useFakeTimers();
    const { v, shell } = started();
    const refused = v.unsavedDocuments();
    shell({ t: "result", id: 1, ok: false, error: { code: -32601, message: "unknown" } });
    await expect(refused).resolves.toEqual([]);
    const silent = v.unsavedDocuments();
    await vi.advanceTimersByTimeAsync(UNSAVED_DOCUMENTS_WAIT_MS);
    await expect(silent).resolves.toEqual([]);
  });

  it("rejects with disposed once the view is gone", async () => {
    const { v, shell } = started();
    const waiting = v.unsavedDocuments();
    shell({ t: "dispose" });
    await expect(waiting).rejects.toMatchObject({ code: "disposed" });
  });
});

describe("forgetUnsavedDocument", () => {
  it("posts one unsaved-forget ask with the doc and resolves on the shell's result", async () => {
    const { v, posted, shell } = started();
    const asked = v.forgetUnsavedDocument("a.ts");
    expect(posted.at(-1)).toEqual({ t: "unsaved-forget", id: 1, doc: "a.ts" });
    shell({ t: "result", id: 1, ok: true, value: null });
    await expect(asked).resolves.toBeUndefined();
  });

  it("resolves on a refusal and on no answer in time, and sends nothing for a bad id", async () => {
    vi.useFakeTimers();
    const { v, posted, shell } = started();
    const refused = v.forgetUnsavedDocument("a.ts");
    shell({ t: "result", id: 1, ok: false, error: { code: "shown", message: "shown" } });
    await expect(refused).resolves.toBeUndefined();
    const silent = v.forgetUnsavedDocument("b.ts");
    await vi.advanceTimersByTimeAsync(UNSAVED_DOCUMENTS_WAIT_MS);
    await expect(silent).resolves.toBeUndefined();
    const before = posted.length;
    await v.forgetUnsavedDocument("");
    await v.forgetUnsavedDocument("x".repeat(UNSAVED_DOC_ID_MAX + 1));
    expect(posted).toHaveLength(before);
  });

  it("rejects with disposed once the view is gone", async () => {
    const { v, shell } = started();
    const waiting = v.forgetUnsavedDocument("a.ts");
    shell({ t: "dispose" });
    await expect(waiting).rejects.toMatchObject({ code: "disposed" });
  });
});
