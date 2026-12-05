// The palette's `shell.search` calls: one per provider after a pause, stale answers dropped, a
// slow provider shown below once late, malformed results left out, groups in order.

import { describe, expect, it } from "vitest";
import { PaletteSearch, type ProviderRef } from "../src/keys/paletteSearch";
import { groupAnswers, readAnswer, type ProviderAnswer } from "../src/keys/searchResults";

const FILES: ProviderRef = { key: "files.search", plugin: "files", title: "Files" };
const WIKI: ProviderRef = { key: "wiki.pages", plugin: "wiki", title: "Wiki" };

function harness() {
  const timers: { fn: () => void; ms: number; live: boolean }[] = [];
  const calls: { provider: ProviderRef; seq: number; resolve: (v: unknown) => void; reject: (e: unknown) => void }[] = [];
  const shown: { answers: ProviderAnswer[]; pending: number }[] = [];
  const failures: string[] = [];
  const search = new PaletteSearch({
    call: (provider, params) => new Promise((resolve, reject) => { calls.push({ provider, seq: params.seq, resolve, reject }); }),
    setTimer: (fn, ms) => { const t = { fn, ms, live: true }; timers.push(t); return t; },
    clearTimer: (t) => { (t as { live: boolean }).live = false; },
    pauseMs: 120,
    timeoutMs: 1500,
    limit: 8,
    onChange: (answers, pending) => { shown.push({ answers, pending }); },
    onFailure: (p) => { failures.push(p.key); },
  });
  const fire = (ms: number) => {
    for (const t of timers.filter((x) => x.live && x.ms === ms)) {
      t.live = false;
      t.fn();
    }
  };
  const last = () => shown[shown.length - 1];
  return { search, calls, fire, last, failures };
}

const answer = (seq: number, ...ids: string[]) => ({ seq, results: ids.map((id) => ({ id, title: id, target: `file:${id}` })) });
const tick = () => new Promise((r) => setTimeout(r, 0));

describe("PaletteSearch", () => {
  it("asks every provider once the typing pauses, with a rising seq", async () => {
    const h = harness();
    h.search.query("re", [FILES, WIKI]);
    h.search.query("rest", [FILES, WIKI]);
    expect(h.calls).toHaveLength(0);
    h.fire(120);
    expect(h.calls.map((c) => [c.provider.key, c.seq])).toEqual([["files.search", 1], ["wiki.pages", 1]]);
    h.calls[1]?.resolve(answer(1, "w"));
    h.calls[0]?.resolve(answer(1, "f"));
    await tick();
    // Plugin order, not answer order.
    expect(h.last()?.answers.map((a) => a.provider)).toEqual(["files.search", "wiki.pages"]);
    expect(h.last()?.pending).toBe(0);
  });

  it("drops an answer for an older query", async () => {
    const h = harness();
    h.search.query("a", [FILES]);
    h.fire(120);
    h.search.query("ab", [FILES]);
    h.fire(120);
    h.calls[0]?.resolve(answer(1, "old"));
    await tick();
    expect(h.last()?.answers).toEqual([]);
    h.calls[1]?.resolve(answer(2, "new"));
    await tick();
    expect(h.last()?.answers[0]?.results.map((r) => r.id)).toEqual(["new"]);
  });

  it("stops waiting for a slow provider and puts its late answer below", async () => {
    const h = harness();
    h.search.query("x", [FILES, WIKI]);
    h.fire(120);
    h.calls[1]?.resolve(answer(1, "w"));
    await tick();
    expect(h.last()?.pending).toBe(1);
    h.fire(1500);
    expect(h.last()?.pending).toBe(0);
    h.calls[0]?.resolve(answer(1, "f"));
    await tick();
    expect(h.last()?.answers.map((a) => a.provider)).toEqual(["wiki.pages", "files.search"]);
  });

  it("skips a provider that fails or answers nonsense", async () => {
    const h = harness();
    h.search.query("x", [FILES, WIKI]);
    h.fire(120);
    h.calls[0]?.reject(new Error("boom"));
    h.calls[1]?.resolve({ nope: true });
    await tick();
    expect(h.failures).toEqual(["files.search", "wiki.pages"]);
    expect(h.last()?.answers).toEqual([]);
  });

  it("clears on an empty query and takes a late detail", async () => {
    const h = harness();
    h.search.query("x", [FILES]);
    h.fire(120);
    h.calls[0]?.resolve(answer(1, "find"));
    await tick();
    h.search.update("files", { seq: 1, id: "find", detail: "3 matches" });
    expect(h.last()?.answers[0]?.results[0]?.detail).toBe("3 matches");
    h.search.update("files", { seq: 0, id: "find", detail: "stale" });
    expect(h.last()?.answers[0]?.results[0]?.detail).toBe("3 matches");
    h.search.query("  ", [FILES]);
    expect(h.last()?.answers).toEqual([]);
  });
});

describe("search results", () => {
  it("keeps what follows the rules and leaves the rest out", () => {
    const raw = {
      seq: 3,
      more: 2,
      results: [
        { id: "a", title: "a.rs", target: "file:a.rs", score: 0.2 },
        { id: "a", title: "again", target: "file:a2.rs" },
        { id: "both", title: "both", target: "file:x", action: { route: "/w/dev" } },
        { id: "neither", title: "neither" },
        { title: "no id", target: "file:y" },
        { id: "find", title: "Find", group: "Search", action: { route: "/w/dev/files/a.rs?find=a" }, secondary: true, shortcut: "alt+enter", detail: { count: {} } },
        { id: "cmd", title: "Run", action: { command: "files.x", args: { n: 1 } } },
      ],
    };
    const a = readAnswer(raw, 3, 8, FILES);
    expect(a?.results.map((r) => r.id)).toEqual(["a", "find", "cmd"]);
    expect(a?.results[1]).toMatchObject({ group: "Search", secondary: true, shortcut: "Alt+Enter", detail: null });
    expect(a?.results[0]?.group).toBe("Files");
    expect(a?.more).toBe(2);
    expect(readAnswer(raw, 4, 8, FILES)).toBeNull();
    expect(readAnswer(raw, 3, 1, FILES)?.results.length).toBe(1);
  });

  it("groups by provider, then by first result, best score first, within the total", () => {
    const files = readAnswer({ seq: 1, results: [
      { id: "1", title: "low", target: "file:1", score: 0.1 },
      { id: "s", title: "Search", group: "Search", action: { route: "/w/dev/files?search=x" } },
      { id: "2", title: "high", target: "file:2", score: 0.9 },
    ] }, 1, 8, FILES);
    const wiki = readAnswer({ seq: 1, results: [{ id: "p", title: "page", target: "wiki:p" }] }, 1, 8, WIKI);
    if (!files || !wiki) throw new Error("unreadable");
    const groups = groupAnswers([files, wiki], 50);
    expect(groups.map((g) => g.title)).toEqual(["Files", "Search", "Wiki"]);
    expect(groups[0]?.results.map((r) => r.title)).toEqual(["high", "low"]);
    expect(groupAnswers([files, wiki], 2).flatMap((g) => g.results.map((r) => r.id))).toEqual(["2", "1"]);
  });
});
