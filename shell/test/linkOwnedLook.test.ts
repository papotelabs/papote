// @vitest-environment jsdom
// A `ui-link`'s `emphasis` and `truncate` reach an owned link's chip (`file:…`) with its whole text
// as tooltip, and a cut link that cannot be followed keeps that whole text in its tooltip.

import type { ResolvedLink } from "@bindings/ResolvedLink";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

const resolved: ResolvedLink = { plugin: "files", route: "/w/dev/files/notes.md", title: "notes.md" };

// state/links wires the socket: the chip reads a cache where `file:notes.md` is resolved.
vi.mock("../src/state/links", () => ({
  linkCache: {
    get: (_ws: string, link: string) => (link === "file:notes.md" ? { kind: "resolved", link: resolved } : undefined),
    resolve: () => Promise.resolve(),
    retain: () => () => undefined,
  },
  failedHref: () => null,
  noOwnerText: () => "",
  openFailed: () => undefined,
  openResolved: () => undefined,
}));

const { Link } = await import("../src/ui/lib/Link");
const { LinkScopeContext } = await import("../src/ui/links/linkContext");
const { lib } = await import("../src/ui/lib/libStrings");

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

const WHOLE = "Notes on the elevated errors seen on Claude Opus in the EU region";

function draw(ws: string | null, props: Parameters<typeof Link>[0]): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(LinkScopeContext.Provider, {
    value: { workspace: () => ws, conversation: () => null, plugins: () => undefined },
    get children() { return createComponent(Link, props); },
  }), host);
  return host;
}

const classOf = (e: Element | null) => (e?.getAttribute("class") ?? "").split(" ");

describe("an owned ui-link", () => {
  it("passes a quiet, cut look and the whole text to its resolved chip", () => {
    const host = draw("dev", { href: "file:notes.md", emphasis: "low", truncate: true, title: WHOLE, children: WHOLE });
    const a = host.querySelector('[data-link-state="resolved"]');
    expect(a?.tagName).toBe("A");
    expect(classOf(a)).toEqual(expect.arrayContaining(["text-muted", "border-transparent", "min-inline-0"]));
    expect(classOf(a)).not.toContain("bg-accent-soft");
    expect(a?.getAttribute("title")).toBe(`${WHOLE} · file:notes.md`);
  });

  it("keeps the chip's accent look and link tooltip when nothing is asked", () => {
    const host = draw("dev", { href: "file:notes.md", children: "notes" });
    const a = host.querySelector('[data-link-state="resolved"]');
    expect(classOf(a)).toEqual(expect.arrayContaining(["bg-accent-soft", "text-accent-text"]));
    expect(classOf(a)).not.toContain("min-inline-0");
    expect(a?.getAttribute("title")).toBe("file:notes.md");
  });
});

describe("an unresolved ui-link", () => {
  it("keeps the whole text of a cut one in its tooltip, with why it cannot be followed", () => {
    const host = draw(null, { href: "not a link", truncate: true, title: WHOLE, children: WHOLE });
    const span = host.querySelector('[data-link-state="unresolved"]');
    const title = span?.getAttribute("title") ?? "";
    expect(title).toContain(WHOLE);
    expect(title).toContain(lib("link.unresolved"));
  });

  it("says only why when it is not cut", () => {
    const host = draw(null, { href: "not a link", title: WHOLE, children: WHOLE });
    expect(host.querySelector('[data-link-state="unresolved"]')?.getAttribute("title")).toBe(lib("link.unresolved"));
  });
});
