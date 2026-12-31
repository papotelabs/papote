// A search the backend cut at its time limit (`partial`), in the Search side: with files it lists
// them, with none it is a failure that says why, never "No match".

import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { answerWith, enter, press, rows, s, shell, start, stop, texts } from "./searchHarness.ts";

beforeEach(start);

afterEach(async () => {
  try {
    expect(shell.refused).toEqual([]);
  } finally {
    await stop();
  }
});

const why = "not-granted: rg is not a program the plugin was granted";
const without = `files (without rg: ${why})`;
const toasts = () => shell.sent("toast").filter((m) => m.tone === "danger").map((m) => String(m.text));
const noMatch = () => [...texts(), ...shell.all("ui-empty").map((n) => String(n.props.title))].some((t) => t.includes(s.t("searchNoMatch")));

describe("a search by walking the files, without rg", () => {
  it("shows the count and the file rows, not No match, when it found text", async () => {
    answerWith(() => ({
      files: [{ path: "README.md", count: 3 }, { path: "crates/a/src/lib.rs", count: 1 }], matches: 4, searchedWith: without,
    }));
    await enter("fn");
    expect(texts()).toContain(s.plural("matches", 4, { files: s.plural("files", 2) }));
    expect(rows()).toEqual(["README.md", "lib.rs"]);
    expect(noMatch()).toBe(false);
    expect(toasts()).toEqual([]);
  });

  it("is a failure that names the time limit and why rg was not used, not No match, when cut with no file", async () => {
    answerWith(() => ({ files: [], matches: 0, partial: true, searchedWith: without }));
    await enter("fn");
    expect(texts()).toContain(s.t("searchFailedTitle"));
    expect(noMatch()).toBe(false);
    expect(shell.find("ui-empty").props.title).toBe(s.t("searchNotLoaded"));
    expect(toasts()).toHaveLength(1);
    expect(toasts()[0]).toContain("The search failed: ");
    expect(toasts()[0]).toContain("time limit");
    expect(toasts()[0]).toContain(why);
    expect(shell.all("ui-button").some((n) => shell.text(n) === s.t("searchRetry"))).toBe(true);
  });

  it("Retry searches again and shows the files the second run found", async () => {
    answerWith(() => ({ files: [], matches: 0, partial: true, searchedWith: without }));
    await enter("fn");
    answerWith(() => ({ files: [{ path: "a.rs", count: 1 }], matches: 1, searchedWith: without }));
    await press(shell.find("ui-button", (n) => shell.text(n) === s.t("searchRetry")));
    expect(rows()).toEqual(["a.rs"]);
  });

  it("still says No match for a whole answer with no file", async () => {
    answerWith(() => ({ files: [], matches: 0, searchedWith: without }));
    await enter("zzz");
    expect(texts()).toContain(s.t("searchNoMatch"));
    expect(toasts()).toEqual([]);
  });

  it("still shows the failure when the backend call rejects", async () => {
    answerWith(() => Promise.reject(new Error("disk on fire")));
    await enter("fn");
    expect(toasts()[0]).toMatch(/^The search failed: .*disk on fire/);
    expect(noMatch()).toBe(false);
  });
});
