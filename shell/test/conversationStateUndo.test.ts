// End with Undo (state/conversationStateUndo.ts): a plain End says which conversation ended, or
// how many, and its Undo puts each back in the state it was in; a failed Undo is said in a danger
// toast. The toasts' names (conversationStrings.ts `namedToast`) and the export's words.

import { beforeEach, describe, expect, it, vi } from "vitest";

const fake = vi.hoisted(() => ({
  calls: [] as [string, string][],
  failing: new Set<string>(),
  toasts: [] as { text: string; tone?: string; run: (() => void) | null }[],
}));

vi.mock("../src/state/client", () => ({
  setConversationState: (id: string, state: string) => {
    fake.calls.push([id, state]);
    return fake.failing.has(`${id}:${state}`) ? Promise.reject(new Error("refused")) : Promise.resolve();
  },
  messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)),
  exportConversation: (id: string) =>
    (id === "c_bad" ? Promise.reject(new Error("broken")) : Promise.resolve({ document: {}, suggestedFileName: "weekly-report.json" })),
}));
vi.mock("../src/state/secretClose", () => ({ confirmWipe: (id: string) => Promise.resolve([id]), forgetSecrets: () => undefined, wiped: () => undefined }));
vi.mock("../src/state/conversationExport", async (importOriginal) => ({
  ...await importOriginal<typeof import("../src/state/conversationExport")>(),
  saveAsDownload: () => undefined,
}));
vi.mock("../src/state/toasts", () => ({
  toasts: {
    pushView: (_o: object, _k: string, _f: string, r: { text: string; tone?: string }, run: (() => void) | null) => {
      fake.toasts.push({ text: r.text, tone: r.tone, run });
      return 0;
    },
  },
}));

import { setStateWithUndo, setStatesWithUndo } from "../src/state/conversationStateUndo";
import { namedToast } from "../src/state/conversationStrings";
import { exportFailure } from "../src/state/conversationExport";
import { exportWithToast } from "../src/state/conversationExportToast";
import { RpcFailure, codes } from "../src/api/rpc";

beforeEach(() => {
  fake.calls = [];
  fake.failing = new Set();
  fake.toasts = [];
});

const settle = () => new Promise((r) => setTimeout(r, 0));

describe("End", () => {
  it("names the conversation ended; Undo puts it back as it was, done or the person's turn, and says a failure", async () => {
    await setStateWithUndo({ id: "c_1", title: "Weekly report", state: "done" }, "ended");
    await setStateWithUndo({ id: "c_2", title: "", state: "your-turn" }, "ended");
    expect(fake.toasts.map((t) => t.text)).toEqual(["“Weekly report” ended", "Untitled conversation ended"]);
    fake.failing.add("c_2:your-turn");
    for (const t of [...fake.toasts]) t.run?.();
    await settle();
    expect(fake.calls.slice(2)).toEqual([["c_1", "done"], ["c_2", "your-turn"]]);
    expect(fake.toasts.slice(2)).toMatchObject([{ text: "The conversation could not be put back: refused", tone: "danger" }]);
  });

  it("ends several with one toast saying how many, whose Undo puts each back; one left names it", async () => {
    const rows = [
      { id: "a", title: "A", state: "done" as const },
      { id: "b", title: "B", state: "your-turn" as const },
      { id: "c", title: "C", state: "done" as const },
    ];
    fake.failing = new Set(["c:ended", "b:your-turn"]);
    const result = await setStatesWithUndo(rows, "ended");
    expect(result.failed.map((f) => f.id)).toEqual(["c"]);
    fake.toasts[0]?.run?.();
    await settle();
    expect(fake.calls.slice(-2)).toEqual([["a", "done"], ["b", "your-turn"]]);
    await setStatesWithUndo(rows.slice(1), "ended");
    expect(fake.toasts.map((t) => t.text)).toEqual(["2 conversations ended", "1 of 2 could not be put back: refused", "“B” ended"]);
  });
});

describe("a toast's name and the export's words", () => {
  it("clip a long title", () => {
    const long = namedToast("word ".repeat(30), "review.rejectedNamed", "review.rejectedUntitled");
    expect(long).toMatch(/^“word (word )+\w+…” rejected$/);
    expect(long.length).toBe(48 + "“” rejected".length);
  });

  it("say the file went to the downloads, by its name, or why it could not", async () => {
    await exportWithToast("c_1");
    await exportWithToast("c_bad");
    expect(fake.toasts.map((t) => [t.text, t.tone])).toEqual([
      ["Saved as weekly-report.json in your downloads", undefined],
      ["The conversation could not be exported: broken", "danger"],
    ]);
    expect(exportFailure(new RpcFailure({ code: codes.notFound, message: "gone" }), () => "other")).toBe("This conversation no longer exists.");
  });
});
