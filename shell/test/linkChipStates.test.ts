// @vitest-environment jsdom
// A link chip's states, as drawn (ui/links/LinkChip.tsx): what each reads to the eye and to a
// screen reader, its icon and its tooltip; a view's `ui-link` chip; a chip with the punctuation
// written against it; and the colours of the chips in the person's bubble, in both palettes.

import type { LinkFailure } from "@bindings/LinkFailure";
import type { ResolvedLink } from "@bindings/ResolvedLink";
import { createComponent, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import base from "../src/styles/base.css?raw";
import theme from "../src/styles/theme.css?raw";
import { contrast, parseColor, type Rgb } from "../src/log/contrast";
import { linkRest } from "../src/state/linkText";
import { failureReason } from "../src/ui/links/chipStrings";

type Cached = { kind: "resolved"; link: ResolvedLink } | { kind: "failed"; failure: LinkFailure };
const failed = (error: LinkFailure["error"], more: Partial<LinkFailure> = {}): Cached => ({ kind: "failed", failure: { error, offeredBy: [], ...more } });
const CACHE: Record<string, Cached> = {
  "file:src/main.rs": { kind: "resolved", link: { plugin: "files", route: "/w/dev/files/src/main.rs", title: "main.rs", icon: "file" } },
  "wiki:Missing page": failed("not-found", { plugin: "wiki" }),
  "wiki:Private": failed("forbidden", { plugin: "wiki", message: "This page is private." }),
  "jira:ABC-1": failed("no-owner", { scheme: "jira" }),
};

// state/links wires the socket: the chips read this cache; a link it lacks stays pending.
vi.mock("../src/state/links", () => ({
  linkCache: { get: (_ws: string, link: string) => (Object.hasOwn(CACHE, link) ? CACHE[link] : undefined), resolve: () => Promise.resolve(), retain: () => () => undefined },
  failedHref: () => "/w/dev/wiki",
  noOwnerText: (link: string) => `No plugin here opens ${link}`,
  openFailed: () => undefined,
  openResolved: () => undefined,
}));

const { LinkChip } = await import("../src/ui/links/LinkChip");
const { LinkedText } = await import("../src/ui/links/LinkedText");
const { LinkScopeContext } = await import("../src/ui/links/linkContext");
const { Link } = await import("../src/ui/lib/Link");

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

function draw(body: () => JSX.Element, ws: string | null = "dev"): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(LinkScopeContext.Provider, {
    value: { workspace: () => ws, conversation: () => null, plugins: () => undefined },
    get children() { return body(); },
  }), host);
  return host;
}

const chipOf = (link: string, label: string | null = null, ws: string | null = "dev") => draw(() => createComponent(LinkChip, { link, label }), ws).querySelector<HTMLElement>("[data-link]");
/** What the eye reads on a chip: its text less what only a screen reader gets. */
const seen = (chip: Element | null) => [...(chip?.children ?? [])].filter((el) => !el.classList.contains("sr-only")).map((el) => el.textContent).join("");
const icon = (chip: Element | null) => chip?.querySelector("svg")?.getAttribute("data-icon");

describe("a link chip", () => {
  it("names a link without its plugin's scheme, and keeps one whole that has none or nothing after it", () => {
    expect(linkRest("wiki:Plan#Scope")).toBe("Plan#Scope");
    expect(linkRest("FILE:src/main.rs")).toBe("src/main.rs");
    expect(linkRest("wiki:Missing page ")).toBe("Missing page");
    expect(linkRest("wiki:")).toBe("wiki:");
    expect(linkRest("https://example.com/a")).toBe("https://example.com/a");
    expect(linkRest("no scheme")).toBe("no scheme");
  });

  it("reads as its owner's title once resolved, with the owner's icon and the link in its tooltip", () => {
    const chip = chipOf("file:src/main.rs");
    expect(chip?.tagName).toBe("A");
    expect(chip?.textContent).toBe("main.rs");
    expect(icon(chip)).toBe("file");
    expect(chip?.title).toBe("file:src/main.rs");
  });

  it("reads as what the link names while it waits, with no word for its scheme", () => {
    const chip = chipOf("file:docs/notes.md");
    expect(chip?.tagName).toBe("SPAN");
    expect(chip?.dataset.linkState).toBe("pending");
    expect(chip?.textContent).toBe("docs/notes.md");
    expect(icon(chip)).toBe("link");
    expect(chip?.title).toBe("file:docs/notes.md");
    // Outside a workspace nothing is asked: the same words, and why in the tooltip.
    dispose?.();
    const outside = chipOf("file:docs/notes.md", null, null);
    expect(outside?.dataset.linkState).toBe("no-workspace");
    expect(outside?.textContent).toBe("docs/notes.md");
    expect(outside?.title).toBe("Opens in a workspace. file:docs/notes.md");
  });

  it("reads as the missing page's name, marked, and says so after its words", () => {
    const chip = chipOf("wiki:Missing page");
    expect(chip?.tagName).toBe("A");
    expect(chip?.dataset.linkState).toBe("not-found");
    expect(seen(chip)).toBe("Missing page");
    expect(icon(chip)).toBe("circle-alert");
    // The accessible name starts with what is seen (axe's label-content-name-mismatch), then why.
    expect(chip?.textContent).toBe("Missing page (cannot be opened: not found)");
    expect(chip?.hasAttribute("aria-label")).toBe(false);
    expect(chip?.title).toBe("This link cannot be opened. wiki:Missing page");
    expect(chip?.getAttribute("href")).toBe("/w/dev/wiki");
  });

  it("says the owner's own words for a link it refuses", () => {
    const chip = chipOf("wiki:Private");
    expect(seen(chip)).toBe("Private");
    expect(chip?.textContent).toBe("Private (cannot be opened: This page is private.)");
    expect(chip?.title).toBe("This page is private. wiki:Private");
    expect(failureReason("unavailable", undefined)).toBe("not available now");
  });

  it("keeps the link as written only where no plugin opens its scheme", () => {
    const chip = chipOf("jira:ABC-1");
    expect(chip?.dataset.linkState).toBe("no-owner");
    expect(seen(chip)).toBe("jira:ABC-1");
    expect(icon(chip)).toBe("puzzle");
    expect(chip?.textContent).toBe("jira:ABC-1 (no plugin here opens it)");
    expect(chip?.title).toBe("No plugin here opens jira:ABC-1");
  });

  it("reads as the writer's label in every state", () => {
    for (const link of ["file:src/main.rs", "file:docs/notes.md", "wiki:Missing page", "jira:ABC-1"]) {
      expect(seen(chipOf(link, "the plan"))).toBe("the plan");
      dispose?.();
    }
  });
});

