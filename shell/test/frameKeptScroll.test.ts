// @vitest-environment jsdom
// The frame's kept scroll places: a shell page's column (frame/Layout.tsx `PageColumn`, Home's
// `frame.page.home`) and the Activity pane's list, per workspace (frame/KeptScrollBox.tsx). Each
// comes back where it was left when drawn again; a fixed page and another workspace keep their own.

import { createComponent, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { KeptScrollBox } from "../src/ui/frame/KeptScrollBox";
import { PageColumn } from "../src/ui/frame/Layout";
import { keptKeys, scrollBy, stubLayout } from "./keptLayout";

let unstub: () => void = () => undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  unstub = stubLayout();
});
afterAll(() => { unstub(); vi.unstubAllGlobals(); localStorage.clear(); });

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; localStorage.clear(); });

/** Draws `part` in a fresh host and answers its first element: the box. */
function draw(part: () => JSX.Element): HTMLElement {
  dispose?.();
  document.body.innerHTML = "";
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(part, host);
  const box = host.firstElementChild;
  if (!(box instanceof HTMLElement)) throw new Error("no box");
  return box;
}

const page = (keep: string | undefined, fixed = false) => () => createComponent(PageColumn, { keep, fixed, children: "page" });
const activity = (workspace: string) => () => createComponent(KeptScrollBox, { workspace, keep: "frame.activity.list", class: "list", children: "rows" });

describe("a shell page's column", () => {
  it("is put back where it was left", () => {
    scrollBy(draw(page("frame.page.home")), 300);
    expect(keptKeys()).toEqual(["papote.ui.element:frame.page.home#scroll"]);
    expect(draw(page("frame.page.home")).scrollTop).toBe(300);
  });

  it("keeps nothing with no name, or while it is fixed", () => {
    scrollBy(draw(page(undefined)), 300);
    scrollBy(draw(page("frame.page.home", true)), 200);
    expect(keptKeys()).toEqual([]);
  });

  it("gives up when the person scrolls first", () => {
    scrollBy(draw(page("frame.page.home")), 300);
    keptKeys();
    const box = draw(page("frame.page.home"));
    scrollBy(box, 50);
    expect(box.scrollTop).toBe(50);
  });
});

describe("the Activity pane's list", () => {
  it("keeps each workspace's place apart", () => {
    scrollBy(draw(activity("alpha")), 400);
    keptKeys();
    expect(draw(activity("beta")).scrollTop).toBe(0);
    expect(draw(activity("alpha")).scrollTop).toBe(400);
    expect(keptKeys().some((k) => k.includes("alpha/frame.activity.list#scroll"))).toBe(true);
  });
});
