// The Search side's query (views/searchSide.ts) in the tab view: it searches 300 ms after the last
// key and at once on Enter, an empty field clears at once and drops the search running, an older
// answer never replaces a newer one, the file rows, the recent searches and the change of root.

import { afterEach, beforeEach, describe, expect, it } from "vitest";
import {
  answerWith, button, enter, field, hold, linesWith, list, options, postRoot, press, queries, row, rows, runs, s, shell, showRoot, start, stop, texts, timed, type,
} from "./searchHarness.ts";

beforeEach(start);

afterEach(async () => {
  try {
    expect(shell.refused).toEqual([]);
  } finally {
    await stop();
  }
});

const chips = () => shell.all("ui-chip").map((n) => String(n.props.label));

describe("searching as the person types", () => {
  it("searches 300 ms after the last key, not before, and Enter at once", async () => {
    await timed(async (advance) => {
      type("m");
      await advance(100);
      type("ma");
      await advance(299);
      expect(runs()).toEqual([]);
      await advance(1);
      expect(queries()).toEqual(["ma"]);
    });
    expect(rows()).toEqual(["main.rs", "README.md"]);
    expect(texts()).toContain(s.plural("matches", 3, { files: s.plural("files", 2) }));
    await timed(async (advance) => {
      type("mai");
      await advance(10);
      shell.event(field(), "submit", { value: "mai" });
      await advance(10);
      expect(queries()).toEqual(["ma", "mai"]);
      await advance(600);
    });
    expect(queries()).toEqual(["ma", "mai"]);
    expect(runs().at(-1)).toEqual({ query: "mai", regex: false, caseSensitive: false });
  });

  it("clears the results and the count at once when the field empties, and drops the search waiting", async () => {
    await enter("main");
    expect(rows()).toHaveLength(2);
    await timed(async (advance) => {
      type("mai");
      await advance(100);
      // Escape in a `search` field: the shell empties it and sends `input` with nothing.
      type("");
      await advance(600);
    });
    expect(queries()).toEqual(["main"]);
    expect(rows()).toEqual([]);
    expect(texts()).not.toContain(s.plural("matches", 3, { files: s.plural("files", 2) }));
    // Compact: in a short results pane, its words and the recent searches stay in view.
    expect(shell.find("ui-empty").props).toMatchObject({ title: s.t("searchStartTitle"), compact: true });
    expect(button(s.t("clearSearch")).props.disabled).toBe(true);
  });

  it("drops the answer of a search running when the field is cleared", async () => {
    const late = hold();
    answerWith(() => late.promise);
    await enter("main");
    // "Searching…" once: the spinner's label, drawn and announced; no text says it again.
    expect(shell.all("ui-spinner").map((n) => n.props.label)).toEqual([s.t("searching")]);
    expect(texts()).not.toContain(s.t("searching"));
    // A first search: the start page goes at once.
    expect(shell.all("ui-empty")).toEqual([]);
    await press(button(s.t("clearSearch")));
    expect(field().props.value).toBe("");
    expect(shell.all("ui-spinner")).toHaveLength(0);
    late.resolve({ files: [{ path: "late.rs", count: 1 }], matches: 1 });
    await shell.settle();
    expect(rows()).toEqual([]);
    expect(texts()).not.toContain(s.plural("matches", 1, { files: s.plural("files", 1) }));
  });

  it("never lets an older answer replace a newer one", async () => {
    const first = hold();
    answerWith(({ query }) => (query === "a" ? first.promise : { files: [{ path: "b.rs", count: 1 }], matches: 1 }));
    await enter("a");
    await enter("b");
    expect(rows()).toEqual(["b.rs"]);
    first.resolve({ files: [{ path: "a.rs", count: 1 }], matches: 1 });
    await shell.settle();
    expect(rows()).toEqual(["b.rs"]);
    const older = hold();
    answerWith(({ query }) => (query === "c" ? older.promise : { files: [{ path: "d.rs", count: 1 }], matches: 1 }));
    await enter("c");
    await enter("d");
    older.reject(new Error("disk on fire"));
    await shell.settle();
    expect(rows()).toEqual(["d.rs"]);
  });

  it("keeps the rows of the search before, dimmed, while a new one runs", async () => {
    await enter("main");
    const next = hold();
    answerWith(() => next.promise);
    await enter("mai");
    expect(rows()).toEqual(["main.rs", "README.md"]);
    expect(row("README.md").props.dim).toBe(true);
    next.resolve({ files: [{ path: "x/mai.rs", count: 1 }], matches: 1 });
    await shell.settle();
    expect(rows()).toEqual(["mai.rs"]);
    expect(row("x/mai.rs").props.dim).toBeUndefined();
  });

  it("never lists an older search's lines under the new results", async () => {
    await enter("main");
    const next = hold();
    const old = hold();
    answerWith(() => next.promise);
    linesWith(() => old.promise);
    await enter("mai");
    // A file of the dimmed rows is opened while the new search runs.
    shell.event(list(), "toggle", { key: "README.md", index: 1, expanded: true });
    await shell.settle();
    next.resolve({ files: [{ path: "README.md", count: 1 }], matches: 1 });
    await shell.settle();
    old.resolve({ path: "README.md", total: 1, matches: [{ line: 9, text: "old line" }] });
    await shell.settle();
    expect(rows()).toEqual(["README.md"]);
    linesWith(({ path }) => ({ path, total: 1, matches: [{ line: 4, text: "new line" }] }));
    shell.event(list(), "toggle", { key: "README.md", index: 0, expanded: true });
    await shell.settle();
    expect(rows()).toEqual(["README.md", s.t("searchLine", { line: 4, text: "new line" })]);
  });

  it("lists the lines of a file opened just before a new search that is refused", async () => {
    await enter("main");
    await press(options(), "press", { key: "regex" });
    const late = hold();
    linesWith(() => late.promise);
    shell.event(list(), "toggle", { key: "README.md", index: 1, expanded: true });
    await shell.settle();
    answerWith(() => {
      throw new Error("invalid regex: error: unclosed group");
    });
    await enter("(");
    late.resolve({ path: "README.md", total: 1, matches: [{ line: 4, text: "kept" }] });
    await shell.settle();
    expect(rows()).toEqual(["main.rs", "README.md", s.t("searchLine", { line: 4, text: "kept" })]);
  });
});

