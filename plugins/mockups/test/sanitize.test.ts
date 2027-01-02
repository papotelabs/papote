// The HTML picture's extra cleaning: animation elements and CSS `url()`.

import { describe, expect, it } from "vitest";
import { ANIMATIONS, sanitizePage, stripCssUrls } from "../frame/sanitize.ts";

describe("stripCssUrls", () => {
  it("replaces url(), image() and image-set() with none", () => {
    expect(stripCssUrls("a{background:url(https://x.test/a.png) no-repeat}")).toBe("a{background:none no-repeat}");
    expect(stripCssUrls("a{background:URL( 'x' )}")).toBe("a{background:none}");
    expect(stripCssUrls("a{b:image-set(\"x.png\" 1x)}")).toBe("a{b:none}");
    expect(stripCssUrls("a{b:image(\"x.png\")}")).toBe("a{b:none}");
  });

  it("drops a value written with an escape before the parenthesis", () => {
    expect(stripCssUrls("a{background:u\\72l(https://x.test/)}")).toBe("");
  });

  it("replaces each function on its own, in any case, and leaves an unclosed or unfinished one", () => {
    expect(stripCssUrls("a{b:url(a) url(b);c:Image-Set(d)}")).toBe("a{b:none none;c:none}");
    expect(stripCssUrls("url(a)url(b)")).toBe("nonenone");
    expect(stripCssUrls("a{b:urlx(a);c:imag(a);d:url a;e:image-}")).toBe("a{b:urlx(a);c:imag(a);d:url a;e:image-}");
    expect(stripCssUrls("a{b:url(a) c:url(b")).toBe("a{b:none c:url(b");
    expect(stripCssUrls("a{b:url(a)}c:url(")).toBe("a{b:none}c:url(");
    expect(stripCssUrls("")).toBe("");
  });

  it("takes many unclosed functions in linear time", () => {
    const css = "url(".repeat(50_000);
    expect(stripCssUrls(css)).toBe(css);
  });

  it("keeps CSS without a loading function", () => {
    expect(stripCssUrls("a{color:red;margin:0}")).toBe("a{color:red;margin:0}");
  });

  // The former test, quadratic on hostile input: the oracle for short strings only.
  const before = new RegExp(String.raw`\\[0-9a-f]{1,6}\s*[a-z]*\s*\(`, "i");

  it("drops each written form of an escape before a parenthesis, and only those", () => {
    for (const css of ["\\72(", "\\000072l(", "\\72 l(", "\\72l (", "\\72 \t l \n(", "\\A0B1C2z(", "\\abcdefg(", "x\\7\u00a0l\u3000("]) {
      expect(before.test(css), css).toBe(true);
      expect(stripCssUrls(`a{b:${css}}`)).toBe("");
    }
    // No hex digit, seven digits, something else before the parenthesis, a parenthesis missing.
    for (const css of ["\\(", "\\ (", "\\g(", "\\1234567(", "\\0000721(", "\\72-l(", "\\72\\(", "\\72 l", "\\72é(", "\\72\u017f(", "\\72\u212a("]) {
      expect(before.test(css), css).toBe(false);
      expect(stripCssUrls(`a{b:${css}}`)).toBe(`a{b:${css}}`);
    }
  });

  it("drops what the regular expression it replaces dropped, and keeps what it kept", () => {
    const alphabet = ["\\", "0", "7", "a", "F", "g", "Z", " ", "\t", "\u00a0", "(", ")", "-"];
    let seed = 7;
    const next = () => (seed = (seed * 48271) % 2147483647);
    for (let n = 0; n < 5000; n++) {
      const css = Array.from({ length: 1 + (next() % 14) }, () => alphabet[next() % alphabet.length]).join("");
      expect(stripCssUrls(css) === "", css).toBe(before.test(css));
    }
  });

  it("answers a long hostile value whole", () => {
    // A backslash and a digit, then white space that never reaches a parenthesis, many times over.
    const hostile = "\\1 ".padEnd(50_000, " ").repeat(2);
    expect(stripCssUrls(hostile)).toBe(hostile);
    expect(stripCssUrls(`${hostile}(`)).toBe("");
    const many = "\\1 a ".repeat(25_000);
    expect(stripCssUrls(many)).toBe(many);
  });
});

class FakeEl {
  removed = false;
  attrs: Record<string, string>;
  constructor(attrs: Record<string, string> = {}) {
    this.attrs = attrs;
  }
  remove(): void {
    this.removed = true;
  }
  setAttribute(name: string, value: string): void {
    this.attrs[name] = value;
  }
  getAttribute(name: string): string | null {
    return this.attrs[name] ?? null;
  }
}

describe("sanitizePage", () => {
  it("removes animation elements and cleans style attributes", () => {
    const animations = [new FakeEl({ attributeName: "href" }), new FakeEl({ attributeName: "href" })];
    const styled = new FakeEl({ style: "background:url(https://x.test/)" });
    const asked: string[] = [];
    sanitizePage({
      querySelectorAll(selector: string) {
        asked.push(selector);
        return selector === ANIMATIONS ? animations : [styled];
      },
    });
    expect(asked).toContain(ANIMATIONS);
    expect(ANIMATIONS).toContain("animate");
    expect(ANIMATIONS).toContain("set");
    expect(animations.every((a) => a.removed)).toBe(true);
    expect(styled.attrs.style).toBe("background:none");
  });
});
