// The header search's pure rules: how a title matches, what each kind found and its chip, and the
// list (keys/searchLayout.ts): Recent and a few commands on an empty field, Best match then up to
// three rows a kind, narrowed lists, nothing found, and a late answer that never moves what is shown.

import { describe, expect, it } from "vitest";
import { allCount, chipCount, kindsIn, localKind, remoteKind } from "../src/keys/kindResults";
import type { SourceState } from "../src/keys/paletteSearch";
import { COMMANDS, CONVERSATIONS, SETTINGS, WORKSPACES, kindList, nextKind, snippetOf, type Hit, type Kind, type KindResults } from "../src/keys/searchHits";
import { CLEAR_RECENT, EMPTY_LAYOUT, buildLayout, defaultRow, mergeStable, rowsOf, type LayoutInput } from "../src/keys/searchLayout";
import { RANK_ELSEWHERE, RANK_EXACT, RANK_INSIDE, RANK_PREFIX, RANK_WORD, firstMark, titleRank } from "../src/keys/searchRank";
import { conversationHit, readConversationAnswer, resultHits } from "../src/keys/searchSources";

const FILES = "files.files";
const KINDS: Kind[] = [
  { id: COMMANDS, label: "Commands", icon: null },
  { id: CONVERSATIONS, label: "Conversations", icon: null },
  { id: FILES, label: "Files", icon: "file" },
  { id: SETTINGS, label: "Settings", icon: "settings" },
];

function hit(kind: string, id: string, rank: number, over: Partial<Hit> = {}): Hit {
  return {
    key: `${kind}\n${id}`, kind, title: id, mark: null, rank, detail: null, snippet: null, icon: null, state: null, when: null, keys: null,
    secondary: false, ref: kind === CONVERSATIONS ? { type: "conversation", id, workspace: "dev" } : { type: "command", command: id }, ...over,
  };
}
const ready = (kind: string, hits: Hit[], total = hits.length): KindResults => ({ kind, status: "ready", hits, total });
const waiting = (kind: string): KindResults => ({ kind, status: "waiting", hits: [], total: 0 });
const input = (over: Partial<LayoutInput>): LayoutInput => ({ query: "wt", narrowed: null, kinds: KINDS, results: new Map(), recent: [], ask: null, ...over });
const results = (...list: KindResults[]) => new Map(list.map((r) => [r.kind, r]));
const keys = (hits: readonly Hit[]) => hits.map((h) => h.key.split("\n")[1]);

describe("titleRank", () => {
  it("ranks exact, prefix, word start, inside, and elsewhere, accents and case aside", () => {
    expect(titleRank("Worktree", "worktree")).toEqual({ rank: RANK_EXACT, mark: { start: 0, end: 8 } });
    expect(titleRank("Worktree preview", "work").rank).toBe(RANK_PREFIX);
    expect(titleRank("End a worktree", "work")).toEqual({ rank: RANK_WORD, mark: { start: 6, end: 10 } });
    expect(titleRank("conversationWorktree.ts", "worktree").rank).toBe(RANK_WORD);
    expect(titleRank("network", "work").rank).toBe(RANK_INSIDE);
    expect(titleRank("Préférences", "prefe").rank).toBe(RANK_PREFIX);
    expect(titleRank("tree of work", "work tree").rank).toBe(RANK_INSIDE);
    expect(titleRank("Prepush rules", "worktree")).toEqual({ rank: RANK_ELSEWHERE, mark: null });
    expect(titleRank("anything", "  ").rank).toBe(RANK_ELSEWHERE);
  });

  it("marks the query's first place in a text, case and accents aside", () => {
    expect(firstMark("…a conversation is for the person: conversations", "CONV")).toEqual({ start: 3, end: 7 });
    expect(firstMark("Préférences", "prefe")).toEqual({ start: 0, end: 5 });
    expect(firstMark("nothing here", "zz")).toBeNull();
    expect(firstMark("anything", " ")).toBeNull();
  });
});

