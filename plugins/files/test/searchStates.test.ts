// The Search side's states (wiki: Files search redesign › States) in the tab view: a refused
// regex, no result, too many files, a search cut at its time, a failure and Retry, Collapse
// all, the option toggles and their keys, and a file whose lines could not be listed.

import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { answerWith, button, enter, field, linesWith, list, options, press, row, rows, runs, s, shell, start, stop, texts } from "./searchHarness.ts";

beforeEach(start);

afterEach(async () => {
  try {
    expect(shell.refused).toEqual([]);
  } finally {
    await stop();
  }
});

const pressed = () => (options().props.items as { key: string; pressed: boolean }[]).map((i) => [i.key, i.pressed]);
const textButton = (words: string) => shell.find("ui-button", (n) => shell.text(n) === words);
const toggle = (key: string) => press(options(), "press", { key });
const callout = () => shell.find("ui-callout");

describe("a regular expression the backend refuses", () => {
  it("says why on the field, keeps the last good results dimmed, and searches it as plain text", async () => {
    await enter("main");
    await toggle("regex");
    answerWith(({ regex }) => (regex ? Promise.reject(new Error("invalid regex: regex parse error:\n    (\n    ^\nerror: unclosed group")) : { files: [{ path: "p.rs", count: 1 }], matches: 1 }));
    await enter("(");
    expect(field().props.error).toBe(s.t("regexInvalid", { reason: "unclosed group" }));
    expect(rows()).toEqual(["main.rs", "README.md"]);
    expect(row("README.md").props.dim).toBe(true);
    // Drawn as a button, not as plain text.
    expect(textButton(s.t("searchPlain")).props.emphasis).toBeUndefined();
    await press(textButton(s.t("searchPlain")));
    expect(runs().at(-1)).toEqual({ query: "(", regex: false, caseSensitive: false });
    expect(pressed()).toEqual([["case", false], ["regex", false]]);
    expect(field().props.error ?? null).toBeNull();
    expect(rows()).toEqual(["p.rs"]);
  });

  it("is a plain failure when the regex option is off", async () => {
    answerWith(() => Promise.reject(new Error("invalid regex: odd")));
    await enter("x");
    expect(field().props.error ?? null).toBeNull();
    expect(shell.find("ui-empty").props.title).toBe(s.t("searchNotLoaded"));
  });
});

describe("no result", () => {
  it("names the query and offers to turn Match case off, which searches again", async () => {
    await toggle("case");
    answerWith(({ caseSensitive }) => (caseSensitive ? { files: [], matches: 0 } : { files: [{ path: "a.rs", count: 1 }], matches: 1 }));
    await enter("Zed");
    const empty = shell.find("ui-empty");
    // Compact: in a short results pane, its words and its button stay in view.
    expect(empty.props).toMatchObject({ title: s.t("searchNoneTitle", { query: "Zed" }), text: s.t("searchNoneCase"), compact: true });
    expect(texts()).toContain(s.t("searchNoMatch"));
    await press(textButton(s.t("matchCaseOff")));
    expect(runs().at(-1)).toEqual({ query: "Zed", regex: false, caseSensitive: false });
    expect(rows()).toEqual(["a.rs"]);
    expect(shell.all("ui-empty")).toEqual([]);
  });

  it("offers nothing to undo when Match case is off", async () => {
    answerWith(() => ({ files: [], matches: 0 }));
    await enter("zed");
    expect(shell.find("ui-empty").props.text).toBe(s.t("searchNoneText"));
    expect(shell.all("ui-button").filter((n) => shell.text(n) === s.t("matchCaseOff"))).toEqual([]);
  });
});

describe("a search that does not list everything", () => {
  it("counts every file that matched and says how many are not listed", async () => {
    answerWith(() => ({ files: [{ path: "a.rs", count: 4 }, { path: "b.rs", count: 2 }], matches: 9, moreFiles: 40 }));
    await enter("fn");
    expect(texts()).toContain(s.plural("matches", 9, { files: s.plural("files", 42) }));
    expect(callout().props.tone).toBe("warning");
    expect(shell.text(callout())).toBe(s.t("searchCut", { files: s.plural("files", 2), more: s.plural("moreFilesMatch", 40) }));
  });

  it("says when the search stopped at its time", async () => {
    answerWith(() => ({ files: [{ path: "a.rs", count: 1 }], matches: 1, partial: true }));
    await enter("fn");
    expect(shell.text(callout())).toBe(s.t("searchPartial"));
    answerWith(() => ({ files: [{ path: "a.rs", count: 1 }], matches: 1 }));
    await enter("fn2");
    expect(shell.all("ui-callout")).toEqual([]);
  });
});

