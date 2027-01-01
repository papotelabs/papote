// The Search side's input in the tab view (views/searchSide.ts, sideTabs.ts, tab.ts): a click on a
// line opens the file there as a click on a file does in the Explorer, a click on a file's row shows
// or hides its lines, Ctrl ⇧ F and an address's
// `search` put the focus in the field (a tab picked does not), the start page goes as soon as a
// search runs, and the field's buttons stay level with the input while it shows an error.

import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { answerWith, button, enter, field, hold, list, press, rows, s, shell, start, stop, texts } from "./searchHarness.ts";

beforeEach(start);

afterEach(async () => {
  try {
    expect(shell.refused).toEqual([]);
  } finally {
    await stop();
  }
});

const LINE = "src/main.rs\u00003";
const chips = () => shell.all("ui-chip").map((n) => String(n.props.label));
const navigations = () => shell.messages.filter((m) => (m as { t: string }).t === "navigate") as { path?: string[]; query?: Record<string, string> }[];
const fieldRow = () => shell.find("ui-row", (n) => n.children.includes(field().id));
const tab = (key: string) => shell.event(shell.find("ui-tabs"), "select", { key });
const action = (name: string) => shell.post({ t: "view-event", name: "action", data: { action: name } });

/** The shell's list says row `key` was selected, `via` how, with `mods` held. */
function select(key: string, via: "click" | "key", mods: { ctrl?: boolean; shift?: boolean } = {}): void {
  shell.event(list(), "select", { key, index: 1, via, mods: { ctrl: false, shift: false, alt: false, ...mods }, selected: [key] });
}

async function openMain(): Promise<void> {
  await enter("main");
  shell.event(list(), "toggle", { key: "src/main.rs", index: 0, expanded: true });
  await shell.settle();
  expect(rows()).toEqual(["main.rs", "3: let main = 1;", "README.md"]);
}

describe("a click in the results", () => {
  it("opens the file at the line on a plain click on a line row", async () => {
    await openMain();
    select(LINE, "click");
    await shell.settle();
    expect(navigations().at(-1)).toMatchObject({ path: ["src", "main.rs"], query: { line: "3" } });
  });

  it("shows and hides a file's lines on a plain click on its row, which opens nothing", async () => {
    await enter("main");
    const before = navigations().length;
    select("README.md", "click");
    await shell.settle();
    expect(rows()).toEqual(["main.rs", "README.md", "3: let main = 1;"]);
    expect(shell.find("ui-list-item", (n) => n.props.key === "README.md").props.expanded).toBe(true);
    expect(button(s.t("collapseAll")).props.disabled).toBe(false);
    select("README.md", "click");
    await shell.settle();
    expect(rows()).toEqual(["main.rs", "README.md"]);
    expect(navigations()).toHaveLength(before);
  });

  it("only selects with the arrows, or with Ctrl or Shift held", async () => {
    await openMain();
    const before = navigations().length;
    select("src/main.rs", "key");
    select("src/main.rs", "click", { ctrl: true });
    select(LINE, "key");
    select(LINE, "click", { ctrl: true });
    select(LINE, "click", { shift: true });
    await shell.settle();
    expect(navigations()).toHaveLength(before);
    expect(rows()).toEqual(["main.rs", "3: let main = 1;", "README.md"]);
  });
});

describe("the focus in the field", () => {
  it("is not asked for when the Search tab is picked", () => {
    expect(field().props.autoFocus).toBeUndefined();
  });

  it("goes to the field on Ctrl Shift F, from the Explorer or with the side already shown, keeping the query", async () => {
    await enter("main");
    action("search-files");
    await shell.settle();
    expect(field().props).toMatchObject({ autoFocus: true, value: "main" });
    tab("explorer");
    await shell.settle();
    tab("search");
    await shell.settle();
    expect(field().props.autoFocus).toBeUndefined();
    tab("explorer");
    await shell.settle();
    action("search-files");
    await shell.settle();
    expect(field().props).toMatchObject({ autoFocus: true, value: "main" });
    expect(rows()).toEqual(["main.rs", "README.md"]);
  });

  it("goes to the field when the address says what to search", async () => {
    tab("explorer");
    await shell.settle();
    shell.post({ t: "context", context: { tab: "files", path: [], query: { search: "main" } } });
    for (let i = 0; i < 3; i++) await shell.settle();
    expect(field().props).toMatchObject({ autoFocus: true, value: "main" });
    expect(rows()).toEqual(["main.rs", "README.md"]);
  });
});

describe("the start page", () => {
  it("goes as soon as a search runs, leaving the spinner alone in the summary row", async () => {
    await enter("alpha");
    await press(button(s.t("clearSearch")));
    expect(chips()).toEqual(["alpha"]);
    const late = hold();
    answerWith(() => late.promise);
    await enter("main");
    expect(shell.all("ui-empty")).toEqual([]);
    expect(chips()).toEqual([]);
    expect(texts()).not.toContain(s.t("searchRecent"));
    expect(shell.all("ui-spinner").map((n) => n.props.label)).toEqual([s.t("searching")]);
    late.resolve({ files: [{ path: "a.rs", count: 1 }], matches: 1 });
    await shell.settle();
    expect(rows()).toEqual(["a.rs"]);
    expect(shell.all("ui-spinner")).toEqual([]);
  });
});

describe("a refused regular expression", () => {
  it("keeps the clear button and the options level with the input, not with its error", async () => {
    expect(fieldRow().props.align).toBe("center");
    await press(shell.find("ui-toolbar"), "press", { key: "regex" });
    answerWith(({ query }) => (query === "(" ? Promise.reject(new Error("invalid regex: error: unclosed group")) : { files: [], matches: 0 }));
    await enter("(");
    expect(field().props.error).toBe(s.t("regexInvalid", { reason: "unclosed group" }));
    expect(fieldRow().props.align).toBe("start");
    await enter("a");
    expect(fieldRow().props.align).toBe("center");
    // No match: the empty state names it with the search icon.
    expect(shell.find("ui-empty").props.icon).toBe("search");
  });
});
