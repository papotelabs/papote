// `show:` links (wiki: Show links): the shell's reading of one, the chip a message draws for it,
// and a notification's button that carries one. Pure.

import { describe, expect, it } from "vitest";
import { notifyTarget } from "../src/state/cardOutcomes";
import { chipLink, linkScheme, splitLinks } from "../src/state/linkText";
import { messageMarkdown } from "../src/state/markdown";
import { isShowScheme, parseShow, showAddress, showLabel } from "../src/state/showLink";
import { wikiLinkOf } from "../src/state/wikiLinks";

describe("parseShow", () => {
  it("reads a route and an optional anchor", () => {
    expect(parseShow("show:/settings/agents?ws=dev#approval-levels")).toEqual({ route: "/settings/agents?ws=dev", anchor: "approval-levels" });
    expect(parseShow("show:/w/dev/runner#runner.add-script")).toEqual({ route: "/w/dev/runner", anchor: "runner.add-script" });
    expect(parseShow("show:/conversations")).toEqual({ route: "/conversations", anchor: null });
    expect(parseShow("SHOW:/conversations")).toEqual({ route: "/conversations", anchor: null });
    // Home, which a status link's rule (a character after the `/`) would refuse.
    expect(parseShow("show:/#home-prompt")).toEqual({ route: "/", anchor: "home-prompt" });
  });

  it("refuses a route that is not an in-app one", () => {
    for (const link of [
      "show:x", "show:#/files", "show:", "show://evil.example", "show:/\\evil.example", "show:https://x.dev",
      "show:/w/dev/../settings", "show:/w/dev/%2e%2e/settings", "show:/w/dev\t/x", "javascript:/x",
    ]) {
      expect(parseShow(link), link).toBeNull();
    }
  });

  it("refuses a route carrying the open conversation, which the shell keeps", () => {
    expect(parseShow("show:/w/dev?c=c_1#bell")).toBeNull();
    expect(parseShow("show:/w/dev?rpane=activity#pane-activity")).not.toBeNull();
  });

  it("refuses an anchor out of its charset or length, and a second #", () => {
    expect(parseShow("show:/w/dev#")).toBeNull();
    expect(parseShow("show:/w/dev#a#b")).toBeNull();
    expect(parseShow("show:/w/dev#a b")).toBeNull();
    expect(parseShow('show:/w/dev#a"]')).toBeNull();
    expect(parseShow(`show:/w/dev#${"a".repeat(81)}`)).toBeNull();
    expect(parseShow(`show:/w/dev#${"a".repeat(80)}`)?.anchor).toHaveLength(80);
  });

  it("refuses a link over 2048 characters or with a control character", () => {
    expect(parseShow(`show:/w/${"a".repeat(2050)}`)).toBeNull();
    expect(parseShow("show:/w/dev#a\u0007")).toBeNull();
  });

  it("tells the scheme apart from a valid link", () => {
    expect(isShowScheme("show:x")).toBe(true);
    expect(isShowScheme("file:x")).toBe(false);
    // Still no plugin's scheme.
    expect(linkScheme("show:/w/dev")).toBeNull();
  });
});

describe("a show link's words and address", () => {
  it("shows the anchor's words, else the route's last segment", () => {
    expect(showLabel({ route: "/settings/agents?ws=dev", anchor: "approval-levels" })).toBe("approval levels");
    expect(showLabel({ route: "/w/dev/runner", anchor: "runner.add-script" })).toBe("add script");
    expect(showLabel({ route: "/settings/agents?ws=dev", anchor: null })).toBe("agents");
    expect(showLabel({ route: "/", anchor: null })).toBe("/");
  });

  it("puts the anchor in the fragment", () => {
    expect(showAddress({ route: "/settings/agents?ws=dev", anchor: "approval-levels" })).toBe("/settings/agents?ws=dev#approval-levels");
    expect(showAddress({ route: "/conversations", anchor: null })).toBe("/conversations");
  });
});

describe("a show link in a message", () => {
  it("is a chip in plain text, as [[…]], [[…|label]] and [label](…)", () => {
    expect(splitLinks("Open [[show:/settings/agents?ws=dev#approval-levels|Approval levels]] or [the bell](show:/w/dev#bell).")).toEqual([
      { t: "text", value: "Open " },
      { t: "link", link: "show:/settings/agents?ws=dev#approval-levels", label: "Approval levels" },
      { t: "text", value: " or " },
      { t: "link", link: "show:/w/dev#bell", label: "the bell" },
      { t: "text", value: "." },
    ]);
    expect(chipLink("show:/conversations")).toBe(true);
  });

  it("stays text when it breaks a rule, or in code", () => {
    for (const text of ["[[show:#/files]]", "[x](show:x)", "`[[show:/w/dev#bell]]`", "[[show:/w/dev?c=c_1]]"]) {
      expect(splitLinks(text)).toEqual([{ t: "text", value: text }]);
    }
  });

  it("is a chip in an agent's Markdown reply, in both forms", () => {
    const [p] = messageMarkdown("See [[show:/w/dev#bell]] and [Approval levels](show:/settings/agents?ws=dev#approval-levels).");
    expect(p?.t).toBe("p");
    const wiki = p?.t === "p" ? p.children.filter((c) => c.t === "wiki") : [];
    expect(wiki).toEqual([
      { t: "wiki", href: "show:/w/dev#bell", label: null },
      expect.objectContaining({ t: "wiki", href: "show:/settings/agents?ws=dev#approval-levels" }),
    ]);
    expect(wikiLinkOf("show:/w/dev#bell", null)).toBe("show:/w/dev#bell");
    expect(wikiLinkOf("show:x", null)).toBeNull();
  });
});

describe("a notification's show link", () => {
  it("goes to its route and rings its anchor, through the shell's handler", () => {
    expect(notifyTarget({ label: "Show me", link: "show:/settings/agents?ws=dev#approval-levels" })).toEqual({
      kind: "show",
      show: { route: "/settings/agents?ws=dev", anchor: "approval-levels" },
      label: "Show me",
    });
  });

  it("refuses one that breaks the rules", () => {
    expect(notifyTarget({ label: "Show", link: "show:x" }).kind).toBe("unsupported");
  });
});
