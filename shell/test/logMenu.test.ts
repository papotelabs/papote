// The log's right-click menu (wiki: Log widget, "Selection and copy"): Copy, Copy all (the shown
// lines while filtered), Select all, Copy line, and Open link and Copy link only over a link.

import { describe, expect, it } from "vitest";
import { logMenuEntries, type LogMenuFacts } from "../src/log/logMenu";
import { SEPARATOR } from "../src/ui/lib/contextMenu";

const noop = () => undefined;
const run = { copy: noop, copyAll: noop, selectAll: noop, copyLine: noop, openLink: noop, copyLink: noop };
const facts = (over: Partial<LogMenuFacts> = {}): LogMenuFacts => ({ selection: false, shown: null, held: 10, line: 3, link: false, locale: "en", ...over });
const ids = (f: LogMenuFacts) => logMenuEntries(f, run, false).map((e) => (e === SEPARATOR ? "-" : e.id));
const entry = (f: LogMenuFacts, id: string) => logMenuEntries(f, run, false).find((e) => e !== SEPARATOR && e.id === id) as { label: string; disabled?: boolean } | undefined;

describe("log context menu", () => {
  it("offers the copy entries, and the link's only over a link", () => {
    expect(ids(facts())).toEqual(["log-copy", "log-copy-all", "log-select-all", "log-copy-line"]);
    expect(ids(facts({ link: true }))).toEqual(["log-copy", "log-copy-all", "log-select-all", "log-copy-line", "-", "log-open-link", "log-copy-link"]);
  });

  it("disables what has nothing to act on", () => {
    expect(entry(facts(), "log-copy")?.disabled).toBe(true);
    expect(entry(facts({ selection: true }), "log-copy")?.disabled).toBe(false);
    expect(entry(facts({ line: null }), "log-copy-line")?.disabled).toBe(true);
    expect(entry(facts({ held: 0 }), "log-copy-all")?.disabled).toBe(true);
  });

  it("names the shown lines while filtered", () => {
    expect(entry(facts(), "log-copy-all")?.label).toBe("Copy all");
    expect(entry(facts({ shown: 44 }), "log-copy-all")?.label).toContain("44");
  });
});
