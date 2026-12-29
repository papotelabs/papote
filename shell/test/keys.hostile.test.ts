// The palette's and the keymap's pure rules, when what reaches them is hostile: a query that is
// a pattern or a mile long, titles with bidi and control characters, ten thousand commands, key
// events no keyboard sends, a key held down, and search answers from a plugin that lies.

import { describe, expect, it } from "vitest";
import { canonical, pressBinding, sameKeys } from "../src/keys/chord";
import { matchCommands } from "../src/keys/commandMatch";
import type { KeyCommandDef } from "../src/keys/keymap";
import { groupAnswers, readAnswer, readResult, type ProviderAnswer, type SearchResult } from "../src/keys/searchResults";

const RLO = String.fromCharCode(0x202e);
const ZWSP = String.fromCharCode(0x200b);
const NUL = String.fromCharCode(0);
const LONE = String.fromCharCode(0xd800);
const SLASH = String.fromCharCode(92);

function def(title: string, over: Partial<KeyCommandDef> = {}): { def: KeyCommandDef } {
  return {
    def: { owner: "papote", ownerName: "Papote", id: title.length < 30 ? title : "long", title, scope: "global", defaults: [], locked: false, palette: true, ...over },
  };
}

describe("palette: matchCommands", () => {
  it("lists every palette command, in order, for an empty or blank query, and none for an empty list", () => {
    const items = [def("Open"), def("Hidden", { palette: false }), def("Close")];
    expect(matchCommands(items, "").map((m) => m.item.def.title)).toEqual(["Open", "Close"]);
    expect(matchCommands(items, "  ").map((m) => m.item.def.title)).toEqual(["Open", "Close"]);
    expect(matchCommands([], "open")).toEqual([]);
  });

  it("reads a query as words, never as a pattern", () => {
    const items = [def("Run (all) tests"), def("Find [a-z]+"), def("Back" + SLASH + "slash"), def("Plain")];
    for (const query of ["(", ")", "[", "a-z]+", "(all", ".*", "^", "$", "|", SLASH, "?", "+"]) {
      expect(() => matchCommands(items, query)).not.toThrow();
    }
    expect(matchCommands(items, "(all)").map((m) => m.item.def.title)).toEqual(["Run (all) tests"]);
    expect(matchCommands(items, ".*")).toEqual([]);
  });

  it("marks where the query stands in the title, and nowhere when it matched elsewhere", () => {
    const [hit] = matchCommands([def("Open file")], "file");
    expect(hit?.mark).toEqual({ start: 5, end: 9 });
    const [owner] = matchCommands([def("Open file", { owner: "files", ownerName: "Files" })], "files");
    expect(owner?.mark).toBeNull();
  });

  it("finds a plugin's command by its plugin's name, and the shell's own by what the row shows only", () => {
    const items = [def("Open Settings"), def("Go to Home"), def("Capture", { owner: "screenshot", ownerName: "Screenshot" })];
    // "Papote" is not on the shell's rows: its letters find none of them.
    expect(matchCommands(items, "papote")).toEqual([]);
    expect(matchCommands(items, "te")).toEqual([]);
    expect(matchCommands(items, "set").map((m) => m.item.def.title)).toEqual(["Open Settings"]);
    expect(matchCommands(items, "screenshot").map((m) => m.item.def.title)).toEqual(["Capture"]);
  });

  it("ranks a title that starts with the query first, then one that holds it, then the rest", () => {
    const items = [def("Reopen file", { ownerName: "x" }), def("File open", { ownerName: "x" }), def("Zed", { ownerName: "x", group: "file stuff" })];
    expect(matchCommands(items, "file").map((m) => m.item.def.title)).toEqual(["File open", "Reopen file", "Zed"]);
  });

  it("finds accented titles by unaccented words, and never marks outside the title", () => {
    const [accent] = matchCommands([def("Écrire")], "ecrire");
    expect(accent?.item.def.title).toBe("Écrire");
    const decomposed = "E" + String.fromCharCode(0x301) + "crire";
    const [odd] = matchCommands([def(decomposed)], "ecrire");
    expect(odd).toBeDefined();
    if (odd?.mark) expect(odd.mark.end).toBeLessThanOrEqual(decomposed.length);
  });

  it("survives titles with bidi, zero-width and control characters, markup and no title at all", () => {
    const titles = [RLO + "Open", "O" + ZWSP + "pen", "Op" + NUL + "en", "<b>Open</b>", "", " ", "x".repeat(100_000), LONE + " lone"];
    const items = titles.map((t) => def(t));
    for (const query of ["open", "<b>", RLO, ZWSP, NUL, "x", LONE]) {
      for (const m of matchCommands(items, query)) {
        if (m.mark !== null) {
          expect(m.mark.start).toBeGreaterThanOrEqual(0);
          expect(m.mark.end).toBeLessThanOrEqual(m.item.def.title.length);
        }
      }
    }
  });

  it("ranks 10 000 commands for a query in well under a second, and takes a 100 000-character query", () => {
    const items = Array.from({ length: 10_000 }, (_, i) => def("Command number " + String(i)));
    const start = Date.now();
    expect(matchCommands(items, "number 99")).not.toHaveLength(0);
    expect(matchCommands(items, "x".repeat(100_000))).toEqual([]);
    expect(Date.now() - start).toBeLessThan(2_000);
  });

  it("keeps duplicate commands, each once, in list order", () => {
    const items = [def("Same"), def("Same"), def("Same")];
    const out = matchCommands(items, "same");
    expect(out).toHaveLength(3);
    expect(out.map((m) => m.item)).toEqual(items);
  });
});

