// `proposeConversation`, `notify` and `onTurnEnd` (viewAsks.ts): what the view checks before it
// sends, how the shell's `result` settles them, and that the shell hears of turn handlers only
// when the first comes and the last goes.

import { describe, expect, it, vi } from "vitest";
import type { ShellMessage } from "../src/protocol";
import { ASK_TITLE_MAX, NOTIFY_BODY_MAX, PROPOSE_TASK_MAX, isTurnOutcome, notifyProblem, proposeProblem } from "../src/viewAsks";
import { CallError, createView } from "../src/view/view";
import { fakePort } from "./fakePort";

const init = { t: "init", api: 1, slot: "shell.tab", context: { tab: "t", path: [], query: {} }, theme: { mode: "light", tokens: {} }, locale: "en", size: "regular" } as const;

function started() {
  const { port, posted, shell } = fakePort();
  const v = createView(port);
  shell(init);
  return { v, posted, shell };
}

describe("proposeConversation", () => {
  it("refuses a bad field before sending anything", async () => {
    const { v, posted } = started();
    const before = posted.length;
    for (const bad of [
      { agent: "", task: "Fix the build" },
      { agent: "assistant", task: "  " },
      { agent: "assistant", task: "x".repeat(PROPOSE_TASK_MAX + 1) },
      { agent: "assistant", task: "Fix", title: "two\nlines" },
      { agent: "assistant", task: "Fix", title: "x".repeat(ASK_TITLE_MAX + 1) },
      { agent: "assistant", task: "Fix", workingFolder: "" },
    ]) {
      const refused = v.proposeConversation(bad);
      await expect(refused).rejects.toBeInstanceOf(CallError);
      await expect(refused).rejects.toMatchObject({ code: "invalid" });
    }
    expect(posted).toHaveLength(before);
  });

  it("sends propose with only the fields given and resolves with the shell's conversation", async () => {
    const { v, posted, shell } = started();
    const proposed = v.proposeConversation({ agent: "rust.writer", task: "Fix the failing test", title: "Fix test" });
    expect(posted.at(-1)).toEqual({ t: "propose", id: 1, agent: "rust.writer", task: "Fix the failing test", title: "Fix test" });
    shell({ t: "result", id: 1, ok: true, value: { conversation: "c_01" } });
    await expect(proposed).resolves.toEqual({ conversation: "c_01" });
  });

  it("rejects with the shell's refusal, the core's numeric code and words kept", async () => {
    const { v, shell } = started();
    const early = v.proposeConversation({ agent: "assistant", task: "Go" });
    shell({ t: "result", id: 1, ok: false, error: { code: "no-gesture", message: "Only right after a press." } });
    await expect(early).rejects.toMatchObject({ code: "no-gesture" });
    const unknown = v.proposeConversation({ agent: "nobody", task: "Go" });
    shell({ t: "result", id: 2, ok: false, error: { code: -32602, message: "workspace dev has no agent `nobody`; it has: assistant" } });
    await expect(unknown).rejects.toMatchObject({ code: -32602, message: "workspace dev has no agent `nobody`; it has: assistant" });
  });

  it("rejects an answer that names no conversation, and a call made after dispose", async () => {
    const { v, shell } = started();
    const odd = v.proposeConversation({ agent: "assistant", task: "Go" });
    shell({ t: "result", id: 1, ok: true, value: null });
    await expect(odd).rejects.toMatchObject({ code: "invalid" });
    shell({ t: "dispose" });
    await expect(v.proposeConversation({ agent: "assistant", task: "Go" })).rejects.toMatchObject({ code: "disposed" });
  });
});

