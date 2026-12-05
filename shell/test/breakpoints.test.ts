// The size classes' breakpoints, defined once: the class of a width, the stylesheet tokens, a guard
// that no window query in the shell's stylesheets writes its own width, and that Tailwind's size
// classes (tailwind.css) are the same tokens, which the library's utilities use rather than widths.

import { describe, expect, it } from "vitest";
import { BREAKPOINTS, expandBreakpoints, sizeClassOf } from "../src/styles/breakpoints";
import tailwind from "../src/styles/tailwind.css?raw";

/** Every stylesheet of the shell, as written (`?raw` skips the breakpoints' expansion). */
const sheets = Object.entries(
  import.meta.glob<string>("../src/styles/*.css", { query: "?raw", import: "default", eager: true }),
).map(([path, css]) => ({ name: path.slice(path.lastIndexOf("/") + 1), css }));

describe("sizeClassOf", () => {
  it("is compact under regular, regular under wide, wide from wide", () => {
    expect(sizeClassOf(0)).toBe("compact");
    expect(sizeClassOf(BREAKPOINTS.regular * 16 - 1)).toBe("compact");
    expect(sizeClassOf(BREAKPOINTS.regular * 16)).toBe("regular");
    expect(sizeClassOf(BREAKPOINTS.wide * 16 - 0.5)).toBe("regular");
    expect(sizeClassOf(BREAKPOINTS.wide * 16)).toBe("wide");
  });

  it("measures in the root's rem, and falls back to 16 px for a bad one", () => {
    expect(sizeClassOf(800, 20)).toBe("compact"); // 40rem
    expect(sizeClassOf(800, 0)).toBe("regular");
    expect(sizeClassOf(800, Number.NaN)).toBe("regular");
  });
});

describe("expandBreakpoints", () => {
  it("replaces each token with its rem value", () => {
    expect(expandBreakpoints("@media (width < bp(regular)) {} @container page (width >= bp( wide )) {}"))
      .toBe(`@media (width < ${BREAKPOINTS.regular}rem) {} @container page (width >= ${BREAKPOINTS.wide}rem) {}`);
  });

  it("refuses an unknown name rather than leave a broken query", () => {
    expect(() => expandBreakpoints("@media (width < bp(phone)) {}", "x.css")).toThrow(/x\.css: unknown breakpoint bp\(phone\)/);
  });

  it("expands every token the stylesheets use", () => {
    expect(sheets.length).toBeGreaterThan(2);
    for (const { name, css } of sheets) expect(expandBreakpoints(css, name)).not.toMatch(/\bbp\(/);
  });
});

describe("the stylesheets' window queries", () => {
  it("take their widths from bp(...) only; the rest is preferences", () => {
    const literal: string[] = [];
    for (const { name, css } of sheets) {
      for (const m of css.matchAll(/@media\s*([^{]*)\{/g)) {
        const cond = (m[1] ?? "").trim();
        if (/prefers-/.test(cond)) continue;
        if (/\d/.test(cond.replace(/bp\([a-z]+\)/g, ""))) literal.push(`${name}: @media ${cond}`);
      }
    }
    expect(literal).toEqual([]);
  });
});

describe("Tailwind's size classes", () => {
  it("are the bp tokens, for the window and for containers", () => {
    for (const name of ["regular", "wide"]) {
      expect(tailwind).toContain(`--breakpoint-${name}: bp(${name});`);
      expect(tailwind).toContain(`--container-${name}: bp(${name});`);
    }
    expect(tailwind).not.toMatch(/--(breakpoint|container)-[a-z]+:s*[d.]/);
  });

  it("are the only widths the library's utilities query", () => {
    const library = Object.entries(
      import.meta.glob<string>("../src/ui/lib/*.{ts,tsx}", { query: "?raw", import: "default", eager: true }),
    );
    expect(library.length).toBeGreaterThan(10);
    const literal: string[] = [];
    for (const [path, code] of library) {
      for (const m of code.matchAll(/(?:^|[s"'`])(@?(?:min|max)-[[^]]*]|@[[^]]*]):/g)) literal.push(`${path}: ${m[1] ?? ""}`);
    }
    expect(literal).toEqual([]);
  });
});
