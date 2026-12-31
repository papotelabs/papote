// Settings' side list and the grid it stands in switch at one width of their own, 44rem of the
// page (ui/settings/look.ts, SIDE_LIST_BELOW_REM), not at `regular` (48rem): at 1280 px, beside the
// tabs rail and the conversations panel, the page is about 46rem and keeps its list beside it.
// jsdom evaluates no container query: the class lists are read as text.

import { describe, expect, it } from "vitest";
import * as look from "../src/ui/settings/look";

const SIDE_LIST = {
  LAYOUT_SIDE: look.LAYOUT_SIDE,
  SIDENAV: look.SIDENAV,
  SIDENAV_TREE: look.SIDENAV_TREE,
  SIDENAV_CATS: look.SIDENAV_CATS,
  NAV_DETAIL: look.NAV_DETAIL,
  SIDENAV_LINK: look.SIDENAV_LINK,
  SIDENAV_SUB: look.SIDENAV_SUB,
  SIDENAV_SUBLINK: look.SIDENAV_SUBLINK,
  SIDENAV_TOP: look.SIDENAV_TOP,
  SIDENAV_SEARCH: look.SIDENAV_SEARCH,
  SIDENAV_ASK: look.SIDENAV_ASK,
  SIDENAV_FOUND: look.SIDENAV_FOUND,
  SIDENAV_FOUND_GROUP: look.SIDENAV_FOUND_GROUP,
  SIDENAV_FOUND_NAME: look.SIDENAV_FOUND_NAME,
  SIDENAV_FOUND_LINK: look.SIDENAV_FOUND_LINK,
  SIDENAV_NONE: look.SIDENAV_NONE,
};
const at = `${String(look.SIDE_LIST_BELOW_REM)}rem`;
/** The page container's width queries a class list holds (`@max-[44rem]/page`, `@min-regular/page`…). */
const queries = (classes: string) => [...classes.matchAll(/@(min|max)-(\[[^\]]+\]|[a-z]+)\/page/g)].map((m) => `${m[1] ?? ""}-${m[2] ?? ""}`);

describe("Settings' side list", () => {
  it("switches at 44rem of the page, under the regular breakpoint", () => {
    expect(look.SIDE_LIST_BELOW_REM).toBe(44);
  });

  it.each(Object.entries(SIDE_LIST))("%s follows that width alone, never `regular`", (_name, classes) => {
    for (const q of queries(classes)) expect([`max-[${at}]`, `min-[${at}]`, "max-[60rem]"]).toContain(q);
    expect(classes).not.toMatch(/regular\/page/);
  });

  it("turns into rows above the page together with its grid, telling the toasts at the same width", () => {
    expect(look.LAYOUT_SIDE).toContain(`@max-[${at}]/page:grid-cols-[minmax(0,1fr)]`);
    // The narrower two columns hold from the list's own width up to 60rem.
    expect(look.LAYOUT_SIDE).toContain(`@min-[${at}]/page:@max-[60rem]/page:grid-cols-[12rem_minmax(0,1fr)]`);
    expect(look.SIDENAV).toContain(`@max-[${at}]/page:[--toast-nav:none]`);
    expect(look.SIDENAV).toContain(`@max-[${at}]/page:static`);
    expect(look.SIDENAV_CATS).toContain(`@max-[${at}]/page:flex-row`);
  });
});
