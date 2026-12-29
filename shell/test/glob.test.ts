// The globs of plugin manifests (`when.file`, `when.context`, `shell.viewer` `match.glob`):
// what each construct matches, what a bad pattern does, and that no pattern can stall the UI.

import { describe, expect, it } from "vitest";
import { globMatch } from "../src/plugins/glob";
import { callsOf, linearSteps } from "./steps";

function yes(pattern: string, ...paths: string[]): void {
  for (const path of paths) expect(globMatch(pattern, path), `${pattern} ~ ${path}`).toBe(true);
}
function no(pattern: string, ...paths: string[]): void {
  for (const path of paths) expect(globMatch(pattern, path), `${pattern} !~ ${path}`).toBe(false);
}

describe("globMatch", () => {
  it("matches literals whole, with regex syntax taken as text", () => {
    yes("src/a.ts", "src/a.ts", "/src/a.ts", "//src/a.ts");
    no("src/a.ts", "src/a.tsx", "xsrc/a.ts", "src/aXts");
    yes("a+b(c)|d^$.ts", "a+b(c)|d^$.ts");
    yes("x\\y", "x\\y");
  });

  it("reads `*` as any run but `/`, and `?` as one character but `/`", () => {
    yes("src/*.ts", "src/a.ts", "src/.ts", "src/abc.ts");
    no("src/*.ts", "src/a/b.ts", "a.ts");
    yes("src/?.ts", "src/a.ts");
    no("src/?.ts", "src/ab.ts", "src/.ts");
    no("d/a?b", "d/a/b");
    yes("a*b", "a\nb");
  });

  it("reads `?` as one code point, not half a surrogate pair", () => {
    yes("?.png", "😀.png");
    no("??.png", "😀.png");
    yes("😀*", "😀x");
    yes("[😀x]", "😀");
  });

  it("reads `**` at the start, in the middle and at the end", () => {
    yes("**/*.md", "a.md", "x/a.md", "x/y/z/a.md");
    no("**/*.md", "a.mdx");
    yes("docs/**/a.md", "docs/a.md", "docs/x/a.md", "docs/x/y/a.md");
    no("docs/**/a.md", "docsa.md", "doc/a.md", "docs/xa.md");
    yes("docs/**", "docs/", "docs/a", "docs/a/b/c");
    no("docs/**", "docs", "doc/a");
    yes("**", "a", "a/b/c");
    yes("x/a**b", "x/ab", "x/a/y/b", "x/a/b");
    yes("a/**/", "a/", "a/b/", "a/b/c/");
    no("a/**/", "a/b");
  });

  it("matches a pattern without `/` against the last segment only", () => {
    yes("*.csv", "x.csv", "data/x.csv", "/a/b/x.csv");
    no("*.csv", "x.csv/y", "data.csv/x.txt");
    yes("data", "a/b/data");
    no("a/b", "x/a/b");
  });

  it("reads sets, with `!` negating, ranges and a leading `]` as a member", () => {
    yes("[abc].ts", "a.ts", "c.ts");
    no("[abc].ts", "d.ts", "ab.ts");
    yes("[a-c].ts", "b.ts");
    no("[a-c].ts", "d.ts", "-.ts");
    yes("[!a-c].ts", "d.ts", "-.ts");
    no("[!a-c].ts", "a.ts");
    no("d/x[!a]y", "d/x/y");
    yes("x[/]y", "x/y");
    yes("[]a]", "]", "a");
    no("[]a]", "b");
    yes("[!]a]", "xa]");
    no("[!]a]", "]");
    yes("[a-]", "-", "a");
    yes("[^a]", "^", "a");
    no("[^a]", "b");
    yes("[\\]", "\\");
    yes("[{,}]", "{", ",", "}");
  });

  it("reads braces as alternatives, empty ones included", () => {
    yes("*.{ts,tsx}", "a.ts", "src/a.tsx");
    no("*.{ts,tsx}", "a.js", "a.t");
    yes("a{,b}c", "ac", "abc");
    yes("{src/**/,}*.md", "a.md", "src/x/a.md");
    yes("a,b", "a,b");
    yes("a}", "a}");
    yes("{a{,b}", "a{", "b");
    yes("{[a,b],c}", "a", ",", "c");
  });

  it("matches nothing for a bad, empty or over-long pattern", () => {
    no("", "", "a");
    no("[abc", "a", "[abc");
    no("[]", "]", "[]");
    no("{a,b", "a", "{a,b");
    no("[z-a]", "z", "a", "[z-a]");
    no("a".repeat(513), "a".repeat(513));
    yes("a".repeat(512), "a".repeat(512));
  });
});

