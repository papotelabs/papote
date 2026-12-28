// @vitest-environment jsdom
// A `ui-stack` stretches its items; a link (its chip too) and a pill (`ui-badge`, `ui-status`) right
// under a stack that aligns nothing keep their content's width at the start edge instead
// (ui/lib/layout.tsx's HUG), so a link takes clicks and shows its focus ring on its text only and a
// badge is not a bar. The stack's own child selectors are run against the parts as drawn.

import type { ResolvedLink } from "@bindings/ResolvedLink";
import { createComponent, type JSX } from "solid-js";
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
const { Badge, Row, Stack, Text, hugLook } = await import("../src/ui/lib/layout");
const { Status } = await import("../src/ui/lib/meters/Meters");
const { LinkScopeContext } = await import("../src/ui/links/linkContext");

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

const NAMES = ["outside", "cut", "owned", "unresolved", "badge", "status", "text", "row"] as const;
type Name = (typeof NAMES)[number];

/** The stack's children, in NAMES' order. */
const items = (): JSX.Element => [
  createComponent(Link, { href: "https://status.example/", standalone: true, children: "Status page" }),
  createComponent(Link, { href: "https://status.example/a-long-incident", standalone: true, truncate: true, children: "A long incident" }),
  createComponent(Link, { href: "file:notes.md", standalone: true, children: "notes" }),
  createComponent(Link, { href: "not a link", standalone: true, children: "nowhere" }),
  createComponent(Badge, { tone: "warning", children: "Not configured" }),
  createComponent(Status, { state: "idle", children: "Operational" }),
  createComponent(Text, { children: "Key: none" }),
  createComponent(Row, { get children() { return createComponent(Badge, { children: "in a row" }); } }),
];

function draw(align?: "start" | "center" | "end"): { stack: HTMLElement; part: Record<Name, Element> } {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(LinkScopeContext.Provider, {
    value: { workspace: () => "dev", conversation: () => null, plugins: () => undefined },
    get children() { return createComponent(Stack, { align, get children() { return items(); } }); },
  }), host);
  const stack = host.querySelector<HTMLElement>(".ui-stack");
  if (stack === null) throw new Error("no stack was drawn");
  const drawn = [...stack.children];
  expect(drawn).toHaveLength(NAMES.length);
  return { stack, part: Object.fromEntries(NAMES.map((name, i) => [name, drawn[i]])) as Record<Name, Element> };
}

/** The stack's classes on its children (`[&>.x]:utility`), as selector and utility. */
function childRules(stack: Element): { selector: string; utility: string }[] {
  return [...stack.classList].flatMap((k) => {
    const m = /^\[&>([^\]]+)\]:(.+)$/.exec(k);
    return m?.[1] !== undefined && m[2] !== undefined ? [{ selector: m[1], utility: m[2] }] : [];
  });
}

/** Whether a child of the stack (`draw` checks it is one) is given `utility` by one of the stack's child rules. */
const given = (stack: Element, child: Element, utility: string): boolean =>
  childRules(stack).some((r) => r.utility === utility && child.matches(r.selector));

describe("a link or a pill right under a stack", () => {
  it("keeps its content's width at the start edge when the stack aligns nothing", () => {
    const { stack, part } = draw();
    for (const name of ["outside", "cut", "owned", "unresolved", "badge", "status"] as const) {
      expect(given(stack, part[name], "self-start"), name).toBe(true);
    }
  });

  it("is never wider than the stack, so a cut link still ends where the stack does", () => {
    const { stack, part } = draw();
    expect(part.cut.classList.contains("truncate")).toBe(true);
    for (const name of ["outside", "cut", "unresolved", "badge", "status"] as const) {
      expect(given(stack, part[name], "max-inline-full") || part[name].classList.contains("max-inline-full"), name).toBe(true);
    }
    // The chip caps itself: its line's width, less the punctuation drawn with it (chipLook.ts's CHIP_BOX).
    expect([...part.owned.classList].some((k) => k.startsWith("max-inline-[calc(100%_-_"))).toBe(true);
  });

  it("leaves the rest stretched: a text, a row, and a badge deeper than a child", () => {
    const { stack, part } = draw();
    expect(given(stack, part.text, "self-start")).toBe(false);
    expect(given(stack, part.row, "self-start")).toBe(false);
    // Child selectors only: none reaches a badge inside the row.
    expect(part.row.querySelector(".ui-badge")).not.toBeNull();
    expect([...stack.classList].some((k) => /^\[&_[^\]]*\]:self-/.test(k))).toBe(false);
    expect(stack.classList.contains("items-start")).toBe(false);
  });

  it("is placed by the stack's own align when it sets one", () => {
    for (const align of ["start", "center", "end"] as const) {
      const { stack } = draw(align);
      expect(childRules(stack).filter((r) => r.utility.startsWith("self-"))).toEqual([]);
      expect(stack.classList.contains(`items-${align}`)).toBe(true);
      expect(hugLook(align)).toBeUndefined();
      dispose?.();
      dispose = undefined;
    }
    expect(hugLook(undefined)).toContain("[&>.ui-link]:self-start");
  });
});
