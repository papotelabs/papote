// @vitest-environment jsdom
// The log widget's frames (wiki: Log widget, "Find and filter", "Commands"): a `clear` followed in
// the same frame by more lines than were held is still seen as a clear (the buffer's epoch), so
// the kept selection goes; and another `ansi` indexes find again over the text as now shown.

import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { LOG_ROW_ALL } from "../src/log/look";
import { frames, mountLog, stubLogDom } from "./logNodeHarness";

let dispose: (() => void) | undefined;
beforeAll(stubLogDom);
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

const lines = (...texts: string[]) => ({ lines: texts.map((text) => ({ text })) });

describe("the log widget's frames", () => {
  it("drops the kept selection on a clear followed by more lines than were held", async () => {
    const log = mountLog("frames-clear", { log: "out" });
    dispose = log.dispose;
    log.command("append", lines("a", "b", "c"));
    await frames();
    log.command("select", { from: 1, to: 3 });
    await frames();
    expect(log.root.getElementsByClassName(LOG_ROW_ALL).length).toBeGreaterThan(0);

    log.command("clear");
    log.command("append", lines("1", "2", "3", "4", "5"));
    await frames();
    expect(log.root.getElementsByClassName(LOG_ROW_ALL)).toHaveLength(0);
  });

  it("gives the filter the whole-word option find has", async () => {
    const log = mountLog("frames-word", { log: "out", toolbar: ["filter"] });
    dispose = log.dispose;
    log.command("append", lines("cat", "concatenate"));
    const field = log.root.querySelector<HTMLInputElement>("[data-log-filter]");
    if (!field) throw new Error("no filter field");
    field.value = "cat";
    field.dispatchEvent(new Event("input", { bubbles: true }));
    await new Promise((r) => setTimeout(r, 200)); // the filter's typing delay
    await frames();
    const toggle = log.root.querySelector<HTMLButtonElement>("[data-log-filter-option='wholeWord']");
    expect(toggle?.getAttribute("aria-label")).toBe("Whole word");
    toggle?.click();
    await frames();
    expect(toggle?.getAttribute("aria-pressed")).toBe("true");
    expect(log.root.querySelector("[data-log-shown]")?.textContent).toMatch(/^1/);
  });

  it("finds again over the shown text when ansi changes", async () => {
    const log = mountLog("frames-ansi", { log: "out", ansi: true, toolbar: ["find"] });
    dispose = log.dispose;
    // With ansi on, ESC [ 2 K erases "progress 10%"; with it off, the escape is only dropped.
    log.command("append", lines("progress 10%\x1b[2Kprogress 20%"));
    log.command("find.open", { query: "10%" });
    await frames();
    const count = () => log.root.querySelector("[data-log-find-count]")?.textContent ?? "";
    expect(count()).toBe("No matches");

    log.setProp("ansi", false);
    await frames();
    expect(count()).toMatch(/1/);
  });
});
