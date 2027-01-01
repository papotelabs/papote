// @vitest-environment jsdom
// A web address in the address (the Browser tab's `?open=<url>`, a clicked link, maybe holding a
// token) never reaches storage (state/webAddressParams.ts): a tab's place holding one stays in
// memory and leaves the stored place as it was; the window's last address is kept without it.

import { describe, expect, it } from "vitest";
import { LAST_PLACE_KEY, WORKSPACE_PLACES_KEY, rememberPlace } from "../src/state/placeMemory";
import { rememberTabPlace, tabPlaceHref } from "../src/state/tabPlaces";
import { isWebAddress, withoutWebAddresses } from "../src/state/webAddressParams";

const TOKEN = "tok3n-secret";
const LINK = `https://example.com/a?token=${TOKEN}`;

/** Whether any stored key or value holds `text`. */
function storedHolds(text: string): boolean {
  for (let i = 0; i < localStorage.length; i++) {
    const key = localStorage.key(i) ?? "";
    if (key.includes(text) || (localStorage.getItem(key) ?? "").includes(text)) return true;
  }
  return false;
}

describe("a tab's place holding a web address", () => {
  it("stays in memory, leaves the stored place, and is stored once the view clears it", () => {
    rememberTabPlace("dev", "browser", ["history"], {});
    rememberTabPlace("dev", "browser", [], { open: LINK });
    expect(tabPlaceHref("dev", "browser", null)).toContain("open=");
    expect(storedHolds(TOKEN)).toBe(false);
    expect(storedHolds("history")).toBe(true);
    rememberTabPlace("dev", "browser", ["page"], {});
    expect(storedHolds("page")).toBe(true);
    expect(tabPlaceHref("dev", "browser", null)).toBe("/w/dev/browser/page");
  });
});

describe("the window's last address", () => {
  it("is kept without a parameter holding a web address", () => {
    rememberPlace(`/w/dev/browser?c=c_1&open=${encodeURIComponent(LINK)}`);
    expect(storedHolds(TOKEN)).toBe(false);
    expect(localStorage.getItem(LAST_PLACE_KEY)).toBe("/w/dev/browser?c=c_1");
    expect(localStorage.getItem(WORKSPACE_PLACES_KEY)).toContain("/w/dev/browser?c=c_1");
  });
});

describe("webAddressParams", () => {
  it("reads a scheme then // as a web address", () => {
    expect(isWebAddress("https://x.y")).toBe(true);
    expect(isWebAddress(" ftp://x")).toBe(true);
    expect(isWebAddress("mailto:a@b.c")).toBe(false);
    expect(isWebAddress("src/main.rs")).toBe(false);
  });

  it("drops only the parameters holding one, the rest and the fragment kept", () => {
    expect(withoutWebAddresses(`/w/dev/browser?open=${encodeURIComponent(LINK)}&q=a b#m`)).toBe("/w/dev/browser?q=a%20b#m");
    expect(withoutWebAddresses("/w/dev/files?line=3")).toBe("/w/dev/files?line=3");
    expect(withoutWebAddresses(`/w/dev/browser?open=${encodeURIComponent(LINK)}`)).toBe("/w/dev/browser");
  });
});
