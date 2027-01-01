// @vitest-environment jsdom
// The Settings page's scroll, kept per page (ui/settings/PageScroll.tsx): the column comes back
// where each page was read; another page or another workspace starts at its top; a Papote page is
// kept on this machine, the others in their workspace; a link to a part gets what stops the restore.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { PageScroll, pageScrollName, pageScrollScope } from "../src/ui/settings/PageScroll";
import { keptKeys, scrollBy, stubLayout } from "./keptLayout";
import { resetKept } from "./keptReset";

let unstub: () => void = () => undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  unstub = stubLayout();
});
afterAll(() => { unstub(); vi.unstubAllGlobals(); });

let dispose: (() => void) | undefined;
const unmount = () => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; };
afterEach(() => { unmount(); resetKept(); });

/** Draws the page's scroll inside a scrolling column, and answers the column. */
function draw(page: readonly unknown[], category: string | null, workspace = "dev", bind: (stop: () => void) => void = () => undefined): HTMLElement {
  unmount();
  const column = document.createElement("div");
  column.style.overflowY = "auto";
  const main = document.createElement("main");
  column.append(main);
  document.body.append(column);
  dispose = render(() => createComponent(PageScroll, { name: pageScrollName(page), category, workspace, bind }), main);
  return column;
}

const limits = ["workspace", "limits", null, false, null, null] as const;
const general = ["papote", "general", null, false, null, null] as const;

describe("the Settings page's scroll", () => {
  it("comes back where the page was read, in its workspace", () => {
    scrollBy(draw(limits, "workspace"), 240);
    const keys = keptKeys();
    expect(keys).toHaveLength(1);
    expect(keys[0]?.includes("dev/settings.page:")).toBe(true);
    expect(draw(limits, "workspace").scrollTop).toBe(240);
  });

  it("starts at its top on another page and in another workspace", () => {
    scrollBy(draw(limits, "workspace"), 240);
    expect(draw(["workspace", "folder", null, false, null, null], "workspace").scrollTop).toBe(0);
    expect(draw(limits, "workspace", "other").scrollTop).toBe(0);
  });

  it("keeps a Papote page on this machine, for every workspace", () => {
    scrollBy(draw(general, "papote"), 300);
    expect(keptKeys()).toEqual([`papote.ui.element:${pageScrollName(general)}#scroll`]);
    expect(draw(general, "papote", "other").scrollTop).toBe(300);
  });

  it("hands over what stops a restore, for a link to a part of the page", () => {
    const bind = vi.fn<(stop: () => void) => void>();
    draw(limits, "workspace", "dev", bind);
    expect(bind).toHaveBeenCalledTimes(1);
    expect(() => { bind.mock.calls[0]?.[0](); }).not.toThrow();
  });

  it("scopes by category", () => {
    expect(pageScrollScope("papote", "dev")).toBeNull();
    expect(pageScrollScope("agents", "dev")).toEqual({ scope: "workspace", id: "dev" });
    expect(pageScrollScope(null, "dev")).toEqual({ scope: "workspace", id: "dev" });
  });
});