describe("notify", () => {
  it("refuses a bad field before sending anything", async () => {
    const { v, posted } = started();
    const before = posted.length;
    for (const bad of [
      { title: "" },
      { title: "a\nb" },
      { title: "Done", body: "x".repeat(NOTIFY_BODY_MAX + 1) },
      { title: "Done", action: { label: "", route: "papote:runs" } },
      { title: "Done", action: { label: "Open", route: "" } },
    ]) {
      await expect(v.notify(bad)).rejects.toMatchObject({ code: "invalid" });
    }
    expect(posted).toHaveLength(before);
  });

  it("sends notify and settles on the shell's result", async () => {
    const { v, posted, shell } = started();
    const raised = v.notify({ title: "Build finished", body: "3 warnings", action: { label: "Open runs", route: "papote:runner/runs" } });
    expect(posted.at(-1)).toEqual({ t: "notify", id: 1, title: "Build finished", body: "3 warnings", action: { label: "Open runs", route: "papote:runner/runs" } });
    shell({ t: "result", id: 1, ok: true, value: null });
    await expect(raised).resolves.toBeUndefined();
    const limited = v.notify({ title: "Again" });
    expect(posted.at(-1)).toEqual({ t: "notify", id: 2, title: "Again" });
    shell({ t: "result", id: 2, ok: false, error: { code: -32001, message: "plugin.notify: too many notifications" } });
    await expect(limited).rejects.toMatchObject({ code: -32001 });
  });
});

describe("onTurnEnd", () => {
  it("tells the shell when the first handler comes and the last goes, and runs each on turn-ended", () => {
    const { v, posted, shell } = started();
    const a = vi.fn();
    const b = vi.fn();
    const stopA = v.onTurnEnd(a);
    const stopB = v.onTurnEnd(b);
    expect(posted.filter((m) => m.t === "watch-turns")).toEqual([{ t: "watch-turns", on: true }]);
    shell({ t: "turn-ended", conversation: "c_1", outcome: "completed" });
    expect(a).toHaveBeenCalledWith({ conversation: "c_1", outcome: "completed" });
    expect(b).toHaveBeenCalledTimes(1);
    stopA();
    stopA();
    shell({ t: "turn-ended", conversation: "c_2", outcome: "stopped" });
    expect(a).toHaveBeenCalledTimes(1);
    expect(b).toHaveBeenLastCalledWith({ conversation: "c_2", outcome: "stopped" });
    stopB();
    expect(posted.filter((m) => m.t === "watch-turns")).toEqual([{ t: "watch-turns", on: true }, { t: "watch-turns", on: false }]);
  });

  it("drops a turn-ended that does not read, or comes before init or after dispose", () => {
    const { port, shell } = fakePort();
    /** What an untrusted shell might send. */
    const raw = (message: unknown) => { shell(message as ShellMessage); };
    const v = createView(port);
    const heard = vi.fn();
    v.onTurnEnd(heard);
    shell({ t: "turn-ended", conversation: "c_1", outcome: "completed" });
    shell(init);
    raw({ t: "turn-ended", conversation: "c_1", outcome: "exploded" });
    raw({ t: "turn-ended", conversation: 4, outcome: "closed" });
    expect(heard).not.toHaveBeenCalled();
    shell({ t: "turn-ended", conversation: "c_1", outcome: "closed" });
    expect(heard).toHaveBeenCalledTimes(1);
    shell({ t: "dispose" });
    shell({ t: "turn-ended", conversation: "c_1", outcome: "closed" });
    expect(heard).toHaveBeenCalledTimes(1);
  });

  it("fails the view when a handler throws", () => {
    const { v, posted, shell } = started();
    v.onTurnEnd(() => { throw new Error("boom"); });
    shell({ t: "turn-ended", conversation: "c_1", outcome: "completed" });
    expect(posted.at(-1)).toEqual({ t: "error", code: "exception", message: "boom" });
  });
});

describe("the shared checks", () => {
  it("know the outcomes and read the fields as the shell does", () => {
    expect(["completed", "closed", "stopped"].every(isTurnOutcome)).toBe(true);
    expect(isTurnOutcome("failed")).toBe(false);
    expect(proposeProblem({ agent: "assistant", task: "Go", workingFolder: "C:\\work" })).toBeNull();
    expect(proposeProblem(null)).not.toBeNull();
    expect(notifyProblem({ title: "Done", action: { label: "Open", route: "show:/w/dev#x" } })).toBeNull();
    expect(notifyProblem({ title: "Done", action: "papote:x" })).not.toBeNull();
  });
});
