// After an Undo restores a conversation, the topic of a view still showing "not found" is
// subscribed again (`topics.refresh`): for what was restored, never for a restore that failed.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const fake = vi.hoisted(() => ({
  undo: [] as (() => void)[],
  restore: (id: string): Promise<void> => (id === "" ? Promise.reject(new Error("no id")) : Promise.resolve()),
}));

vi.mock("../src/state/client", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/client")>();
  const request = (method: string, params: { conversation: string }) =>
    method === "conversation.delete" ? Promise.resolve({ undoMs: 5000 }) : fake.restore(params.conversation).then(() => ({}));
  Object.assign(real.connection, { request });
  return real;
});
vi.mock("../src/state/attach", () => ({ draftImages: { drop: () => undefined }, draftFiles: { drop: () => undefined } }));
vi.mock("../src/state/router", () => ({ conversationParam: () => null, navigate: () => undefined, withConversation: () => "/" }));
vi.mock("../src/state/toasts", () => ({
  toasts: { pushView: (_o: object, _k: string, _f: string, _r: unknown, run: (() => void) | null) => { if (run) fake.undo.push(run); return 0; } },
}));

import { topics } from "../src/state/client";
import { deleteManyWithUndo, deleteWithUndo } from "../src/state/conversationDelete";

/** The names of the topics `refresh` would pick, among a few held ones, per call. */
function refreshed(spy: { mock: { calls: [(topic: string) => boolean][] } }): string[][] {
  const held = ["conversation/c_1", "conversation/c_2", "conversation/c_3", "workspace/c_1", "conversations"];
  return spy.mock.calls.map(([matches]) => held.filter((topic) => matches(topic)));
}

beforeEach(() => {
  vi.useFakeTimers();
  fake.undo = [];
  fake.restore = () => Promise.resolve();
});
afterEach(() => { vi.restoreAllMocks(); vi.useRealTimers(); });

describe("Undo of a deletion", () => {
  it("subscribes the restored conversation's topic again, and only that one", async () => {
    const refresh = vi.spyOn(topics, "refresh").mockImplementation(() => undefined);
    await deleteWithUndo("c_1");
    expect(refresh).not.toHaveBeenCalled();
    fake.undo[0]?.();
    await vi.waitFor(() => { expect(refresh).toHaveBeenCalledTimes(1); });
    expect(refreshed(refresh)).toEqual([["conversation/c_1"]]);
  });

  it("leaves the topic alone when the restore fails", async () => {
    const refresh = vi.spyOn(topics, "refresh").mockImplementation(() => undefined);
    fake.restore = () => Promise.reject(new Error("too late"));
    await deleteWithUndo("c_1");
    fake.undo[0]?.();
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(0);
    expect(refresh).not.toHaveBeenCalled();
  });

  it("of several, subscribes again the topics of those restored, not of the one that failed", async () => {
    const refresh = vi.spyOn(topics, "refresh").mockImplementation(() => undefined);
    fake.restore = (id) => (id === "c_2" ? Promise.reject(new Error("too late")) : Promise.resolve());
    await deleteManyWithUndo(["c_1", "c_2", "c_3"]);
    fake.undo[0]?.();
    await vi.waitFor(() => { expect(refresh).toHaveBeenCalledTimes(1); });
    expect(refreshed(refresh)).toEqual([["conversation/c_1", "conversation/c_3"]]);
  });
});