describe("a failed search", () => {
  const toasts = () => shell.sent("toast").filter((m) => m.tone === "danger").map((m) => String(m.text));

  it("says why in a toast, the results' place says not loaded, and Retry searches again", async () => {
    answerWith(() => Promise.reject(new Error("disk on fire")));
    await enter("x");
    expect(toasts()).toHaveLength(1);
    expect(toasts()[0]).toMatch(/^The search failed: .*disk on fire/);
    const empty = shell.find("ui-empty");
    expect(empty.props.title).toBe(s.t("searchNotLoaded"));
    expect(rows()).toEqual([]);
    answerWith(() => ({ files: [{ path: "a.rs", count: 1 }], matches: 1 }));
    await press(textButton(s.t("searchRetry")));
    expect(runs()).toHaveLength(2);
    expect(rows()).toEqual(["a.rs"]);
    expect(shell.all("ui-empty")).toEqual([]);
  });

  it("drops an answer that is not one", async () => {
    answerWith(() => ({ nope: true }));
    await enter("x");
    expect(toasts().join("\n")).toContain("the backend answered something else");
    expect(shell.find("ui-empty").props.title).toBe(s.t("searchNotLoaded"));
  });

  it("says under the count that a file's lines could not be read, closes it, and offers Search again", async () => {
    await enter("main");
    // A file gone from disk leaves the list instead (searchGone.test.ts).
    linesWith(() => Promise.reject(new Error("README.md: refused by the Papote sandbox or the system")));
    shell.event(list(), "toggle", { key: "README.md", index: 1, expanded: true });
    await shell.settle();
    // The count stays: the rest of the results are still good.
    expect(texts()).toContain(s.plural("matches", 3, { files: s.plural("files", 2) }));
    expect(shell.text(callout())).toMatch(/^The lines of README\.md could not be read \(.*refused by the Papote sandbox/);
    expect(texts().some((t) => t.startsWith("Search failed"))).toBe(false);
    expect(row("README.md").props.expanded).toBe(false);
    answerWith(() => ({ files: [{ path: "src/main.rs", count: 2 }], matches: 2 }));
    await press(textButton(s.t("searchAgain")));
    expect(runs()).toHaveLength(2);
    expect(rows()).toEqual(["main.rs"]);
    expect(shell.all("ui-callout")).toEqual([]);
  });
});

describe("the summary row's actions", () => {
  it("Collapse all closes every open file, and is off while none is open", async () => {
    await enter("main");
    expect(button(s.t("collapseAll")).props.disabled).toBe(true);
    shell.event(list(), "activate", { key: "src/main.rs", index: 0 });
    await shell.settle();
    expect(rows()).toEqual(["main.rs", "3: let main = 1;", "README.md"]);
    expect(button(s.t("collapseAll")).props.disabled).toBe(false);
    await press(button(s.t("collapseAll")));
    expect(rows()).toEqual(["main.rs", "README.md"]);
    expect(button(s.t("collapseAll")).props.disabled).toBe(true);
  });

  it("Search again runs the query once more, and is off with no query", async () => {
    expect(button(s.t("searchAgain")).props.disabled).toBe(true);
    await enter("main");
    await press(button(s.t("searchAgain")));
    expect(runs().map((r) => r.query)).toEqual(["main", "main"]);
  });
});

describe("the option toggles", () => {
  it("are named in full, show their state, and search again at once", async () => {
    const items = options().props.items as { label: string; iconOnly: boolean }[];
    expect(items.map((i) => [i.label, i.iconOnly])).toEqual([[s.t("matchCase"), true], [s.t("regex"), true]]);
    await toggle("case");
    expect(runs()).toEqual([]);
    expect(pressed()).toEqual([["case", true], ["regex", false]]);
    await enter("x");
    await toggle("regex");
    expect(runs().at(-1)).toEqual({ query: "x", regex: true, caseSensitive: true });
    await toggle("unknown");
    expect(runs()).toHaveLength(2);
  });

  it("answer Alt C and Alt R from anywhere in the side", async () => {
    const side = shell.find("ui-stack", (n) => Array.isArray(n.props.keys) && (n.props.keys as string[]).includes("Alt+C"));
    await enter("x");
    await press(side, "key", { name: "Alt+C", mods: { ctrl: false, shift: false, alt: true, meta: false } });
    await press(side, "key", { name: "Alt+R", mods: { ctrl: false, shift: false, alt: true, meta: false } });
    expect(pressed()).toEqual([["case", true], ["regex", true]]);
    expect(runs().at(-1)).toEqual({ query: "x", regex: true, caseSensitive: true });
  });
});
