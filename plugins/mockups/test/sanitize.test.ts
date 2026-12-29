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

  it("keeps CSS without a loading function", () => {
    expect(stripCssUrls("a{color:red;margin:0}")).toBe("a{color:red;margin:0}");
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
