// The header search's remote asks (keys/paletteSearch.ts): one per source after a pause, an older
// ask's answer dropped, a slow source given up on then taken late, a failed one skipped and asked
// again, a source not asked keeping what it had, one asked the same text again keeping its answer;
// and a provider's answer read as data.

import { describe, expect, it } from "vitest";
import { PaletteSearch, type ProviderRef, type SourceState } from "../src/keys/paletteSearch";
import { readAnswer, withDetail, type ProviderAnswer } from "../src/keys/searchResults";

const FILES: ProviderRef = { key: "files.files", plugin: "files", title: "Files" };
const WIKI: ProviderRef = { key: "wiki.pages", plugin: "wiki", title: "Wiki" };
const ask = (provider: ProviderRef, limit = 8) => ({ provider, limit });

function harness() {
  const timers: { fn: () => void; ms: number; live: boolean }[] = [];
  const calls: { provider: ProviderRef; seq: number; limit: number; resolve: (v: unknown) => void; reject: (e: unknown) => void }[] = [];
  const shown: SourceState<ProviderAnswer>[][] = [];
  const failures: string[] = [];
  const search = new PaletteSearch<ProviderAnswer>({
    call: (provider, params) => new Promise((resolve, reject) => { calls.push({ provider, seq: params.seq, limit: params.limit, resolve, reject }); }),
    read: readAnswer,
    setTimer: (fn, ms) => { const t = { fn, ms, live: true }; timers.push(t); return t; },
    clearTimer: (t) => { (t as { live: boolean }).live = false; },
    pauseMs: 120,
    timeoutMs: 1500,
    onChange: (states) => { shown.push(states); },
    onFailure: (p) => { failures.push(p.key); },
  });
  const fire = (ms: number) => {
    for (const t of timers.filter((x) => x.live && x.ms === ms)) {
      t.live = false;
      t.fn();
    }
  };
  const state = (key: string) => shown.at(-1)?.find((s) => s.provider.key === key);
  return { search, calls, fire, state, failures };
}

const answer = (seq: number, ...ids: string[]) => ({ seq, results: ids.map((id) => ({ id, title: id, target: `file:${id}` })) });
const settled = () => new Promise<void>((r) => { queueMicrotask(r); });

