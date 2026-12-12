import { describe, expect, it } from "vitest";
import { LOADS } from "../src/ui/lib/diagrams/svgClean";

describe("LOADS", () => {
  it.each([
    ["url(http://x/a.png)", true],
    ["url('http://x')", true],
    ['url( "http://x")', true],
    ["url(  x)", true],
    ["URL(x)", true],
    ["url( #a)", true],
    ["image(x)", true],
    ["image-set('a' 1x)", true],
    [String.raw`u\72l(x)`, true],
    ["url(#a)", false],
    ["url('#a')", true],
    ["fill: red", false],
    ["url", false],
    [String.raw`\a\b(`, true],
    [String.raw`\a;(`, false],
    [String.raw`\a{b(`, false],
    [String.raw`\a(`, true],
  ])("%s -> %s", (value, loads) => {
    expect(LOADS.test(value)).toBe(loads);
  });

  it("finishes at once on long adversarial input", () => {
    const started = performance.now();
    for (const text of [
      `url(${" ".repeat(200_000)}`,
      `url(${"' ".repeat(100_000)}`,
      `url(${" ".repeat(100_000)}#`,
      `\\${"a".repeat(200_000)}`,
      "url(".repeat(50_000),
      String.raw`\a`.repeat(100_000),
      String.raw`\a;`.repeat(100_000),
    ]) LOADS.test(text);
    expect(performance.now() - started).toBeLessThan(1000);
  });
});
