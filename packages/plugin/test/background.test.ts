import { describe, expect, it } from "vitest";
import { BACKGROUND_BEGIN, BACKGROUND_END, BACKGROUND_UPDATE, backgroundFields } from "../src/background.js";
import { createBackground, type BackgroundLink } from "../src/view/background.js";

/** A link that records calls; `answers` gives each handler's answer, an Error rejecting. */
function link(answers: Record<string, unknown> = { [BACKGROUND_BEGIN]: { id: "b1" } }) {
  const calls: { handler: string; args: Record<string, unknown> }[] = [];
  const made: BackgroundLink = {
    call: (handler, args) => {
      calls.push({ handler, args });
      const answer = answers[handler];
      return answer instanceof Error ? Promise.reject(answer) : Promise.resolve(answer);
    },
  };
  return { made, calls };
}

describe("the fields of a background activity", () => {
  it("a begin needs a label, takes whole milliseconds and a progress within 0 and 1, and nothing else", () => {
    expect(backgroundFields({ label: "Indexing", detail: "pages/", estimate: { remainingMs: 1500.6 }, progress: 1.5, plugin: "git", id: "x" }, "begin")).toEqual({
      label: "Indexing",
      detail: "pages/",
      estimate: { remainingMs: 1501 },
      progress: 1,
    });
    expect(backgroundFields({ label: "Syncing", estimate: { endAt: 1_800_000_000_000 }, progress: -2 }, "begin")).toEqual({
      label: "Syncing",
      estimate: { endAt: 1_800_000_000_000 },
      progress: 0,
    });
    expect(backgroundFields({}, "begin")).toMatch(/label/);
    expect(backgroundFields({ label: " " }, "begin")).toMatch(/label/);
    expect(backgroundFields({ label: 3 }, "begin")).toMatch(/label/);
    expect(backgroundFields({ label: "x", detail: 3 }, "begin")).toMatch(/detail/);
    expect(backgroundFields({ label: "x", detail: null }, "begin")).toMatch(/detail/);
    expect(backgroundFields({ label: "x", progress: Number.NaN }, "begin")).toMatch(/progress/);
    expect(backgroundFields({ label: "x", progress: null }, "begin")).toMatch(/progress/);
    for (const estimate of [null, 5, {}, { remainingMs: -1 }, { remainingMs: 1, endAt: 2 }, { endAt: "soon" }, [1]]) {
      expect(backgroundFields({ label: "x", estimate }, "begin")).toMatch(/estimate/);
    }
  });

  it("an update may leave the label out and clears a field with null", () => {
    expect(backgroundFields({ id: "b1" }, "update")).toEqual({});
    expect(backgroundFields({ detail: null, estimate: null, progress: null }, "update")).toEqual({ detail: null, estimate: null, progress: null });
    expect(backgroundFields({ label: "Step 2", progress: 0.5 }, "update")).toEqual({ label: "Step 2", progress: 0.5 });
    expect(backgroundFields({ label: "" }, "update")).toMatch(/background\.update: `label`/);
    expect(backgroundFields({ estimate: 5 }, "update")).toMatch(/estimate/);
  });
});

describe("a view's background activity", () => {
  it("begins with the checked fields, then changes and ends under the id the shell gave", async () => {
    const l = link();
    const task = await createBackground(l.made).begin("Indexing the wiki", { detail: "pages/", progress: 0 });
    expect(task.shown).toBe(true);
    await task.update({ progress: 0.5, detail: null });
    await task.end();
    await task.end();
    await task.update({ progress: 1 });
    expect(l.calls).toEqual([
      { handler: BACKGROUND_BEGIN, args: { label: "Indexing the wiki", detail: "pages/", progress: 0 } },
      { handler: BACKGROUND_UPDATE, args: { id: "b1", progress: 0.5, detail: null } },
      { handler: BACKGROUND_END, args: { id: "b1" } },
    ]);
  });

  it("rejects only for arguments that do not read; a change that does not read is dropped", async () => {
    const l = link();
    const background = createBackground(l.made);
    await expect(background.begin("")).rejects.toThrow(TypeError);
    await expect(background.begin("x", { progress: Number.NaN })).rejects.toThrow("progress");
    expect(l.calls).toEqual([]);
    const task = await background.begin("x");
    await task.update({ label: "" });
    expect(l.calls).toHaveLength(1);
  });

  it("shows nothing, and breaks nothing, when the shell refuses or answers no id", async () => {
    for (const answer of [new Error("a view runs at most 4 background activities at once"), {}, null, { id: 7 }]) {
      const l = link({ [BACKGROUND_BEGIN]: answer });
      const task = await createBackground(l.made).begin("One too many");
      expect(task.shown).toBe(false);
      await task.update({ progress: 0.5 });
      await task.end();
      expect(l.calls).toHaveLength(1);
    }
  });

  it("a failed update or end is the tray's loss only", async () => {
    const l = link({ [BACKGROUND_BEGIN]: { id: "b2" }, [BACKGROUND_UPDATE]: new Error("no such background activity"), [BACKGROUND_END]: new Error("disposed") });
    const task = await createBackground(l.made).begin("Syncing");
    await expect(task.update({ progress: 0.1 })).resolves.toBeUndefined();
    await expect(task.end()).resolves.toBeUndefined();
  });
});

describe("tracking work", () => {
  it("starts the work at once, shows it while it runs, and ends it with its result", async () => {
    const l = link();
    let begun = false;
    const result = await createBackground(l.made).track("Fetching origin", async (task) => {
      begun = l.calls.length === 1;
      await task.update({ progress: 0.5 });
      return 42;
    }, { estimate: { remainingMs: 4000 } });
    await Promise.resolve();
    await Promise.resolve();
    expect(result).toBe(42);
    expect(begun).toBe(true);
    expect(l.calls.map((c) => c.handler)).toEqual([BACKGROUND_BEGIN, BACKGROUND_UPDATE, BACKGROUND_END]);
    expect(l.calls[0]?.args).toEqual({ label: "Fetching origin", estimate: { remainingMs: 4000 } });
  });

  it("ends it when the work fails, the error passed on; the work runs even if nothing can be shown", async () => {
    const l = link();
    const failure = new Error("no network");
    await expect(createBackground(l.made).track("Fetching origin", () => Promise.reject(failure))).rejects.toBe(failure);
    await Promise.resolve();
    await Promise.resolve();
    expect(l.calls.map((c) => c.handler)).toEqual([BACKGROUND_BEGIN, BACKGROUND_END]);
    const refused = link({ [BACKGROUND_BEGIN]: new Error("unknown host call") });
    await expect(createBackground(refused.made).track("", () => "done")).resolves.toBe("done");
    await expect(createBackground(refused.made).track("Syncing", () => "done")).resolves.toBe("done");
    expect(refused.calls.map((c) => c.handler)).toEqual([BACKGROUND_BEGIN]);
  });
});
