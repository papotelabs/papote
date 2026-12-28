// Addresses and links the shell reads from the server, plugins and the person's own clipboard:
// javascript: and data: schemes, traversal, encoded slashes and dots, bidi and control characters,
// malformed escapes, and a path of a million slashes. Each is a route, a refusal or not-found,
// never a throw, never an address off this origin.

import { describe, expect, it } from "vitest";
import { keepShellParams, tabHref } from "../src/state/pluginAddress";
import { keptAddress, lastWorkspacePlace, workspaceOfAddress } from "../src/state/placeMemory";
import { CONVERSATION_ID, PLUGIN_ID, SLUG, keepTab, parseRoute, queryString, safeDecode, workspaceHref } from "../src/state/routes";
import { statusLinkRoute } from "../src/state/statusLink";
import { withoutTrailing } from "../src/state/trimEnd";
import { isWorkspaceLink, workspaceLinkRoute } from "../src/state/workspaceLink";

const BIDI = "\u202E\u2066\u200F";

/** Runs `fn` and answers how many milliseconds it took. */
function timed(fn: () => void): number {
  const start = performance.now();
  fn();
  return performance.now() - start;
}

describe("parseRoute: hostile paths", () => {
  it("never reads a scheme, a host or a script as a route", () => {
    for (const path of ["javascript:alert(1)", "data:text/html,x", "//evil.example/w/dev", "/\\evil.example", "http://evil.example/w/dev", "/javascript:alert(1)"]) {
      expect(parseRoute(path).name, path).toBe("not-found");
    }
  });

  it("refuses a slug that is traversal, encoded traversal, or not a slug", () => {
    for (const path of ["/w/..", "/w/%2e%2e", "/w/.%2e/files", "/w/%2E%2E/files", "/w/a%2Fb", "/w/a%5Cb", "/w/Dev", "/w/-dev", "/w/dev%00", "/w/dev%0a", `/w/${encodeURIComponent(BIDI)}`]) {
      expect(parseRoute(path).name, path).toBe("not-found");
    }
  });

  it("refuses an encoded dot, slash, control or bidi inside a plugin path", () => {
    for (const rest of ["%2e", "%2E%2E", "a/%2e%2e/b", "a%00b", "a%1Fb", "a%7Fb", "%0d%0a"]) {
      expect(parseRoute(`/w/dev/files/${rest}`).name, rest).toBe("not-found");
    }
    const bidi = parseRoute(`/w/dev/files/${encodeURIComponent(`a${BIDI}b`)}`);
    // Bidi controls are not control characters: the plugin gets them as text (the file list shows them escaped).
    expect(bidi).toMatchObject({ name: "workspace", path: [`a${BIDI}b`] });
  });

  it("decodes an encoded slash into one segment, never into two", () => {
    expect(parseRoute("/w/dev/files/a%2Fb%2F..%2Fc")).toEqual({ name: "workspace", slug: "dev", tab: "files", path: ["a/b/../c"] });
  });

  it("calls a malformed escape not-found, wherever it is", () => {
    for (const path of ["/w/dev/%", "/w/dev/%E0%A4%A", "/%zz", "/settings/%ff", "/c/%c3"]) expect(parseRoute(path).name, path).toBe("not-found");
  });

  it("reads Object.prototype names as ordinary segments, and not-found where no tab can be", () => {
    expect(parseRoute("/w/constructor")).toMatchObject({ name: "workspace", slug: "constructor", tab: null });
    expect(parseRoute("/w/dev/__proto__/x")).toMatchObject({ name: "workspace", tab: "__proto__", path: ["x"] });
    expect(parseRoute("/settings/constructor")).toMatchObject({ name: "settings", category: "constructor" });
    expect(parseRoute("/settings/__proto__").name).toBe("not-found");
    expect(parseRoute("/c/constructor").name).toBe("not-found");
    expect(parseRoute("/toString").name).toBe("not-found");
  });

  it("keeps the plugin id of a store page free of controls, spaces, slashes, dots only and over 128", () => {
    for (const id of ["..", "...", "a b", "a/b", "a\\b", "a\u0000b", `a\u202Eb`.replace("\u202E", "\u0007"), "x".repeat(129), ""]) {
      expect(PLUGIN_ID.test(id), JSON.stringify(id)).toBe(false);
    }
    expect(PLUGIN_ID.test("folder:my plugin".replace(" ", "-"))).toBe(true);
    expect(PLUGIN_ID.test("x".repeat(128))).toBe(true);
    expect(SLUG.test("a\n")).toBe(false);
    expect(CONVERSATION_ID.test("c_ab\n")).toBe(false);
  });

  it("settles hugely long and slash-heavy paths in linear time", () => {
    const slashes = `/w/dev/files/${"a/".repeat(100_000)}x`;
    expect(timed(() => parseRoute(slashes))).toBeLessThan(500);
    const trailing = `/w/dev/files/x${"/".repeat(1_000_000)}y`;
    expect(timed(() => parseRoute(trailing))).toBeLessThan(500);
    expect(parseRoute(trailing).name).toBe("not-found");
    const endless = `/w/dev/files/x${"/".repeat(1_000_000)}`;
    expect(timed(() => parseRoute(endless))).toBeLessThan(500);
    expect(parseRoute(`/${"%2F".repeat(100_000)}`).name).toBe("not-found");
  });

  it("reads a trailing run of slashes as no segment, as before", () => {
    expect(parseRoute("/w/dev/files/a///")).toMatchObject({ name: "workspace", path: ["a"] });
    expect(parseRoute("/w/dev/files/a///b")).toMatchObject({ name: "not-found" });
    expect(parseRoute("/w/dev/files/a/")).toMatchObject({ name: "workspace", path: ["a"] });
  });
});

