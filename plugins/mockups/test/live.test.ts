// A live `ui` mockup's Markdown cannot send the person anywhere (wiki: Mockups plugin › Three
// kinds: props that act are left out), and an HTML picture stays within its bounds.

import { describe, expect, it } from "vitest";
import { MAX_ELEMENTS, MAX_HEIGHT, admit, pictureHeight, pictureWidth } from "../frame/limits.ts";
import { MAX_WIDTH } from "../shared/format.ts";
import { inertMarkdown, liveElement } from "../views/live.ts";
import { FakeShell } from "./fakeShell.ts";

describe("a live mockup's Markdown", () => {
  it.each([
    "[docs](https://example.com)",
    "[open](browser:localhost:8080/admin)",
    "[Sign in](mockup:auth/Sign%20in)",
    "![logo](https://example.com/a.png)",
    "[ref][r]\n\n[r]: https://example.com",
    "<https://example.com>",
    "see https://example.com/x and www.example.com",
    "[[file:src/main.rs]]",
  ])("leaves no link in %j", (text) => {
    const inert = inertMarkdown(text);
    expect(inert).not.toMatch(/(?<!\\)\[/);
    expect(inert).not.toMatch(/(?<!\\)</);
    expect(inert).not.toMatch(/https?:\/\//i);
    expect(inert).not.toMatch(/www\.(?!\\)/i);
  });

  it("keeps the rest of the text as written", () => {
    expect(inertMarkdown("**Bold** and _calm_, 3 > 2")).toBe("**Bold** and _calm_, 3 > 2");
  });

  it("is drawn with that text by the live view, and a link's href goes nowhere", () => {
    // `el` runs only in a view's worker: the stand-in shell gives it one.
    new FakeShell({}).install();
    const tree = liveElement({ tag: "ui-stack", props: {}, children: [
      { tag: "ui-markdown", props: { text: "[x](https://example.com)" }, children: [] },
      { tag: "ui-link", props: {}, children: ["a"] },
    ] });
    const [markdown, link] = tree.children as { props: Record<string, unknown> }[];
    expect(markdown?.props.text).toBe("\\[x](https\\://example.com)");
    expect(link?.props.href).toBe("#");
  });

  it("is escaped in linear time", () => {
    const started = performance.now();
    inertMarkdown("a".repeat(20_000) + "[".repeat(20_000) + "http".repeat(5_000));
    expect(performance.now() - started).toBeLessThan(200);
  });
});

describe("an HTML picture's bounds", () => {
  it("is never wider than MAX_WIDTH, however wide the page", () => {
    expect(pictureWidth(1024, 100_000)).toBe(MAX_WIDTH);
    expect(pictureWidth(390, 200)).toBe(390);
    expect(pictureWidth(1024, 1300.2)).toBe(1301);
  });

  it("is never taller than MAX_HEIGHT, nor shorter than 40", () => {
    expect(pictureHeight(0, 100_000)).toBe(MAX_HEIGHT);
    expect(pictureHeight(0, 0, 0)).toBe(40);
  });

  it("counts an inline SVG's shapes toward the element cap", () => {
    const c = { count: MAX_ELEMENTS - 10 };
    expect(admit(c, 5)).toBe(true);
    expect(admit(c, 50_000)).toBe(false);
    expect(c.count).toBeGreaterThan(MAX_ELEMENTS);
  });
});