describe("PaletteSearch", () => {
  it("asks every source once the typing pauses, with a rising seq and its own limit", async () => {
    const h = harness();
    h.search.query("re", [ask(FILES), ask(WIKI)]);
    h.search.query("rest", [ask(FILES), ask(WIKI, 100)]);
    expect(h.calls).toHaveLength(0);
    expect(h.state("files.files")).toMatchObject({ status: "waiting", seq: 0, text: "rest" });
    h.fire(120);
    expect(h.calls.map((c) => [c.provider.key, c.seq, c.limit])).toEqual([["files.files", 1, 8], ["wiki.pages", 1, 100]]);
    h.calls[1]?.resolve(answer(1, "w"));
    await settled();
    expect(h.state("wiki.pages")).toMatchObject({ status: "answered", late: false });
    expect(h.state("files.files")?.status).toBe("waiting");
  });

  it("drops an answer for an older ask", async () => {
    const h = harness();
    h.search.query("a", [ask(FILES)]);
    h.fire(120);
    h.search.query("ab", [ask(FILES)]);
    h.fire(120);
    h.calls[0]?.resolve(answer(1, "old"));
    await settled();
    expect(h.state("files.files")).toMatchObject({ status: "waiting", text: "ab" });
    h.calls[1]?.resolve(answer(2, "new"));
    await settled();
    expect(h.state("files.files")?.answer?.results.map((r) => r.id)).toEqual(["new"]);
  });

  it("gives up on a slow source, takes its late answer marked late, and asks it again on retry", async () => {
    const h = harness();
    h.search.query("x", [ask(FILES), ask(WIKI)]);
    h.fire(120);
    h.fire(1500);
    expect(h.state("files.files")?.status).toBe("timeout");
    h.calls[0]?.resolve(answer(1, "f"));
    await settled();
    expect(h.state("files.files")).toMatchObject({ status: "answered", late: true });
    h.search.retry("wiki.pages");
    expect(h.calls.at(-1)).toMatchObject({ provider: WIKI, seq: 2 });
    h.search.retry("files.files");
    expect(h.calls).toHaveLength(3);
  });

  it("skips a source that fails or answers nonsense, and can ask it again", async () => {
    const h = harness();
    h.search.query("x", [ask(FILES), ask(WIKI)]);
    h.fire(120);
    h.calls[0]?.reject(new Error("boom"));
    h.calls[1]?.resolve({ nope: true });
    await settled();
    expect(h.failures).toEqual(["files.files", "wiki.pages"]);
    expect(h.state("files.files")?.status).toBe("failed");
    h.search.retry("files.files");
    expect(h.state("files.files")?.status).toBe("waiting");
  });

  it("keeps a source not asked, forgets one a cut pause never asked, and clears on an empty text", async () => {
    const h = harness();
    h.search.query("x", [ask(FILES), ask(WIKI)]);
    h.fire(120);
    h.calls[0]?.resolve(answer(1, "f"));
    await settled();
    h.search.query("y", [ask(FILES), ask(WIKI)]);
    h.search.query("y", [ask(FILES, 100)], true);
    expect(h.state("wiki.pages")).toBeUndefined();
    expect(h.calls.at(-1)).toMatchObject({ provider: FILES, limit: 100, seq: 2 });
    h.search.query("  ", []);
    expect(h.state("files.files")).toBeUndefined();
  });

  it("keeps the answer of the same text while it is asked again, and when that ask fails or times out; a new text has none", async () => {
    const h = harness();
    h.search.query("x", [ask(FILES)]);
    h.fire(120);
    h.calls[0]?.resolve(answer(1, "f1", "f2"));
    await settled();
    // Narrowed: more rows of the same text.
    h.search.query("x", [ask(FILES, 50)], true);
    expect(h.state("files.files")).toMatchObject({ status: "waiting", limit: 50 });
    expect(h.state("files.files")?.answer?.results.map((r) => r.id)).toEqual(["f1", "f2"]);
    h.calls[1]?.reject(new Error("limit 100 is not 1 to 50"));
    await settled();
    expect(h.state("files.files")?.status).toBe("failed");
    expect(h.state("files.files")?.answer?.results.map((r) => r.id)).toEqual(["f1", "f2"]);
    h.search.retry("files.files");
    h.fire(1500);
    expect(h.state("files.files")?.status).toBe("timeout");
    expect(h.state("files.files")?.answer?.results).toHaveLength(2);
    // Nonsense is a failure too: what was held stays.
    h.calls[2]?.resolve({ nope: true });
    await settled();
    expect(h.state("files.files")).toMatchObject({ status: "failed" });
    expect(h.state("files.files")?.answer?.results).toHaveLength(2);
    h.search.query("xy", [ask(FILES)]);
    expect(h.state("files.files")?.answer).toBeNull();
  });

  it("takes a late detail for its own ask only", async () => {
    const h = harness();
    h.search.query("x", [ask(FILES)]);
    h.fire(120);
    h.calls[0]?.resolve(answer(1, "find"));
    await settled();
    h.search.update("files", { seq: 1, id: "find", detail: "3 matches" }, withDetail);
    expect(h.state("files.files")?.answer?.results[0]?.detail).toBe("3 matches");
    h.search.update("files", { seq: 0, id: "find", detail: "stale" }, withDetail);
    h.search.update("files", { seq: 1, id: "nope", detail: "other" }, withDetail);
    h.search.update("files", "garbage", withDetail);
    expect(h.state("files.files")?.answer?.results[0]?.detail).toBe("3 matches");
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
    // The limit holds the rows that are not secondary: Files' "find" row comes on top of it.
    expect(readAnswer(raw, 3, 1, FILES)?.results.map((r) => r.id)).toEqual(["a", "find"]);
  });
});
