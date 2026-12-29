// @vitest-environment jsdom
// Layout fixes of the library: a `ui-scroll` with a content width of its own (display.tsx and its
// bridge's `contentWidthOf`), the fitting probe that must add no scrollable overflow (fitMeasure.ts),
// a breadcrumb that keeps its height in a stack (Breadcrumb.tsx) and a code block whose corner sits
// beside the code, not over it (copy/Copy.tsx), a fold's scroll box capped in a page that fills
// (viewLook.ts's FOLD) and a row's box with cut text that may shrink (layout.tsx's ROW_SHRINK).
// jsdom lays nothing out: the classes are the contract.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";
import { MAX_SCROLL_CONTENT_WIDTH } from "@papote/plugin";
import { Scroll } from "../src/ui/lib/display";
import { PANEL_SURFACE, SCROLL_WIDE } from "../src/ui/lib/displayLook";
import { Breadcrumb, BREADCRUMB } from "../src/ui/lib/nav/Breadcrumb";
import { PROBE } from "../src/ui/lib/nav/fitMeasure";
import { CodeBlock } from "../src/ui/lib/copy/Copy";
import { contentWidthOf } from "../src/ui/plugins/RemoteDisplay";
import { Row, ROW_SHRINK } from "../src/ui/lib/layout";
import { FOLD, TAB_PAGE } from "../src/ui/plugins/viewLook";

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

function draw(code: () => ReturnType<typeof createComponent>): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(code, host);
  return host;
}

describe("a scroll box's content width", () => {
  it("takes a positive finite number of px, rounded up and capped; nothing else", () => {
    expect([contentWidthOf(1440), contentWidthOf(320.2), contentWidthOf(99_999)]).toEqual([1440, 321, MAX_SCROLL_CONTENT_WIDTH]);
    for (const bad of [0, -5, Number.NaN, Number.POSITIVE_INFINITY, "1440", null, undefined, {}]) expect(contentWidthOf(bad)).toBeUndefined();
  });

  it("lays its content out at least that wide, in a box that adds no width to its parent", () => {
    const host = draw(() => createComponent(Scroll, { label: "Mockup", contentWidth: 1440, get children() { return "x"; } }));
    const box = host.querySelector<HTMLElement>("section.ui-scroll");
    expect(box?.getAttribute("tabindex")).toBe("0");
    expect(box?.getAttribute("aria-label")).toBe("Mockup");
    expect(SCROLL_WIDE.split(" ").every((c) => box?.classList.contains(c))).toBe(true);
    // As tall as its content: no cap, and the panel right around it does not shrink either.
    expect(box?.className).not.toContain("max-block-");
    expect(PANEL_SURFACE).toContain("has-[>.ui-scroll-wide]:flex-none");
    const content = box?.firstElementChild as HTMLElement | null;
    expect(content?.style.getPropertyValue("--content-w")).toBe("1440px");
    expect(content?.className).toContain("min-inline-[var(--content-w)]");
    expect(content?.textContent).toBe("x");
  });

  it("is unchanged without one: the children straight in the box", () => {
    const host = draw(() => createComponent(Scroll, { label: "List", get children() { return document.createElement("p"); } }));
    const box = host.querySelector<HTMLElement>("section.ui-scroll");
    expect(box?.firstElementChild?.tagName).toBe("P");
    expect(box?.classList.contains("[contain:inline-size]")).toBe(false);
  });
});

describe("the fitting probe", () => {
  it("measures at its natural width, out of every scroll box (fixed, not absolute)", () => {
    const classes = PROBE.split(" ");
    expect(classes).toEqual(expect.arrayContaining(["fixed", "inline-max", "invisible", "pointer-events-none", "whitespace-nowrap"]));
    expect(classes).not.toContain("absolute");
  });
});

describe("a breadcrumb", () => {
  it("keeps its own height in a stack, and grows in a row", () => {
    const host = draw(() => createComponent(Breadcrumb, { label: "Path", items: [{ key: "a", label: "All pages" }, { key: "b", label: "interface" }] }));
    const nav = host.querySelector<HTMLElement>("nav.ui-breadcrumb");
    expect(nav?.className).toBe(BREADCRUMB);
    expect(BREADCRUMB.split(" ")).toEqual(expect.arrayContaining(["flex-1", "[.ui-stack>&]:flex-none"]));
    expect(nav?.querySelector(`ol.fixed`)?.getAttribute("aria-hidden")).toBe("true");
  });
});

describe("a fold in a page that fills (the Wiki's Sources)", () => {
  const fold = FOLD.split(" ");

  it("caps its scroll box at 12rem when the page fills, not when the box itself holds a filling widget", () => {
    // `fills:` first is the page's; after the selector, it would be asked of the box, which never fills.
    expect(fold).toContain("fills:[&_.ui-disclosure_.ui-scroll]:[--scroll-max:12rem]");
    expect(fold.some((c) => c.includes("]:fills:"))).toBe(false);
    expect(TAB_PAGE.split(/\s+/)).toEqual(expect.arrayContaining(fold));
  });

  it("keeps a Markdown document above it a few lines high", () => {
    expect(fold).toContain("[&_.ui-markdown:has(~*>.ui-disclosure)]:min-block-[8rem]");
  });
});

describe("a row's own row or stack with cut text", () => {
  it("may shrink, so the text gives way and what follows stays in the row", () => {
    const host = draw(() => createComponent(Row, { justify: "between", get children() { return "x"; } }));
    const row = host.querySelector<HTMLElement>(".ui-row");
    expect(ROW_SHRINK.split(" ")).toEqual(["[&>.ui-row:has(.truncate)]:min-inline-0", "[&>.ui-stack:has(.truncate)]:min-inline-0"]);
    expect(ROW_SHRINK.split(" ").every((c) => row?.classList.contains(c))).toBe(true);
  });
});

describe("a code block's corner", () => {
  it("stands beside the code, the language before the copy button, nothing over the text", () => {
    const host = draw(() => createComponent(CodeBlock, { text: "a".repeat(400), language: "markdown", label: "Source", copy: () => Promise.resolve(null) }));
    const block = host.querySelector<HTMLElement>(".ui-code-block");
    expect(block?.classList.contains("flex-row")).toBe(true);
    const [pre, corner] = [...(block?.children ?? [])] as HTMLElement[];
    expect(pre?.tagName).toBe("PRE");
    expect(pre?.classList.contains("overflow-auto")).toBe(true);
    expect(corner?.classList.contains("ui-code-block-corner")).toBe(true);
    expect(corner?.querySelector(".ui-code-block-language")?.textContent).toBe("markdown");
    expect(corner?.querySelector("button")).not.toBeNull();
    expect(block?.querySelectorAll(".absolute")).toHaveLength(0);
  });

  it("keeps the corner with no language: the button alone", () => {
    const host = draw(() => createComponent(CodeBlock, { text: "pnpm install", wrap: true, copy: () => Promise.resolve(null) }));
    const corner = host.querySelector(".ui-code-block-corner");
    expect(corner?.querySelector(".ui-code-block-language")).toBeNull();
    expect(corner?.querySelector("button")).not.toBeNull();
    expect(host.querySelector("pre")?.classList.contains("whitespace-pre-wrap")).toBe(true);
  });
});
