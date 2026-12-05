// The globs of plugin manifests (`when.file`, `when.context`, `shell.viewer` `match.glob`):
// what each construct matches, what a bad pattern does, and that no pattern can stall the UI.

import { describe, expect, it } from "vitest";
import { globMatch } from "../src/plugins/glob";
import { growthRatio, linearLimit } from "./timing";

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
  // Growth, not time: four times the name must take about four times as long (a backtracking
  // match is polynomial or worse in the name, so it shows as a far larger ratio on any machine).
  const k = 4;

  it("does not backtrack on many stars", () => {
    const pattern = `${"*a".repeat(12)}*b`;
    const ratio = growthRatio((n) => { const name = "a".repeat(n); return () => { expect(globMatch(pattern, name)).toBe(false); }; }, 2000, k);
    expect(ratio).toBeLessThan(linearLimit(k));
  });

  it("stays fast on the longest pattern allowed against a long name", () => {
    const pattern = `${"*a".repeat(255)}*b`;
    expect(pattern.length).toBeLessThanOrEqual(512);
    const ratio = growthRatio((n) => { const name = "a".repeat(n); return () => { expect(globMatch(pattern, name)).toBe(false); }; }, 500, k);
    expect(ratio).toBeLessThan(linearLimit(k));
  });

  it("stays fast with `**` and braces piled up", () => {
    const pattern = `${"**/{a,*,?}".repeat(40)}/b`;
    const ratio = growthRatio((n) => { const name = "a/".repeat(n); return () => { expect(globMatch(pattern, name)).toBe(false); }; }, 200, k);
    expect(ratio).toBeLessThan(linearLimit(k));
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