describe("globMatch's running time", () => {
  // Work counted, not timed: the automaton visits each state it can be in through its stack's
  // `pop`, so the pops are its steps (plus one `pop` of the name's segments). Its promise is
  // O(states × code points): at most STEPS_PER_CHAR pops per pattern character and code point
  // (1.2 to 2 measured), and pops that grow as the name does. A backtracking match, or one
  // quadratic in the name, passes its budget and the counter stops it there, where no test
  // deadline could stop a synchronous loop. No clock, so load and coverage change nothing.
  const STEPS_PER_CHAR = 4;
  const GROWTH = 4;
  /** The pops of `pattern` against `name`, which must miss; the pop past `limit` throws. */
  const steps = (pattern: string, name: string, limit: number): number => {
    globMatch(pattern, ""); // Compiled and cached here, so only the matching is counted.
    let matched = true;
    const pops = callsOf(Array.prototype, "pop", () => { matched = globMatch(pattern, name); }, limit);
    expect(matched).toBe(false);
    // The count sees the automaton's work: at least one step for each code point.
    expect(pops).toBeGreaterThan(name.length);
    return pops;
  };
  const bounded = (pattern: string, name: string): number =>
    steps(pattern, name, STEPS_PER_CHAR * pattern.length * (name.length + 1));
  /** Within the budget for `piece` repeated `count` times, and steps that grow no faster than the name. */
  const linear = (pattern: string, piece: string, count: number): void => {
    const limit = linearSteps(GROWTH) * bounded(pattern, piece.repeat(count));
    expect(steps(pattern, piece.repeat(count * GROWTH), limit)).toBeLessThanOrEqual(limit);
  };

  it("does not backtrack on many stars", () => {
    linear(`${"*a".repeat(12)}*b`, "a", 1000);
  });

  it("stays within its budget on the longest pattern allowed", () => {
    const pattern = `${"*a".repeat(255)}*b`;
    expect(pattern.length).toBeLessThanOrEqual(512);
    // Every star is live from the 255th code point on: the most states the automaton carries.
    bounded(pattern, "a".repeat(1000));
  });

  it("stays linear with `**` and braces piled up", () => {
    linear(`${"**/{a,*,?}".repeat(40)}/b`, "a/", 250);
  });
});

/** The regular-expression compiler globMatch used before, kept as the reference of its meaning. */
function reference(pattern: string, path: string): boolean {
  if (pattern === "" || pattern.length > 512) return false;
  let out = "";
  let inBraces = false;
  for (let i = 0; i < pattern.length; i++) {
    const c = pattern[i] ?? "";
    if (c === "*") {
      if (pattern[i + 1] === "*") {
        const slash = pattern[i + 2] === "/";
        out += slash ? "(?:.*/)?" : ".*";
        i += slash ? 2 : 1;
      } else out += "[^/]*";
    } else if (c === "?") out += "[^/]";
    else if (c === "{" && !inBraces) {
      inBraces = true;
      out += "(?:";
    } else if (c === "}" && inBraces) {
      inBraces = false;
      out += ")";
    } else if (c === "," && inBraces) out += "|";
    else if (c === "[") {
      const end = pattern.indexOf("]", i + 2);
      if (end < 0) return false;
      let set = pattern.slice(i + 1, end);
      const negate = set.startsWith("!");
      if (negate) set = set.slice(1);
      out += `[${negate ? "^/" : ""}${set.replace(/[\\\]^]/g, "\\$&")}]`;
      i = end;
    } else out += /[\\^$.*+?()[\]{}|/]/.test(c) ? `\\${c}` : c;
  }
  if (inBraces) return false;
  let re: RegExp;
  try {
    re = new RegExp(`^${out}$`, "u");
  } catch {
    return false;
  }
  const clean = path.replace(/^\/+/, "");
  return re.test(pattern.includes("/") ? clean : (clean.split("/").pop() ?? ""));
}

describe("globMatch against the old regular-expression matcher", () => {
  it("agrees on random short patterns and paths", () => {
    let seed = 12345;
    const random = (n: number): number => {
      seed = (seed * 48271) % 2147483647;
      return seed % n;
    };
    const pick = (alphabet: string[], max: number): string =>
      Array.from({ length: random(max + 1) }, () => alphabet[random(alphabet.length)] ?? "").join("");
    // Pieces of patterns, mostly well formed and with common ones repeated, so a fair share match.
    const patternChars = ["a", "a", "b", "/", "/", "*", "*", "**", "**/", "?", "[ab]", "[!a]", "[a-b]", "[]a]", "[!-b]", "{a,b}", "{,a/}", "{a,*}", "{**/,b}", "[", "]", "{", "}", ",", "!", "-", "^", "\\", ".", "\n", "😀", "\uD83D"];
    const pathChars = ["a", "a", "a", "b", "b", "/", "/", "a", "b", "/", "-", "]", "!", "^", "\\", ".", ",", "{", "\n", "😀", "\uD83D", "\uDE00"];
    let matches = 0;
    for (let n = 0; n < 20000; n++) {
      const pattern = pick(patternChars, 7);
      const path = pick(pathChars, 6);
      const expected = reference(pattern, path);
      if (expected) matches++;
      expect(globMatch(pattern, path), `${JSON.stringify(pattern)} ~ ${JSON.stringify(path)}`).toBe(expected);
    }
    // Enough of them match for the comparison to say something.
    expect(matches).toBeGreaterThan(500);
  });
});
