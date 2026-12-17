// A deleted conversation's draft (text and images) stays while its Undo is offered, comes back
// with an Undo, and is forgotten once the undo window is over or a restore fails.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const fake = vi.hoisted(() => ({
  undo: [] as (() => void)[],
  restore: (id: string): Promise<void> => (id === "" ? Promise.reject(new Error("no id")) : Promise.resolve()),
  dropped: [] as string[],
  droppedFiles: [] as string[],
}));

// The real client, so what `deleteConversation` itself does to the draft is tested too.
vi.mock("../src/state/client", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/client")>();
  const request = (method: string, params: { conversation: string }) =>
    method === "conversation.delete" ? Promise.resolve({ undoMs: 5000 }) : fake.restore(params.conversation).then(() => ({}));
  Object.assign(real.connection, { request });
  return real;
});
vi.mock("../src/state/attach", () => ({
  draftImages: { drop: (id: string) => { fake.dropped.push(id); } },
  draftFiles: { drop: (id: string) => { fake.droppedFiles.push(id); } },
}));
vi.mock("../src/state/router", () => ({ conversationParam: () => null, navigate: () => undefined, withConversation: () => "/" }));
vi.mock("../src/state/toasts", () => ({
  toasts: { pushView: (_o: object, _k: string, _f: string, _r: unknown, run: (() => void) | null) => { if (run) fake.undo.push(run); return 0; } },
}));

import { deleteManyWithUndo, deleteWithUndo } from "../src/state/conversationDelete";
import { draftOf, pruneDrafts, setDraft } from "../src/state/drafts";

beforeEach(() => {
  vi.useFakeTimers();
  fake.undo = [];
  fake.dropped = [];
  fake.droppedFiles = [];
  fake.restore = () => Promise.resolve();
});
afterEach(() => { vi.useRealTimers(); });

describe("a deleted conversation's draft", () => {
  it("stays through the undo window, and comes back with Undo", async () => {
    setDraft("c_1", "half a thought");
    await deleteWithUndo("c_1");
    expect(draftOf("c_1")).toBe("half a thought");
    fake.undo[0]?.();
    await vi.advanceTimersByTimeAsync(6000);
    expect(draftOf("c_1")).toBe("half a thought");
    expect(fake.dropped).toEqual([]);
  });

  it("is forgotten, text, images and files, once the window is over", async () => {
    setDraft("c_2", "gone soon");
    await deleteWithUndo("c_2");
    await vi.advanceTimersByTimeAsync(4999);
    expect(draftOf("c_2")).toBe("gone soon");
    await vi.advanceTimersByTimeAsync(1);
    expect(draftOf("c_2")).toBe("");
    expect(fake.dropped).toEqual(["c_2"]);
    expect(fake.droppedFiles).toEqual(["c_2"]);
  });

  it("is forgotten at once when the restore fails, for those that failed of several", async () => {
    setDraft("c_3", "a");
    setDraft("c_4", "b");
    fake.restore = (id) => (id === "c_4" ? Promise.reject(new Error("too late")) : Promise.resolve());
    await deleteManyWithUndo(["c_3", "c_4"]);
    fake.undo[0]?.();
    await vi.advanceTimersByTimeAsync(0);
    expect([draftOf("c_3"), draftOf("c_4")]).toEqual(["a", ""]);
    expect(fake.dropped).toEqual(["c_4"]);
  });
});

describe("pruneDrafts", () => {
  it("forgets the stored drafts of conversations the list no longer holds", () => {
    const data = new Map<string, string>([["papote.draft.c_kept", "x"], ["papote.draft.c_gone", "y"], ["papote.theme", "dark"]]);
    const store = {
      get length() { return data.size; },
      key: (i: number) => [...data.keys()][i] ?? null,
      getItem: (k: string) => data.get(k) ?? null,
      setItem: (k: string, v: string) => { data.set(k, v); },
      removeItem: (k: string) => { data.delete(k); },
      clear: () => { data.clear(); },
    } satisfies Storage;
    setDraft("c_mem", "in memory only");
    pruneDrafts((id) => id === "c_kept", store);
    expect([...data.keys()]).toEqual(["papote.draft.c_kept", "papote.theme"]);
    expect(draftOf("c_mem")).toBe("");
  });
});