describe("rows", () => {
  const found = { id: "c1", title: "Worktree preview", workspace: "dev", state: "your-turn" as const, when: 1, detail: "Assistant · Demo" };
  const snippet = { text: "…never the main worktree.", start: 16, end: 24 };

  it("shows a conversation found by its title with who it is with, and one found in a message with the message", () => {
    expect(conversationHit({ ...found, snippet }, "worktree")).toMatchObject({ snippet: null, detail: "Assistant · Demo", rank: RANK_PREFIX, state: "your-turn", when: 1 });
    expect(conversationHit({ ...found, title: "Prepush rules", snippet }, "worktree")).toMatchObject({ snippet, rank: RANK_ELSEWHERE });
  });

  it("marks the query in a provider row's detail", () => {
    const answer = { provider: FILES, more: 0, results: [
      { key: "k", id: "w", provider: FILES, plugin: "wiki", group: "Wiki", title: "Conversations", detail: "features · What a conversation is", icon: null, target: "t", action: null, score: 0, secondary: false, shortcut: null },
      { key: "n", id: "n", provider: FILES, plugin: "wiki", group: "Wiki", title: "Other", detail: null, icon: null, target: "t", action: null, score: 0, secondary: false, shortcut: null },
    ] };
    expect(resultHits(answer, FILES, "conv", null).map((h) => h.detailMark)).toEqual([{ start: 18, end: 22 }, null]);
  });
});

describe("kinds", () => {
  it("lists Commands, Workspaces, Conversations, each provider, then Settings, and Tab wraps through All", () => {
    const label = (id: string) => id.toUpperCase();
    expect(kindList([{ key: FILES, title: "Files", icon: "file" }], label).map((k) => k.id)).toEqual([COMMANDS, WORKSPACES, CONVERSATIONS, FILES, SETTINGS]);
    expect(kindList([], label).map((k) => k.label)).toEqual(["COMMANDS", "WORKSPACES", "CONVERSATIONS", "SETTINGS"]);
    const ids = ["a", "b"];
    expect(nextKind(ids, null, 1)).toBe("a");
    expect(nextKind(ids, "b", 1)).toBeNull();
    expect(nextKind(ids, null, -1)).toBe("b");
    expect(nextKind(ids, "gone", 1)).toBe("a");
  });

  it("keeps a snippet's mark only where it holds in its text", () => {
    expect(snippetOf({ text: "abc", start: 1, end: 2 })).toEqual({ text: "abc", start: 1, end: 2 });
    expect(snippetOf({ text: "abc", start: 2, end: 9 })).toEqual({ text: "abc", start: 0, end: 0 });
    expect(snippetOf(null)).toBeNull();
  });

  it("reads a remote source only for the text it was asked, and says what each chip shows", () => {
    const state = (over: Partial<SourceState<number>>): SourceState<number> => ({
      provider: { key: FILES, plugin: "files", title: "Files" }, text: "wt", limit: 8, seq: 1, status: "answered", answer: 2, late: false, ...over,
    });
    const read = (n: number) => ({ hits: [hit(FILES, "a", 1)], total: n });
    expect(remoteKind(FILES, state({}), "wt", true, read)).toMatchObject({ status: "ready", total: 2 });
    expect(remoteKind(FILES, state({}), "other", true, read).status).toBe("idle");
    expect(remoteKind(FILES, state({}), "wt", false, read).status).toBe("offline");
    expect(remoteKind(FILES, undefined, "", true, read).status).toBe("ready");
    expect(remoteKind(FILES, state({ status: "timeout", answer: null }), "wt", true, read).status).toBe("timeout");
    expect(remoteKind(FILES, state({ answer: null }), "wt", true, read).status).toBe("failed");
    // Asked again, the same text keeps what it found, whether the new ask waits or failed.
    expect(remoteKind(FILES, state({ status: "waiting" }), "wt", true, read)).toMatchObject({ status: "waiting", total: 2, hits: [{ title: "a" }] });
    expect(remoteKind(FILES, state({ status: "failed" }), "wt", true, read)).toMatchObject({ status: "failed", total: 2 });
    expect(chipCount(ready(FILES, [], 31), "wt")).toEqual({ count: 31, atLeast: false, waiting: false, empty: false, missing: null });
    expect(chipCount(waiting(FILES), "wt")).toEqual({ count: null, atLeast: false, waiting: true, empty: false, missing: null });
    expect(chipCount({ kind: FILES, status: "waiting", hits: [], total: 32 }, "wt")).toMatchObject({ count: 32, waiting: true });
    expect(chipCount({ kind: FILES, status: "failed", hits: [], total: 32 }, "wt")).toMatchObject({ count: 32, empty: false, missing: null });
    // Nothing: no "0", dimmed.
    expect(chipCount(ready(FILES, []), "wt")).toEqual({ count: null, atLeast: false, waiting: false, empty: true, missing: null });
    expect(chipCount({ kind: FILES, status: "timeout", hits: [], total: 0 }, "wt")).toMatchObject({ empty: true, missing: "timeout" });
    expect(chipCount({ kind: FILES, status: "failed", hits: [], total: 0 }, "wt").missing).toBe("failed");
    expect(chipCount({ kind: FILES, status: "offline", hits: [], total: 0 }, "wt")).toMatchObject({ empty: true, missing: null });
    expect(chipCount(ready(FILES, [], 3), "").count).toBeNull();
    const map = results(ready(COMMANDS, [], 2), waiting(FILES), ready(SETTINGS, [], 1));
    expect(allCount(KINDS, map, "wt")).toEqual({ count: 3, atLeast: false, waiting: true, empty: false, missing: null });
    // A count that is only a lower bound stays one, alone and in All's sum; nothing found is no bound.
    expect(chipCount({ ...ready(CONVERSATIONS, [], 252), partial: true }, "wt")).toMatchObject({ count: 252, atLeast: true });
    expect(chipCount({ ...ready(CONVERSATIONS, []), partial: true }, "wt")).toMatchObject({ count: null, atLeast: false, empty: true });
    expect(allCount(KINDS, results(ready(COMMANDS, [], 2), { ...ready(CONVERSATIONS, [], 252), partial: true }), "wt")).toMatchObject({ count: 254, atLeast: true });
    expect(allCount(KINDS, results(ready(COMMANDS, [], 2), { kind: FILES, status: "failed", hits: [], total: 5 }), "wt").count).toBe(7);
    expect(kindsIn(KINDS, map, "waiting").map((k) => k.id)).toEqual([FILES]);
    expect(localKind(SETTINGS, [hit(SETTINGS, "x", 0), hit(SETTINGS, "y", 0, { secondary: true })]).total).toBe(1);
  });
});

