// The common FakeShell (packages/plugin-common/src/testing) answers `unsavedDocuments()` at once, so
// a plugin's view that asks it at start never waits the toolkit's 3 s: empty by default, the list a
// test preloads in `unsavedDocs`, or a subclass's own answer.

import { afterEach, describe, expect, it, vi } from "vitest";
import { FakeShell, type Message } from "../../plugin-common/src/testing/fakeShell";

/**
 * What a fresh view talking to `shell` gets from `unsavedDocuments()` once the shell's zero-delay
 * answer ran, with no other time passing (the toolkit's 3 s wait never fires): null when unanswered.
 */
async function answerOn(shell: FakeShell): Promise<unknown> {
  vi.resetModules();
  vi.useFakeTimers();
  shell.install();
  const { unsavedDocuments } = await import("../src/view/index");
  let got: unknown = null;
  void unsavedDocuments().then((docs) => { got = docs; });
  await vi.advanceTimersByTimeAsync(0);
  return got;
}

afterEach(() => {
  vi.useRealTimers();
  vi.resetModules();
});

describe("FakeShell's unsaved-docs", () => {
  it("answers an empty list at once, with no wait", async () => {
    expect(await answerOn(new FakeShell())).toEqual([]);
  });

  it("answers the list a test preloads", async () => {
    const shell = new FakeShell();
    shell.unsavedDocs = [{ doc: "a.ts", path: "a.ts", loaded: false }];
    expect(await answerOn(shell)).toEqual([{ doc: "a.ts", path: "a.ts", loaded: false }]);
  });

  it("leaves it to a subclass whose onMessage takes it", async () => {
    class Own extends FakeShell {
      protected override onMessage(message: Message): boolean {
        if (message.t !== "unsaved-docs") return false;
        this.post({ t: "result", id: message.id, ok: true, value: { docs: [{ doc: "own", loaded: true }] } });
        return true;
      }
    }
    const shell = new Own();
    shell.unsavedDocs = [{ doc: "base", loaded: true }];
    expect(await answerOn(shell)).toEqual([{ doc: "own", loaded: true }]);
  });
});

/** Whether `forgetUnsavedDocument(doc)` resolved once the shell's zero-delay answer ran. */
async function forgetOn(shell: FakeShell, doc: string): Promise<boolean> {
  vi.resetModules();
  vi.useFakeTimers();
  shell.install();
  const { forgetUnsavedDocument } = await import("../src/view/index");
  let done = false;
  void forgetUnsavedDocument(doc).then(() => { done = true; });
  await vi.advanceTimersByTimeAsync(0);
  return done;
}

describe("FakeShell's unsaved-forget", () => {
  it("answers at once, drops the doc from unsavedDocs and records it", async () => {
    const shell = new FakeShell();
    shell.unsavedDocs = [{ doc: "a.ts", loaded: false }, { doc: "b.ts", loaded: true }];
    expect(await forgetOn(shell, "a.ts")).toBe(true);
    expect(shell.unsavedDocs).toEqual([{ doc: "b.ts", loaded: true }]);
    expect(shell.unsavedForgotten).toEqual(["a.ts"]);
  });

  it("leaves it to a subclass whose onMessage takes it", async () => {
    class Own extends FakeShell {
      protected override onMessage(message: Message): boolean {
        if (message.t !== "unsaved-forget") return false;
        this.post({ t: "result", id: message.id, ok: true, value: null });
        return true;
      }
    }
    const shell = new Own();
    shell.unsavedDocs = [{ doc: "a.ts", loaded: false }];
    expect(await forgetOn(shell, "a.ts")).toBe(true);
    expect(shell.unsavedDocs).toHaveLength(1);
    expect(shell.unsavedForgotten).toEqual([]);
  });
});
