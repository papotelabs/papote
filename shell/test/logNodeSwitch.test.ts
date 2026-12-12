// @vitest-environment jsdom
// A `ui-log` node whose `log` prop names another log (wiki: Log widget, "The shape": find and
// filter state are kept per log): the widget drawn is the new log's, with its own find state, and
// the first log keeps its own for when the node names it again.

import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { logStore } from "../src/log/shared";
import { logKey } from "../src/log/store";
import { mountLog, stubLogDom } from "./logNodeHarness";

let dispose: (() => void) | undefined;
beforeAll(stubLogDom);
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

describe("a log node switched to another log", () => {
  it("draws the new log with its own find state and keeps the first log's", () => {
    const log = mountLog("switch", { log: "a", toolbar: ["find"] });
    dispose = log.dispose;
    log.command("find.open", { query: "boom" });
    expect(log.root.querySelector("[data-log-find-bar]")).not.toBeNull();

    log.setProp("log", "b");
    expect(logStore.get(logKey("switch", "p", "b"))?.ui?.find.open).toBe(false);
    expect(log.root.querySelector("[data-log-find-bar]")).toBeNull();
    expect(logStore.get(logKey("switch", "p", "a"))?.ui?.find.query).toBe("boom");

    log.setProp("log", "a");
    const field = log.root.querySelector<HTMLInputElement>("[data-log-find-query]");
    expect(field?.value).toBe("boom");
  });
});