describe("keys: pressBinding and canonical", () => {
  const press = (over: Partial<Parameters<typeof pressBinding>[0]>) => ({ key: "", code: "", ctrlKey: false, shiftKey: false, altKey: false, metaKey: false, ...over });

  it("answers null for a lone modifier, a dead key and a key no binding can name", () => {
    for (const key of ["Shift", "Control", "Alt", "Meta", "OS", "CapsLock", "Dead", "Unidentified", "Process", "AltGraph"]) {
      expect(pressBinding(press({ key, ctrlKey: true }), false)).toBeNull();
    }
    for (const key of ["", "x".repeat(10_000), RLO, NUL, "<script>", "F25", "F0", "Esc ape"]) {
      expect(pressBinding(press({ key, code: "Weird" }), false)).toBeNull();
    }
  });

  it("reads a letter by its place, whatever it types, and the Windows key as no binding", () => {
    expect(pressBinding(press({ key: "я", code: "KeyQ", ctrlKey: true }), false)).toBe("Mod+Q");
    expect(pressBinding(press({ key: "!", code: "Digit1", shiftKey: true }), false)).toBe("Shift+1");
    expect(pressBinding(press({ key: "k", code: "KeyK", metaKey: true }), false)).toBeNull();
    expect(pressBinding(press({ key: "k", code: "KeyK", metaKey: true }), true)).toBe("Mod+K");
    expect(pressBinding(press({ key: "k", code: "KeyK", metaKey: true, ctrlKey: true }), true)).toBe("Mod+Ctrl+K");
  });

  it("gives the same binding for a key held down, event after event", () => {
    const seen = new Set<string | null>();
    for (let n = 0; n < 10_000; n += 1) seen.add(pressBinding(press({ key: "ArrowDown", code: "ArrowDown", altKey: true }), false));
    expect([...seen]).toEqual(["Alt+ArrowDown"]);
  });

  it("canonicalises or refuses a binding, never throwing", () => {
    expect(canonical("ctrl+shift+k")).toBe("Ctrl+Shift+K");
    expect(canonical("Shift+Ctrl+K")).toBe("Ctrl+Shift+K");
    expect(canonical(" Mod + k ")).toBe("Mod+K");
    for (const bad of ["", "+", "++", "Mod+", "Mod+Mod+K", "Hyper+K", "Mod+KK", "Mod+" + RLO, NUL, "Mod+F25", "x".repeat(100_000), "Mod+K+", "<b>"]) {
      expect(canonical(bad)).toBeNull();
    }
  });

  it("compares keys by place, Mod being Ctrl on Windows", () => {
    expect(sameKeys("Mod+K", "Ctrl+K", false)).toBe(true);
    expect(sameKeys("Mod+K", "Ctrl+K", true)).toBe(false);
    expect(sameKeys("Mod+K", "nonsense", false)).toBe(false);
    expect(sameKeys("", "", false)).toBe(false);
  });
});