describe("buildLayout", () => {
  it("shows Recent then the first commands on an empty field, and Recent of the kind narrowed to", () => {
    const commands = ready(COMMANDS, ["a", "b", "c", "d", "e"].map((id) => hit(COMMANDS, id, RANK_ELSEWHERE)));
    const recent = [hit(CONVERSATIONS, "r1", RANK_ELSEWHERE), hit(FILES, "r2", RANK_ELSEWHERE)];
    const all = buildLayout(input({ query: " ", results: results(commands), recent }));
    // Recent's Clear is its first option, never the default row.
    expect(all.sections.map((s) => [s.type, keys(s.hits), s.showAll])).toEqual([["recent", ["clear", "r1", "r2"], null], ["commands", ["a", "b", "c", "d"], 5]]);
    expect(all.sections[0]?.hits[0]).toBe(CLEAR_RECENT);
    expect(defaultRow(all)?.key).toBe(`${CONVERSATIONS}\nr1`);
    expect(buildLayout(input({ query: "", narrowed: FILES, results: results(commands), recent })).sections.map((s) => keys(s.hits))).toEqual([["clear", "r2"]]);
    expect(buildLayout(input({ query: "", results: results(commands) })).sections.map((s) => s.type)).toEqual(["commands"]);
    // A command Recent shows is not listed again under Commands: one row per thing.
    const ran = buildLayout(input({ query: "", results: results(commands), recent: [hit(COMMANDS, "a", RANK_ELSEWHERE, { when: 5 }), ...recent] }));
    expect(ran.sections.map((s) => [s.type, keys(s.hits), s.showAll])).toEqual([["recent", ["clear", "a", "r1", "r2"], null], ["commands", ["b", "c", "d", "e"], 5]]);
    expect(new Set(rowsOf(ran).map((h) => h.key)).size).toBe(rowsOf(ran).length);
    expect(rowsOf(buildLayout(input({ query: "", narrowed: COMMANDS, results: results(commands) })))).toHaveLength(5);
  });

  it("puts the best title matches first whatever their kind, then three rows a kind with Show all", () => {
    const map = results(
      ready(COMMANDS, [hit(COMMANDS, "cmd", RANK_INSIDE)]),
      ready(CONVERSATIONS, ["c1", "c2", "c3", "c4", "c5"].map((id, i) => hit(CONVERSATIONS, id, i === 0 ? RANK_PREFIX : RANK_ELSEWHERE)), 6),
      ready(FILES, [hit(FILES, "f1", RANK_WORD), hit(FILES, "f2", RANK_EXACT), hit(FILES, "find", RANK_ELSEWHERE, { secondary: true })], 31),
      ready(SETTINGS, []),
    );
    const layout = buildLayout(input({ results: map }));
    expect(layout.settled).toBe(true);
    expect(layout.sections.map((s) => [s.type, keys(s.hits), s.showAll])).toEqual([
      ["best", ["f2", "c1", "f1"], null],
      ["kind", ["cmd"], null],
      ["kind", ["c2", "c3", "c4"], 6],
      // Every row of Files went to Best match: its heading stays, for "Show all 31".
      ["kind", [], 31],
    ]);
    expect(layout.sections.at(-1)?.kind).toBe(FILES);
    expect(defaultRow(layout)?.key).toBe(`${FILES}\nf2`);
  });

  it("says a Show all count that is only a lower bound, read from the answer (missing: exact)", () => {
    const raw = { results: [{ id: "c1", title: "wt", state: "done", lastActivity: 1, snippet: null }], total: 252 };
    expect(readConversationAnswer(raw, 8)?.partial).toBe(false);
    expect(readConversationAnswer({ ...raw, partial: true }, 8)?.partial).toBe(true);
    const many = ["c1", "c2", "c3", "c4"].map((id) => hit(CONVERSATIONS, id, RANK_ELSEWHERE));
    const layout = buildLayout(input({ results: results({ ...ready(CONVERSATIONS, many, 252), partial: true }) }));
    expect(layout.sections.map((s) => [keys(s.hits), s.showAll, s.atLeast])).toEqual([[["c1", "c2", "c3"], 252, true]]);
    // Every row shown, the count a lower bound: there may be more, so Show all stays.
    const few = buildLayout(input({ results: results({ ...ready(CONVERSATIONS, many.slice(0, 2), 2), partial: true }) }));
    expect(few.sections.map((s) => [s.showAll, s.atLeast])).toEqual([[2, true]]);
    expect(buildLayout(input({ results: results(ready(CONVERSATIONS, many.slice(0, 2), 2)) })).sections.map((s) => s.showAll)).toEqual([null]);
  });

  it("is not settled while a kind is still searched, and says nothing found once all answered", () => {
    const ask = hit("ask", "ask", RANK_ELSEWHERE, { secondary: true, ref: { type: "ask", text: "wt" } });
    const find = hit(FILES, "find", RANK_ELSEWHERE, { secondary: true });
    expect(buildLayout(input({ results: results(ready(COMMANDS, []), waiting(FILES)), ask })).settled).toBe(false);
    const none = buildLayout(input({ results: results(ready(COMMANDS, []), ready(FILES, [find], 0)), ask }));
    expect(none.sections.map((s) => [s.type, keys(s.hits)])).toEqual([["further", ["find", "ask"]]]);
    expect(defaultRow(none)?.key).toBe(`${FILES}\nfind`);
    const askOnly = buildLayout(input({ results: results(ready(COMMANDS, [])), ask }));
    expect(defaultRow(askOnly)).toBeNull();
  });

  it("narrowed to the conversations, splits title matches from message matches", () => {
    const map = results(ready(CONVERSATIONS, [hit(CONVERSATIONS, "t", RANK_WORD), hit(CONVERSATIONS, "m", RANK_ELSEWHERE, { snippet: { text: "x", start: 0, end: 1 } })]));
    const layout = buildLayout(input({ narrowed: CONVERSATIONS, results: map }));
    expect(layout.sections.map((s) => [s.type, s.count, keys(s.hits)])).toEqual([["title", 1, ["t"]], ["messages", 1, ["m"]]]);
  });

  it("narrowed to a provider, keeps its groups, its own titles when it names one", () => {
    const result = (id: string, group: string): Hit => hit(FILES, id, RANK_INSIDE, {
      secondary: group === "Search",
      ref: { type: "result", result: { key: id, id, provider: FILES, plugin: "files", group, title: id, detail: null, icon: null, target: "t", action: null, score: 0, secondary: group === "Search", shortcut: null } },
    });
    const layout = buildLayout(input({ narrowed: FILES, results: results(ready(FILES, [result("a", "Files"), result("s", "Search"), result("b", "Files")])) }));
    expect(layout.sections.map((s) => [s.group, keys(s.hits)])).toEqual([[null, ["a", "b"]], ["Search", ["s"]]]);
    expect(buildLayout(input({ narrowed: FILES, results: results(waiting(FILES)) })).sections).toEqual([]);
  });

  it("narrowed to a kind that did not answer, offers nothing to look further in; one with rows kept lists them", () => {
    const ask = hit("ask", "ask", RANK_ELSEWHERE, { secondary: true, ref: { type: "ask", text: "wt" } });
    for (const status of ["timeout", "failed"] as const) {
      const layout = buildLayout(input({ narrowed: FILES, results: results({ kind: FILES, status, hits: [], total: 0 }), ask }));
      expect(layout).toMatchObject({ settled: true, sections: [] });
    }
    const kept = buildLayout(input({ narrowed: FILES, results: results({ kind: FILES, status: "failed", hits: [hit(FILES, "a", RANK_INSIDE)], total: 32 }) }));
    expect(kept.sections.map((s) => keys(s.hits))).toEqual([["a"]]);
    // In All too, and in Best match.
    const all = buildLayout(input({ results: results(ready(COMMANDS, []), { kind: FILES, status: "waiting", hits: [hit(FILES, "a", RANK_PREFIX)], total: 4 }) }));
    expect(all.sections.map((s) => [s.type, keys(s.hits), s.showAll])).toEqual([["best", ["a"], null], ["kind", [], 4]]);
  });
});