describe("a view's ui-link of a plugin's scheme", () => {
  it("is a chip that reads as the view's words in every state, at a link's weight, not a chip's among words", () => {
    for (const [href, state] of [["file:src/main.rs", "resolved"], ["file:docs/notes.md", "pending"], ["wiki:Missing page", "not-found"]] as const) {
      const chip = draw(() => createComponent(Link, { href, standalone: true, children: "Open in Files" })).querySelector(`[data-link-state="${state}"]`);
      expect(seen(chip)).toBe("Open in Files");
      expect(chip?.classList.contains("font-medium")).toBe(false);
      dispose?.();
    }
  });
});

describe("a chip in a text", () => {
  it("is drawn in one run with the punctuation written against it, the text unchanged", () => {
    const text = "See ([[file:src/main.rs]]), then [[wiki:Missing page|the plan]] and more.";
    const host = draw(() => createComponent(LinkedText, { text, resolve: false }));
    const runs = [...host.querySelectorAll<HTMLElement>("[data-chip-glued]")];
    expect(runs).toHaveLength(1);
    expect(runs[0]?.firstChild?.textContent).toBe("(");
    expect(runs[0]?.lastChild?.textContent).toBe("),");
    expect(runs[0]?.querySelector("[data-link]")?.getAttribute("data-link")).toBe("file:src/main.rs");
    // A chip between spaces stands alone; nothing but the chips' own words replaces the text.
    expect(host.querySelectorAll("[data-link]")).toHaveLength(2);
    expect(host.querySelector('[data-link="wiki:Missing page"]')?.parentElement).toBe(host);
    expect(host.textContent).toBe("See (main.rs), then the plan (cannot be opened: not found) and more.");
  });
});

describe("the chips of the person's bubble", () => {
  /** The first `--name` of `css`, as a colour. */
  function token(css: string, name: string): Rgb {
    const key = `--${name}:`;
    let value: string | undefined;
    for (let at = css.indexOf(key); at !== -1 && value === undefined; at = css.indexOf(key, at + 1)) {
      value = /^\s*([^;]+);/.exec(css.slice(at + key.length))?.[1]?.replace(/\/\*.*$/, "").trim();
    }
    const rgb = value === undefined ? null : parseColor(value);
    if (!rgb) throw new Error(`--${name} is not a colour: ${value ?? "absent"}`);
    return rgb;
  }
  const dark = theme.slice(theme.indexOf(':root[data-theme="dark"]'));
  const PALETTES = [["light", token(base, "accent"), token(base, "on-accent")], ["dark", token(dark, "accent"), token(dark, "on-accent")]] as const;

  it.each(PALETTES)("read on the accent in the %s palette: the words at 4.5:1, the border at 3:1", (_name, accent, onAccent) => {
    expect(contrast(onAccent, accent)).toBeGreaterThanOrEqual(4.5);
    // The border is the text's colour at 60% over the bubble (`border-on-accent/60`).
    const border = onAccent.map((v, i) => Math.round(v * 0.6 + (accent[i] ?? 0) * 0.4)) as unknown as Rgb;
    expect(contrast(border, accent)).toBeGreaterThanOrEqual(3);
  });
});
