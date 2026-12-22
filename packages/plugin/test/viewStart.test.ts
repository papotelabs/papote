// `startConversations` (viewAsks.ts): what the view checks before it sends, the message it posts,
// how the shell's `result` settles it, and how a Cancel (`declined`) is told apart.

import { describe, expect, it } from "vitest";
import { START_MAX, isDeclined, startProblem } from "../src/viewAsks";
import { CallError, createView } from "../src/view/view";
import { fakePort } from "./fakePort";

const init = { t: "init", api: 1, slot: "shell.tab", context: { tab: "t", path: [], query: {} }, theme: { mode: "light", tokens: {} }, locale: "en", size: "regular" } as const;

function started() {
  const { port, posted, shell } = fakePort();
  const v = createView(port);
  shell(init);
  return { v, posted, shell };
}

const one = { agent: "assistant", task: "Fix the build" };

describe("startConversations", () => {
  it("refuses a bad list before sending anything", async () => {
    const { v, posted } = started();
    const before = posted.length;
    const lists: unknown[] = [
      [],
      Array.from({ length: START_MAX + 1 }, () => one),
      [{ agent: "", task: "Go" }],
      [one, { agent: "assistant", task: " " }],
      [{ ...one, title: "two\nlines" }],
      [{ ...one, workingFolder: "C:\\work" }],
      "nope",
    ];
    for (const bad of lists) {
      const refused = v.startConversations(bad as never);
      await expect(refused).rejects.toBeInstanceOf(CallError);
      await expect(refused).rejects.toMatchObject({ code: "invalid" });
    }
    expect(posted).toHaveLength(before);
  });

  it("sends start with the fields given and resolves with what the shell started", async () => {
    const { v, posted, shell } = started();
    const asked = v.startConversations([{ agent: "rust.writer", task: "Fix", title: "Fix test" }, one]);
    expect(posted.at(-1)).toEqual({ t: "start", id: 1, conversations: [{ agent: "rust.writer", task: "Fix", title: "Fix test" }, one] });
    shell({ t: "result", id: 1, ok: true, value: { started: [{ id: "c_1", title: "Fix test" }, { id: "c_2", title: "Fix the build" }] } });
    await expect(asked).resolves.toEqual({ started: [{ id: "c_1", title: "Fix test" }, { id: "c_2", title: "Fix the build" }] });
  });

  it("rejects declined on Cancel, told apart by isDeclined, and keeps the core's refusals", async () => {
    const { v, shell } = started();
    const cancelled = v.startConversations([one]);
    shell({ t: "result", id: 1, ok: false, error: { code: "declined", message: "The person declined." } });
    const error = await cancelled.catch((e: unknown) => e);
    expect(error).toBeInstanceOf(CallError);
    expect(isDeclined(error)).toBe(true);
    const unknown = v.startConversations([one]);
    shell({ t: "result", id: 2, ok: false, error: { code: -32602, message: "no agent" } });
    const refused = await unknown.catch((e: unknown) => e);
    expect(isDeclined(refused)).toBe(false);
    expect(refused).toMatchObject({ code: -32602 });
    expect(isDeclined(null)).toBe(false);
    expect(isDeclined("declined")).toBe(false);
  });

  it("rejects an answer that lists no started conversations, and a call after dispose", async () => {
    const { v, shell } = started();
    for (const [id, value] of [[1, null], [2, { started: [{ id: 3 }] }], [3, { started: "c_1" }]] as const) {
      const odd = v.startConversations([one]);
      shell({ t: "result", id, ok: true, value });
      await expect(odd).rejects.toMatchObject({ code: "invalid" });
    }
    shell({ t: "dispose" });
    await expect(v.startConversations([one])).rejects.toMatchObject({ code: "disposed" });
  });
});

describe("startProblem", () => {
  it("accepts 1 to START_MAX entries", () => {
    expect(startProblem([one])).toBeNull();
    expect(startProblem(Array.from({ length: START_MAX }, () => one))).toBeNull();
  });
});