describe("mergeStable", () => {
  it("keeps what is shown in place and puts a late kind below, Best match untouched", () => {
    const first = buildLayout(input({ results: results(ready(COMMANDS, [hit(COMMANDS, "cmd", RANK_INSIDE)]), waiting(FILES), ready(SETTINGS, [hit(SETTINGS, "s", RANK_ELSEWHERE)])) }));
    const late = buildLayout(input({ results: results(ready(COMMANDS, [hit(COMMANDS, "cmd", RANK_INSIDE)]), ready(FILES, [hit(FILES, "exact", RANK_EXACT)]), ready(SETTINGS, [hit(SETTINGS, "s", RANK_ELSEWHERE)])) }));
    // Alone, the late answer would take the first row.
    expect(defaultRow(late)?.key).toBe(`${FILES}\nexact`);
    const merged = mergeStable(first, late);
    expect(merged.sections.map((s) => [s.type, keys(s.hits)])).toEqual([["best", ["cmd"]], ["kind", ["s"]], ["kind", ["exact"]]]);
    expect(defaultRow(merged)?.key).toBe(`${COMMANDS}\ncmd`);
    expect(mergeStable(EMPTY_LAYOUT, late)).toEqual({ ...late, sections: late.sections });
  });

  it("takes a fresher copy of a row shown, drops one gone, and a new question replaces all", () => {
    const a = buildLayout(input({ results: results(ready(SETTINGS, [hit(SETTINGS, "a", RANK_ELSEWHERE), hit(SETTINGS, "b", RANK_ELSEWHERE)])) }));
    const b = buildLayout(input({ results: results(ready(SETTINGS, [hit(SETTINGS, "a", RANK_ELSEWHERE, { detail: "late" }), hit(SETTINGS, "c", RANK_ELSEWHERE)])) }));
    const merged = mergeStable(a, b);
    expect(rowsOf(merged).map((h) => [h.title, h.detail])).toEqual([["a", "late"], ["c", null]]);
    const other = buildLayout(input({ query: "else", results: new Map() }));
    expect(mergeStable(a, other)).toBe(other);
  });

  it("keeps a row shown, the person's choice, while the results hold it, though the capped list no longer draws it", () => {
    const commands = ready(COMMANDS, [hit(COMMANDS, "c1", RANK_INSIDE), ...["c2", "c3", "c4"].map((id) => hit(COMMANDS, id, RANK_ELSEWHERE))]);
    const first = buildLayout(input({ results: results(commands, waiting(FILES)) }));
    expect(first.sections.map((s) => [s.type, keys(s.hits)])).toEqual([["best", ["c1"]], ["kind", ["c2", "c3", "c4"]]]);
    // Better files come late: alone, Best match would take them, and Commands would draw c1 to c3.
    const files = ready(FILES, ["f1", "f2", "f3"].map((id) => hit(FILES, id, RANK_EXACT)));
    const late = buildLayout(input({ results: results(commands, files) }));
    expect(late.sections.find((s) => s.id === `kind:${COMMANDS}`)?.hits.map((x) => x.title)).toEqual(["c1", "c2", "c3"]);
    const merged = mergeStable(first, late);
    expect(merged.sections.map((s) => [s.type, keys(s.hits)])).toEqual([["best", ["c1"]], ["kind", ["c2", "c3", "c4"]], ["kind", ["f1", "f2", "f3"]]]);
    // A row the results no longer hold goes.
    const fewer = buildLayout(input({ results: results(ready(COMMANDS, commands.hits.slice(0, 3)), files) }));
    expect(keys(rowsOf(mergeStable(merged, fewer)))).not.toContain("c4");
  });

  it("puts rows that come late for a section shown at the end, in one continuing it, so no row moves", () => {
    const titles = [hit(CONVERSATIONS, "t1", RANK_ELSEWHERE)];
    const settings = ready(SETTINGS, [hit(SETTINGS, "s", RANK_ELSEWHERE)]);
    const first = buildLayout(input({ results: results(ready(CONVERSATIONS, titles), settings) }));
    const message = hit(CONVERSATIONS, "m", RANK_ELSEWHERE, { snippet: { text: "wt", start: 0, end: 2 } });
    const late = buildLayout(input({ results: results(ready(CONVERSATIONS, [...titles, message]), settings) }));
    const merged = mergeStable(first, late);
    const shown = keys(rowsOf(first));
    expect(keys(rowsOf(merged)).slice(0, shown.length)).toEqual(shown);
    expect(merged.sections.map((s) => [s.id, s.continues, keys(s.hits)])).toEqual([
      [`kind:${CONVERSATIONS}`, null, ["t1"]],
      [`kind:${SETTINGS}`, null, ["s"]],
      [`kind:${CONVERSATIONS}+1`, `kind:${CONVERSATIONS}`, ["m"]],
    ]);
    // It reads as its section's: the same kind, without a count or a "Show all" of its own.
    expect(merged.sections[2]).toMatchObject({ type: "kind", kind: CONVERSATIONS, count: null, showAll: null });
    // More rows of it later join it while it is last; a section above it gets a continuation of its own.
    const later = buildLayout(input({ results: results(ready(CONVERSATIONS, [...titles, message, hit(CONVERSATIONS, "m2", RANK_ELSEWHERE)]), ready(SETTINGS, [...settings.hits, hit(SETTINGS, "s2", RANK_ELSEWHERE)])) }));
    expect(mergeStable(merged, later).sections.map((s) => [s.id, keys(s.hits)])).toEqual([
      [`kind:${CONVERSATIONS}`, ["t1"]],
      [`kind:${SETTINGS}`, ["s"]],
      [`kind:${CONVERSATIONS}+1`, ["m", "m2"]],
      [`kind:${SETTINGS}+1`, ["s2"]],
    ]);
  });

  it("keeps a section that shows no row but a “Show all”, shown or new", () => {
    const files = ready(FILES, ["f1", "f2", "f3"].map((id) => hit(FILES, id, RANK_EXACT)), 10);
    const layout = buildLayout(input({ results: results(ready(COMMANDS, []), files) }));
    expect(layout.sections.map((s) => [s.type, keys(s.hits), s.showAll])).toEqual([["best", ["f1", "f2", "f3"], null], ["kind", [], 10]]);
    expect(mergeStable(layout, layout).sections).toEqual(layout.sections);
    // New to the late answer (the provider has more than it first said): its heading comes.
    const first = buildLayout(input({ results: results(ready(COMMANDS, []), { ...files, total: 3 }) }));
    expect(first.sections.map((s) => s.type)).toEqual(["best"]);
    expect(mergeStable(first, layout).sections).toEqual(layout.sections);
  });
});