describe("withoutTrailing", () => {
  it("cuts only the run at the end, and nothing from a text without it", () => {
    expect(withoutTrailing("a...", ".")).toBe("a");
    expect(withoutTrailing("...", ".")).toBe("");
    expect(withoutTrailing("", ".")).toBe("");
    expect(withoutTrailing("a.b", ".")).toBe("a.b");
    expect(withoutTrailing(".a", ".")).toBe(".a");
    expect(withoutTrailing("a///", "/")).toBe("a");
  });

  it("takes a million characters in linear time, the shape /x+$/ is quadratic on", () => {
    const hostile = `${".".repeat(1_000_000)}x`;
    expect(timed(() => withoutTrailing(hostile, "."))).toBeLessThan(200);
    expect(withoutTrailing(hostile, ".")).toBe(hostile);
  });
});

describe("the tab segment", () => {
  it("is refused when it is a dot step or holds a control character, as a plugin path segment is", () => {
    for (const path of ["/w/dev/%2E%2E", "/w/dev/..", "/w/dev/.", "/w/dev/%0A", "/w/dev/%7F/a"]) {
      expect(parseRoute(path).name, path).toBe("not-found");
    }
    expect(parseRoute("/w/dev/files")).toEqual({ name: "workspace", slug: "dev", tab: "files", path: [] });
  });
});

describe("keepTab writes the query as the shell's links do", () => {
  it("keeps a space as %20, never +", () => {
    expect(keepTab("/w/dev?c=c_2", { pathname: "/w/dev/files", search: "?q=two%20words" })).toBe("/w/dev/files?q=two%20words&c=c_2");
  });
});

describe("workspaceHref, queryString and keepTab: hostile parts", () => {
  it("encodes a slug, a tab and a conversation that hold slashes, quotes, bidi and newlines", () => {
    const href = workspaceHref("a/b?c#d", "c_1&x=2", "t\nab");
    expect(href).toBe("/w/a%2Fb%3Fc%23d/t%0Aab?c=c_1%262x%3D2".replace("%262x%3D2", "%26x%3D2"));
    expect(workspaceHref("dev", null, BIDI)).not.toContain("\u202E");
    expect(workspaceHref("dev", "", "")).toBe("/w/dev");
  });

  it("writes a plus as %2B and a space as %20 in a query", () => {
    expect(queryString(new URLSearchParams({ q: "a b+c" }))).toBe("?q=a%20b%2Bc");
    expect(queryString(new URLSearchParams())).toBe("");
  });

  it("leaves a link to another workspace, or a path off the workspace's own, alone", () => {
    const here = { pathname: "/w/dev/files/a.md", search: "?c=c_1&x=1" };
    for (const to of ["javascript:alert(1)", "/w/other?c=2", "/w/dev/../other?c=1", "/w/dev/files?c=2"]) {
      expect(keepTab(to, here), to).toBe(to);
    }
    // Another site's address with this workspace's path becomes an in-app path: the host is dropped, never followed.
    for (const to of ["https://evil.example/w/dev?c=1", "//evil.example/w/dev?c=2"]) {
      const kept = keepTab(to, here);
      expect(kept.startsWith("/w/dev/files/a.md"), to).toBe(true);
      expect(kept).not.toContain("evil");
    }
    expect(keepTab("/w/dev?c=c_2#h", here)).toBe("/w/dev/files/a.md?c=c_2&x=1#h");
    expect(keepTab("/w/dev?rpane=activity", here, null)).toContain("rpane=activity");
  });

  it("builds a tab address from a plugin path and query that hold hostile text", () => {
    const href = tabHref("dev", "files", ["a/b", "..", `x${BIDI}`], { __proto__x: "1", "k": "a&b=c" }, "?c=c_1&evil=2");
    expect(href.startsWith("/w/dev/files/a%2Fb/../")).toBe(true);
    expect(href).toContain("k=a%26b%3Dc");
    expect(href).toContain("c=c_1");
    expect(href).not.toContain("evil");
  });

  it("keeps the shell's parameters when it follows a route, and takes no host from it", () => {
    expect(keepShellParams("/w/dev/files", { pathname: "/w/dev/git", search: "?c=c_1&line=5" })).toBe("/w/dev/files?c=c_1");
    expect(keepShellParams("//evil.example/x", { pathname: "/w/dev/git", search: "?c=c_1&wt=fix-x" })).not.toContain("evil.example/x?");
  });
});

