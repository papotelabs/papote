// Row 114: a status item's link is followed only as an in-app route.

import { describe, expect, it } from "vitest";
import { statusLinkRoute } from "../src/state/statusLink";

describe("statusLinkRoute", () => {
  it("accepts in-app routes", () => {
    for (const link of [
      "/w/dev",
      "/w/dev/files/src/main.rs?line=4",
      "/c/c_01JD3X9A2K#m_01",
      "/a",
      "/?c=x",
      "/#top",
      // Escapes are a path on this origin; they are not decoded into `//`.
      "/%2F%2Fhost",
      "/%5Chost",
      "/%09/host",
      "/w/x//y",
    ]) {
      expect(statusLinkRoute(link), link).toBe(link);
    }
  });

  it("refuses anything that leaves the app or is not a route", () => {
    for (const link of [
      "/",
      "",
      "//other-host",
      "//other-host/w/dev",
      "/\\other-host",
      "/\\\\other-host",
      "https://example.com/w/dev",
      "http:/w/dev",
      "javascript:alert(1)",
      "JAVASCRIPT:alert(1)",
      "data:text/html,hi",
      "w/dev",
      "./w/dev",
      " /w/dev",
      "\\/host",
      "\\\\host",
      // The URL parser drops tab, LF and CR anywhere: these would read as `//host`.
      "/\t/host",
      "/\n/host",
      "/\r/host",
      "/w/\u0000dev",
      "/w/dev\u007f",
    ]) {
      expect(statusLinkRoute(link), JSON.stringify(link)).toBeNull();
    }
  });

  it("refuses a dot segment the URL parser would climb on, encoded or not", () => {
    for (const link of [
      "/w/a/files/%2e%2e/%2e%2e/settings",
      "/w/a/files/%2E%2E/x",
      "/w/a/files/.%2e/x",
      "/w/a/files/%2e./x",
      "/w/a/files/../x",
      "/w/a/files/./x",
      "/w/a/files/%2e",
      "/w/a/files\\..\\..\\settings",
      "/w/a/files\\%2e%2e/x",
      "/w/a/..?c=x",
    ]) {
      expect(statusLinkRoute(link), link).toBeNull();
    }
    // What navigate (new URL) would have made of the first: out of the tab.
    expect(new URL("/w/a/files/%2e%2e/%2e%2e/settings", "http://papote.invalid/").pathname).toBe("/w/settings");
  });

  it("keeps dots in names, and in the query and fragment", () => {
    for (const link of ["/w/a/files/..env", "/w/a/files/a.%2e", "/w/a/files/x?p=../..", "/w/a/files/x#%2e%2e/..", "/w/a/files/.git"]) {
      expect(statusLinkRoute(link), link).toBe(link);
    }
  });

  it("refuses a missing link", () => {
    expect(statusLinkRoute(null)).toBeNull();
    expect(statusLinkRoute(undefined)).toBeNull();
  });
});
