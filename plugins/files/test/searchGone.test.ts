// A Search result whose file is gone from disk (views/searchSide.ts, searchModel.ts, trash.ts,
// filePane.ts), in the tab view: deleted from the Explorer, found gone when its lines are asked,
// or when it is opened, its results leave the list, the count follows, and a note says so with
// Search again; the pane says the file is no longer on disk, naming it once, with Close.

import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { enter, linesWith, list, rows, s, shell, start, stop, texts } from "./searchHarness.ts";

beforeEach(start);

afterEach(async () => {
  try {
    expect(shell.refused).toEqual([]);
  } finally {
    await stop();
  }
});

const gone = (path: string) => texts().includes(s.t("searchGone", { path }));
const summary = (matches: number, files: number) => texts().includes(s.plural("matches", matches, { files: s.plural("files", files) }));
const buttonText = (label: string) => shell.all("ui-button").find((n) => shell.text(n) === label);

async function post(message: unknown): Promise<void> {
  shell.post(message);
  await shell.settle();
}

describe("a search result whose file is gone from disk", () => {
  it("leaves the list when the Explorer deletes the file, the count following, with Search again", async () => {
    shell.handlers["file.trash"] = ({ path }) => ({ path, token: "t1" });
    await enter("main");
    expect(summary(3, 2)).toBe(true);
    await post({ t: "view-event", name: "action", data: { action: "delete", path: "src/main.rs" } });
    expect(rows()).toEqual(["README.md"]);
    expect(summary(1, 1)).toBe(true);
    expect(gone("src/main.rs")).toBe(true);
    expect(buttonText(s.t("searchAgain"))).toBeDefined();
  });

  it("leaves the list when its lines are asked and the file is not found; the last one gone leaves no result", async () => {
    linesWith(({ path }) => {
      throw new Error(`file not found: ${String(path)}`);
    });
    await enter("main");
    shell.event(list(), "toggle", { key: "README.md", expanded: true });
    await shell.settle();
    expect(rows()).toEqual(["main.rs"]);
    expect(summary(2, 1)).toBe(true);
    shell.event(list(), "toggle", { key: "src/main.rs", expanded: true });
    await shell.settle();
    expect(rows()).toEqual([]);
    expect(texts()).toContain(s.t("searchGone", { path: "src/main.rs" }));
    expect(shell.find("ui-empty").props.title).toBe(s.t("searchNoneTitle", { query: "main" }));
  });

  it("opened, the pane says it is no longer on disk, naming it once, with Close; and the result goes", async () => {
    shell.handlers["file.info"] = ({ path }) => {
      throw new Error(`file not found: ${String(path)}`);
    };
    await enter("main");
    await post({ t: "context", context: { tab: "files", path: ["src", "main.rs"], query: { line: "3" } } });
    shell.event(shell.find("ui-code-editor"), "error", { code: "error", message: "file not found: src/main.rs" });
    await shell.settle();
    const line = s.t("openGone", { path: "src/main.rs" });
    expect(texts()).toContain(line);
    expect(line.split("src/main.rs")).toHaveLength(2);
    expect(rows()).toEqual(["README.md"]);
    shell.event(shell.find("ui-button", (n) => shell.text(n) === s.t("closeTab")), "press", {});
    await shell.settle();
    expect(texts()).not.toContain(line);
  });
});