describe("status links and workspace links", () => {
  it("accepts only an in-app path, refusing protocol-relative, backslash and control forms", () => {
    for (const link of ["javascript:alert(1)", "data:text/html,x", "//evil.example", "/\\evil.example", "/\t/evil.example", "/\n/evil.example", "https://x", "/", "", "x", "/\u0000", `/${"a".repeat(10)}\u007f`]) {
      expect(statusLinkRoute(link), JSON.stringify(link)).toBeNull();
    }
    for (const link of [undefined, null, 5 as unknown as string, {} as unknown as string]) expect(statusLinkRoute(link)).toBeNull();
    expect(statusLinkRoute("/%2F%2Fevil.example")).toBe("/%2F%2Fevil.example");
    expect(statusLinkRoute(`/w/dev${BIDI}`)).toBe(`/w/dev${BIDI}`);
  });

  it("resolves papote: links inside the workspace, and refuses every way out of it", () => {
    expect(workspaceLinkRoute("papote:files/a.md", "dev")).toBe("/w/dev/files/a.md");
    expect(workspaceLinkRoute("papote:", "dev")).toBe("/w/dev");
    expect(workspaceLinkRoute("PAPOTE:settings/plugins?ws=other", "dev")).toBe("/settings/plugins?ws=dev");
    for (const href of ["papote:/files", "papote:..", "papote:%2e%2E/x", "papote:a/../b", "papote:a//b", "papote:a\\b", "papote:a\n/b", "papote:.%2e", "papote:files/%2e", "papote:\u0000"]) {
      expect(workspaceLinkRoute(href, "dev"), JSON.stringify(href)).toBeNull();
    }
    expect(workspaceLinkRoute("papote:files", null)).toBeNull();
    expect(workspaceLinkRoute("papote:files", "")).toBeNull();
    expect(workspaceLinkRoute("https://evil.example", "dev")).toBeNull();
    expect(isWorkspaceLink("papote")).toBe(false);
    expect(isWorkspaceLink("Papote:x")).toBe(true);
  });

  it("keeps a query and fragment of a workspace link as text, never as another path", () => {
    expect(workspaceLinkRoute("papote:files?x=/../..#/../y", "dev")).toBe("/w/dev/files?x=/../..#/../y");
    expect(timed(() => workspaceLinkRoute(`papote:${"a/".repeat(200_000)}b`, "dev"))).toBeLessThan(500);
  });
});

describe("place memory: addresses kept between runs", () => {
  it("keeps only an in-app path of reasonable length", () => {
    for (const value of ["//evil.example", "https://x", "javascript:1", "/a\\b", `/${"x".repeat(5000)}`, null, 5, {}, []]) {
      expect(keptAddress(value), JSON.stringify(value)).toBeNull();
    }
    expect(keptAddress("/w/dev?c=c_1")).toBe("/w/dev?c=c_1");
  });

  it("names the workspace of an address, decoded, and none for a malformed escape", () => {
    expect(workspaceOfAddress("/w/dev/files")).toBe("dev");
    expect(workspaceOfAddress("/w/%E0%A4%A")).toBeNull();
    expect(workspaceOfAddress("/settings")).toBeNull();
    expect(workspaceOfAddress("/w/..")).toBeNull();
  });

  it("answers null for a workspace never visited, even when its slug is an Object.prototype name", () => {
    for (const slug of ["constructor", "__proto__", "toString", "hasOwnProperty", "valueOf"]) expect(lastWorkspacePlace(slug)).toBeNull();
  });
});

describe("safeDecode", () => {
  it("is null for a malformed escape and the text otherwise", () => {
    expect(safeDecode("%")).toBeNull();
    expect(safeDecode("%C0%AF")).toBeNull();
    expect(safeDecode("%E2%80%AE")).toBe("\u202E");
    expect(safeDecode("a%2Fb")).toBe("a/b");
    expect(timed(() => safeDecode("%41".repeat(300_000)))).toBeLessThan(500);
  });
});