describe("the file rows", () => {
  it("show the file name first, then its folder dimmed and cut to what the name leaves, then its count", async () => {
    const long = "backend-a-turn-and-an-answer.md";
    answerWith(() => ({ files: [{ path: "plugins/files/backend/src/tests/search_tests.rs", count: 12 }, { path: "top.md", count: 1 }, { path: `docs/${long}`, count: 1 }], matches: 14 }));
    await enter("x");
    const file = row("plugins/files/backend/src/tests/search_tests.rs");
    expect(file.props).toMatchObject({ label: "search_tests.rs", depth: 0, expandable: true, expanded: false });
    const [folder, badge] = file.children.map((id) => shell.nodes.get(id)!);
    expect(folder?.tag).toBe("ui-text");
    expect(folder?.props).toMatchObject({ emphasis: "low" });
    expect(shell.text(folder!)).toBe("…src/tests");
    expect(shell.text(badge!)).toBe(s.count(12));
    expect(row("top.md").children.map((id) => shell.nodes.get(id)?.tag)).toEqual(["ui-badge"]);
    // A long name leaves no room: no folder, the name keeps the row.
    expect(row(`docs/${long}`).children.map((id) => shell.nodes.get(id)?.tag)).toEqual(["ui-badge"]);
  });
});

describe("recent searches", () => {
  it("keeps what Enter and an opened line searched, for this root, and searches one again when pressed", async () => {
    await enter("alpha");
    await timed(async (advance) => {
      type("main");
      await advance(300);
    });
    expect(queries()).toEqual(["alpha", "main"]);
    shell.event(list(), "toggle", { key: "src/main.rs", index: 0, expanded: true });
    await shell.settle();
    await press(button(s.t("clearSearch")));
    // Typed and searched, but neither Enter nor a line opened: not kept.
    expect(chips()).toEqual(["alpha"]);
    await timed(async (advance) => {
      type("main");
      await advance(300);
    });
    shell.event(list(), "toggle", { key: "src/main.rs", index: 0, expanded: true });
    await shell.settle();
    shell.event(list(), "activate", { key: "src/main.rs\u00003", index: 1 });
    await shell.settle();
    await press(button(s.t("clearSearch")));
    expect(texts()).toContain(s.t("searchRecent"));
    expect(chips()).toEqual(["main", "alpha"]);
    await press(shell.find("ui-chip", (n) => n.props.label === "alpha"));
    expect(field().props.value).toBe("alpha");
    expect(queries().at(-1)).toBe("alpha");
    expect(rows()).toEqual(["main.rs", "README.md"]);
  });

  it("shows another root's own, and searches the query again at the root shown", async () => {
    await enter("alpha");
    await press(button(s.t("clearSearch")));
    expect(chips()).toEqual(["alpha"]);
    await showRoot("fix-x");
    expect(chips()).toEqual([]);
    await enter("beta");
    await showRoot(null);
    expect(runs().at(-1)).toEqual({ query: "beta", regex: false, caseSensitive: false });
    await press(button(s.t("clearSearch")));
    expect(chips()).toEqual(["alpha"]);
  });

  it("takes the root's rows away at once when another is shown, before its answer", async () => {
    await enter("main");
    expect(rows()).toHaveLength(2);
    const there = hold();
    answerWith(() => there.promise);
    await showRoot("fix-x");
    expect(rows()).toEqual([]);
    there.resolve({ files: [{ path: "there.rs", count: 1 }], matches: 1 });
    await shell.settle();
    expect(rows()).toEqual(["there.rs"]);
  });

  it("drops the search waiting for its pause when the root changes, and runs it at once there", async () => {
    await timed(async (advance) => {
      type("gamma");
      await advance(50);
      postRoot("fix-x");
      // The switch's turns, well inside the pause.
      for (let i = 0; i < 10; i++) await advance(10);
      expect(runs()).toEqual([{ query: "gamma", regex: false, caseSensitive: false, folder: "fix-x" }]);
      await advance(600);
    });
    expect(runs()).toHaveLength(1);
  });
});
