// The link look every screen shares (ui/lib/linkLook.ts; mockup ui-lib/links, option B): the soft
// underline among words, its token in both themes, base.css's bare `<a>`, and the copies that
// draw a link by hand, which all take it rather than the accent.

import { describe, expect, it } from "vitest";
import base from "../src/styles/base.css?raw";
import theme from "../src/styles/theme.css?raw";
import tailwind from "../src/styles/tailwind.css?raw";
import { LINK_SOFT_LINE, LINK_UNDERLINE, ROW_LINKS, TEXT_LINK } from "../src/ui/lib/linkLook";
import { MD_LINK } from "../src/ui/lib/markdownLook";
import { FINDINGS, TABLE_PLUS } from "../src/ui/lib/data/dataLook";
import { panelLook } from "../src/ui/lib/displayLook";
import { MSG_USER, TOOL_LINK } from "../src/ui/dock/look";
import { OFF_LINK } from "../src/ui/dock/agentPanelLook";
import { AG_SHOW, AG_TIER_LINK } from "../src/ui/settings/look";
import { ADD_LINK, MK_INLINE_LINK } from "../src/ui/settings/marketLook";

const words = (s: string) => s.split(/\s+/).filter((w) => w.length > 0);

describe("TEXT_LINK", () => {
  it("is the text's own colour over a 1px underline 3px under it, soft at rest and the text's colour on hover and focus", () => {
    expect(words(TEXT_LINK)).toEqual(["ui-text-link", "text-[inherit]", ...words(LINK_UNDERLINE), ...words(LINK_SOFT_LINE)]);
    expect(words(LINK_UNDERLINE)).toEqual(["underline", "decoration-1", "underline-offset-3"]);
    expect(words(LINK_SOFT_LINE)).toEqual(["decoration-link-line", "hover:decoration-current", "focus-visible:decoration-current"]);
  });

  it("is what every hand-drawn link takes, never the accent", () => {
    const copies = { MD_LINK, TOOL_LINK, OFF_LINK, AG_SHOW, AG_TIER_LINK, ADD_LINK, MK_INLINE_LINK, location: FINDINGS.location };
    for (const [name, look] of Object.entries(copies)) {
      expect(words(look), name).toEqual(expect.arrayContaining(words(TEXT_LINK)));
      expect(words(look), name).not.toContain("text-accent-text");
      expect(words(look), name).not.toContain("underline-offset-2");
    }
  });
});

describe("ROW_LINKS", () => {
  it("draws a row's links heavier with no underline, underlined in the text's colour on the row's hover and the link's focus", () => {
    expect(words(ROW_LINKS)).toEqual([
      "[&_.ui-text-link]:font-medium", "[&_.ui-text-link]:no-underline", "[&_.ui-text-link]:decoration-current",
      "[&:hover_.ui-text-link]:underline", "[&_.ui-text-link:focus-visible]:underline",
    ]);
    expect(words(TABLE_PLUS.row)).toEqual(["ui-table-row", ...words(ROW_LINKS)]);
  });
});

describe("where the soft line is not drawn", () => {
  it("keeps a toned notice's links underlined in its text's colour", () => {
    for (const tone of ["success", "warning", "danger"] as const) {
      expect(words(panelLook({ tone })), tone).toEqual(expect.arrayContaining(["[&_.ui-link]:text-current", "[&_.ui-link]:decoration-current"]));
    }
  });

  it("keeps the links of the person's bubble underlined in the colour that reads on the accent", () => {
    expect(words(MSG_USER)).toEqual(expect.arrayContaining(["[&_a]:text-on-accent", "[&_a]:decoration-current"]));
  });
});

describe("the --link-line token", () => {
  const value = (css: string, opener: string) => {
    const start = css.indexOf(opener);
    expect(start).toBeGreaterThanOrEqual(0);
    return /--link-line:\s*([^;]+);/.exec(css.slice(start, css.indexOf("}", start)))?.[1];
  };

  it("is the mockup's soft line in light and in both dark blocks, and a Tailwind colour", () => {
    expect(value(base, ":root {")).toBe("#a8a094");
    expect(value(theme, ':root[data-theme="dark"] {')).toBe("#7a746a");
    expect(value(theme, ':root:not([data-theme="light"]) {')).toBe("#7a746a");
    expect(tailwind).toContain("--color-link-line: var(--link-line);");
  });

  it("underlines a bare link in its text's colour over the soft line, the text's colour on hover and focus", () => {
    expect(base).toContain(":any-link { color: inherit; text-decoration: underline 1px var(--link-line); text-underline-offset: 3px; }");
    expect(base).toContain(":any-link:hover, :any-link:focus-visible { text-decoration-color: currentColor; }");
    expect(base).not.toContain("color: var(--accent-text); text-decoration: underline");
  });
});
