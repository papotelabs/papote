import { afterEach, describe, expect, it, vi } from "vitest";
import {
  Debounce, FOLDER_CHARS, FOLDER_MIN, RECENT_MAX, ROW_CHARS, Recents, SEARCH_DELAY_MS, cutStart, fileName, folderBudget, folderOf, outcomeOf, regexReason, summaryOf,
} from "../views/searchState.ts";
import { strings } from "../views/strings.ts";

const s = strings("en");

describe("what a search came to", () => {
  it("reads an answer: no file is no result, else the counts, the files not listed and a cut", () => {
    expect(outcomeOf({ files: [], matches: 0 }, "zz", true)).toEqual({ kind: "none", query: "zz", caseSensitive: true });
    expect(outcomeOf({ files: [{ path: "a", count: 2 }], matches: 2, moreFiles: 3, partial: true }, "a", false)).toEqual({ kind: "results", matches: 2, listed: 1, moreFiles: 3, partial: true });
    expect(outcomeOf({ files: [{ path: "a", count: 1 }], matches: 1 }, "a", false)).toEqual({ kind: "results", matches: 1, listed: 1, moreFiles: 0, partial: false });
  });

  it("reads a search cut before it found anything as a failure that says why, with the without-rg reason when there is one", () => {
    const why = "not-granted: rg is not a program the plugin was granted";
    const cut = { files: [], matches: 0, partial: true };
    const withoutRg = outcomeOf({ ...cut, searchedWith: `files (without rg: ${why})` }, "a", false);
    expect(withoutRg).toEqual({ kind: "failed", reason: s.t("searchCutEmpty", { without: s.t("searchCutWithoutRg", { why }) }) });
    expect(withoutRg.kind === "failed" && withoutRg.reason).toContain("time limit");
    expect(withoutRg.kind === "failed" && withoutRg.reason).toContain(why);
    const plain = { kind: "failed", reason: s.t("searchCutEmpty", { without: "" }) };
    expect(outcomeOf(cut, "a", false)).toEqual(plain);
    expect(outcomeOf({ ...cut, searchedWith: "rg" }, "a", false)).toEqual(plain);
    expect(plain.reason).not.toContain("without rg");
  });

  it("keeps the results of a cut search that found files, and none for a whole empty answer", () => {
    expect(outcomeOf({ files: [{ path: "a", count: 1 }], matches: 1, partial: true, searchedWith: "files (without rg: x)" }, "a", false)).toEqual({
      kind: "results", matches: 1, listed: 1, moreFiles: 0, partial: true,
    });
    expect(outcomeOf({ files: [], matches: 0, partial: false, searchedWith: "rg" }, "a", false)).toEqual({ kind: "none", query: "a", caseSensitive: false });
  });

  it("words the summary: the count over every file that matched, or the state", () => {
    expect(summaryOf(s, { kind: "idle" }, false)).toBe("");
    expect(summaryOf(s, { kind: "idle" }, true)).toBe("Searching…");
    expect(summaryOf(s, { kind: "results", matches: 6108, listed: 1000, moreFiles: 40, partial: false }, false)).toBe("6,108 matches in 1,040 files");
    expect(summaryOf(s, { kind: "none", query: "x", caseSensitive: false }, false)).toBe("No match");
    expect(summaryOf(s, { kind: "failed", reason: "x" }, false)).toBe("The search failed");
  });
});

describe("regexReason", () => {
  it("reads the regex crate's last error line from the backend's message, with or without a prefix", () => {
    const crate = "invalid regex: regex parse error:\n    (\n    ^\nerror: unclosed group";
    expect(regexReason(crate)).toBe("unclosed group");
    expect(regexReason(`Error: ${crate}`)).toBe("unclosed group");
    expect(regexReason("invalid regex: too   big\nto build")).toBe("too big to build");
  });

  it("is null for any other failure, even one naming a regex further in", () => {
    expect(regexReason("disk on fire")).toBeNull();
    expect(regexReason("cannot read src/invalid regex: x.rs")).toBeNull();
  });
});

describe("Recents", () => {
  it("keeps each root's searches apart, newest first, once each, at most five", () => {
    const r = new Recents();
    for (const q of ["a", "b", "c", "d", "e", "f"]) r.add("", q);
    r.add("", " c ");
    r.add("", "   ");
    expect(r.of("")).toEqual(["c", "f", "e", "d", "b"]);
    expect(r.of("")).toHaveLength(RECENT_MAX);
    r.add("wt-1", "other");
    expect(r.of("wt-1")).toEqual(["other"]);
    expect(r.of("wt-2")).toEqual([]);
  });
});

describe("Debounce", () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it("runs the last function once the pause passed with nothing newer, and not after cancel", () => {
    vi.useFakeTimers();
    const ran: string[] = [];
    const d = new Debounce(SEARCH_DELAY_MS);
    d.schedule(() => ran.push("a"));
    vi.advanceTimersByTime(SEARCH_DELAY_MS - 1);
    d.schedule(() => ran.push("b"));
    vi.advanceTimersByTime(SEARCH_DELAY_MS - 1);
    expect(ran).toEqual([]);
    expect(d.pending).toBe(true);
    vi.advanceTimersByTime(1);
    expect(ran).toEqual(["b"]);
    expect(d.pending).toBe(false);
    d.schedule(() => ran.push("c"));
    d.cancel();
    d.cancel();
    vi.advanceTimersByTime(SEARCH_DELAY_MS);
    expect(ran).toEqual(["b"]);
  });
});

describe("paths of a file row", () => {
  it("splits the name from its folder", () => {
    expect([fileName("a/b/c.rs"), folderOf("a/b/c.rs")]).toEqual(["c.rs", "a/b"]);
    expect([fileName("c.rs"), folderOf("c.rs")]).toEqual(["c.rs", ""]);
  });

  it("cuts a long folder at its start, at a slash when it can, so the nearest folders stay", () => {
    expect(cutStart("plugins/files", 24)).toBe("plugins/files");
    expect(cutStart("plugins/files/backend/src/tests", 20)).toBe("…backend/src/tests");
    expect(cutStart("plugins/files/backend/src/tests", 24)).toBe("…files/backend/src/tests");
    expect(cutStart("averyveryverylongfoldername", 10)).toBe("…oldername");
  });

  it("gives the folder only what the name leaves, so the name is the last cut at a narrow side", () => {
    expect(folderBudget("a.rs")).toBe(FOLDER_CHARS);
    expect(folderBudget("bug_report.yml")).toBe(ROW_CHARS - 14);
    expect(folderBudget("feature_request.yml")).toBe(11);
    expect(folderBudget("backend-design.md")).toBe(13);
    expect(cutStart(".github/ISSUE_TEMPLATE", folderBudget("bug_report.yml"))).toBe("…ISSUE_TEMPLATE");
    expect(cutStart(".papote/wiki/backend", folderBudget("backend-design.md"))).toBe("…wiki/backend");
  });

  it("drops the folder when fewer than FOLDER_MIN characters would remain", () => {
    expect(folderBudget("x".repeat(ROW_CHARS - FOLDER_MIN))).toBe(FOLDER_MIN);
    expect(folderBudget("x".repeat(ROW_CHARS - FOLDER_MIN + 1))).toBe(0);
    expect(folderBudget("backend-a-turn-and-an-answer.md")).toBe(0);
  });
});