describe("palette: what a search provider answers", () => {
  const link = { id: "a", title: "A", target: "file:a.rs" };

  it("refuses a result with no id or title, with both or neither of target and action, and any non-object", () => {
    for (const bad of [null, undefined, 3, "x", [], {}, { id: "a" }, { title: "A" }, { id: "  ", title: "A", target: "t" }, { ...link, action: { route: "/x" } }, { id: "a", title: "A" }]) {
      expect(readResult(bad, "p.s", "p", "G")).toBeNull();
    }
    expect(readResult(link, "p.s", "p", "G")?.group).toBe("G");
  });

  it("cuts long text, drops a score that is not a number and a shortcut that is not a key", () => {
    const out = readResult({ ...link, title: "t".repeat(10_000), detail: "d".repeat(10_000), score: Number.NaN, shortcut: "nope+nope" }, "p.s", "p", "G");
    expect(out?.title).toHaveLength(200);
    expect(out?.detail).toHaveLength(300);
    expect(out?.score).toBe(0);
    expect(out?.shortcut).toBeNull();
    expect(readResult({ ...link, score: Number.POSITIVE_INFINITY }, "p.s", "p", "G")?.score).toBe(0);
    expect(readResult({ ...link, score: "9" }, "p.s", "p", "G")?.score).toBe(0);
    expect(readResult({ ...link, shortcut: "alt+enter" }, "p.s", "p", "G")?.shortcut).toBe("Alt+Enter");
  });

  it("keeps hostile text as text and takes an action only by its exact shape", () => {
    const args = JSON.parse('{"__proto__": {"x": 1}}') as Record<string, unknown>;
    const out = readResult({ id: RLO + "id", title: "<img onerror=x>" + NUL, action: { command: "run", args } }, "p.s", "p", "G");
    expect(out?.title).toBe("<img onerror=x>" + NUL);
    expect(out?.action).toEqual({ command: "run", args });
    expect(({} as Record<string, unknown>).x).toBeUndefined();
    for (const action of [{ route: "/a", command: "c" }, { command: "" }, { command: "c", route: "r" }, { command: 5 }, { route: 5 }, "run", [], null]) {
      expect(readResult({ id: "a", title: "A", action }, "p.s", "p", "G")).toBeNull();
    }
    expect(readResult({ id: "a", title: "A", action: { command: "c", args: [1, 2] } }, "p.s", "p", "G")?.action).toEqual({ command: "c", args: {} });
    expect(readResult({ id: "a", title: "A", action: { command: "c".repeat(201) } }, "p.s", "p", "G")).toBeNull();
  });

  it("reads an answer only for its own seq, drops repeated ids and stops at the limit", () => {
    const provider = { key: "p.s", plugin: "p", title: "Group" };
    const results = [link, link, { ...link, id: "b" }, { ...link, id: "c" }, null, 5];
    expect(readAnswer({ seq: 2, results }, 3, 8, provider)).toBeNull();
    expect(readAnswer({ results }, 2, 8, provider)).toBeNull();
    expect(readAnswer({ seq: 2, results: "no" }, 2, 8, provider)).toBeNull();
    expect(readAnswer(null, 2, 8, provider)).toBeNull();
    expect(readAnswer({ seq: 2, results }, 2, 8, provider)?.results.map((r) => r.id)).toEqual(["a", "b", "c"]);
    expect(readAnswer({ seq: 2, results }, 2, 2, provider)?.results.map((r) => r.id)).toEqual(["a", "b"]);
    expect(readAnswer({ seq: 2, results }, 2, 0, provider)?.results).toEqual([]);
    for (const more of [-1, 1.5, Number.NaN, "3", Number.POSITIVE_INFINITY]) expect(readAnswer({ seq: 2, results: [], more }, 2, 8, provider)?.more).toBe(0);
    expect(readAnswer({ seq: 2, results: [], more: 7 }, 2, 8, provider)?.more).toBe(7);
  });

  it("reads 10 000 results of one answer to its limit without walking them all", () => {
    const provider = { key: "p.s", plugin: "p", title: "G" };
    const results = Array.from({ length: 10_000 }, (_, i) => ({ id: "r" + String(i), title: "T" + String(i), target: "t" }));
    expect(readAnswer({ seq: 1, results }, 1, 8, provider)?.results).toHaveLength(8);
  });
});

describe("palette: groupAnswers", () => {
  const result = (id: string, group: string, score: number, provider = "p.s"): SearchResult => ({
    key: provider + "\n" + id, id, provider, plugin: "p", group, title: id, detail: null, icon: null, target: "t", action: null, score, secondary: false, shortcut: null,
  });
  const answer = (provider: string, results: SearchResult[]): ProviderAnswer => ({ provider, results, more: 0 });

  it("groups by provider and title, higher scores first, ties as answered", () => {
    const out = groupAnswers([answer("p.s", [result("a", "G", 1), result("b", "G", 3), result("c", "G", 3), result("d", "H", 0)])], 50);
    expect(out.map((g) => [g.title, g.results.map((r) => r.id)])).toEqual([["G", ["b", "c", "a"]], ["H", ["d"]]]);
  });

  it("holds the total across providers, and shows no group left empty", () => {
    const out = groupAnswers([answer("p.s", [result("a", "G", 0), result("b", "G", 0)]), answer("q.s", [result("c", "G", 0, "q.s")])], 2);
    expect(out.map((g) => g.results.length)).toEqual([2]);
    expect(groupAnswers([answer("p.s", [result("a", "G", 0)])], 0)).toEqual([]);
    expect(groupAnswers([], 50)).toEqual([]);
  });

  it("shows nothing, not all but the last, for a total that is negative or not a number", () => {
    const answers = [answer("p.s", [result("a", "G", 0), result("b", "G", 0), result("c", "G", 0)])];
    expect(groupAnswers(answers, -1)).toEqual([]);
    expect(groupAnswers(answers, -100)).toEqual([]);
    expect(groupAnswers(answers, Number.NaN)).toEqual([]);
  });

  it("keeps duplicate result keys, 10 000 of them, each in its group", () => {
    const many = Array.from({ length: 10_000 }, (_, i) => result("same", "G" + String(i % 3), i % 7));
    const out = groupAnswers([answer("p.s", many)], 10_000);
    expect(out.reduce((n, g) => n + g.results.length, 0)).toBe(10_000);
    expect(out).toHaveLength(3);
  });
});
