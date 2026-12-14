import { describe, expect, it } from "vitest";
import { queryWords } from "../src/state/marketplace";
import { MAX_QUERY, MAX_WORDS, cleanQuery, queryParamOf } from "../src/state/query";
import { marketplaceHref, parseRoute, parseSearchQuery, searchWithQuery, settingsRouteHref, storeHref } from "../src/state/routes";

describe("the Marketplace search in the address, ?q=", () => {
  it("writes the Marketplace and store page with q, and leaves it out when blank", () => {
    expect(marketplaceHref("dev", "dice")).toBe("/settings/plugins/marketplace?ws=dev&q=dice");
    expect(marketplaceHref("dev", "two words")).toBe("/settings/plugins/marketplace?ws=dev&q=two%20words");
    expect(marketplaceHref("dev", "   ")).toBe("/settings/plugins/marketplace?ws=dev");
    expect(marketplaceHref("dev", null)).toBe("/settings/plugins/marketplace?ws=dev");
    expect(marketplaceHref(null, "x")).toBe("/settings/plugins/marketplace?q=x");
    expect(storeHref("demo", "dev", " dice ")).toBe("/settings/plugins/marketplace/demo?ws=dev&q=dice");
    expect(storeHref("demo", "dev")).toBe("/settings/plugins/marketplace/demo?ws=dev");
  });

  it("reads q back as written: the round trip", () => {
    for (const text of ["dice", "two words", "a&q=b", "1+1", "a/b%2Fc", "é ü 😀", "<script>alert(1)</script>", "#frag?x=y", "a=b;c"]) {
      for (const href of [marketplaceHref("dev", text), storeHref("demo", "dev", text)]) {
        const url = new URL(href, "http://localhost");
        expect(parseRoute(url.pathname).name).toBe("settings");
        expect(parseSearchQuery(url.search), text).toBe(text);
        expect(new URLSearchParams(url.search).get("ws")).toBe("dev");
        expect(url.hash).toBe("");
      }
    }
  });

  it("reads hostile values as plain, cleaned text", () => {
    // `+` is a space in a query; an escaped one is a plus.
    expect(parseSearchQuery("?q=a+b")).toBe("a b");
    expect(parseSearchQuery("?q=1%2B1")).toBe("1+1");
    // The first q wins; a q smuggled inside another stays its text.
    expect(parseSearchQuery("?q=a&q=b")).toBe("a");
    expect(parseSearchQuery("?q=a%26q%3Db")).toBe("a&q=b");
    // Controls become spaces, then the edges go; bidi controls go too.
    expect(parseSearchQuery("?q=%00")).toBeNull();
    expect(parseSearchQuery("?q=a%00b%0A%0Dc")).toBe("a b c");
    expect(parseSearchQuery("?q=%E2%80%AEevil")).toBe("evil");
    // Markup and encoded slashes are text, never interpreted.
    expect(parseSearchQuery("?q=%3Cscript%3Ealert(1)%3C%2Fscript%3E")).toBe("<script>alert(1)</script>");
    expect(parseSearchQuery("?q=..%2F..%2Fsettings")).toBe("../../settings");
    expect(parseSearchQuery("?q=%2Fsettings%2Fadvanced")).toBe("/settings/advanced");
    // Pattern syntax is text too (its `+` was a space), and searching it does not throw.
    expect(parseSearchQuery("?q=.*(a%2B)%2B$")).toBe(".*(a+)+$");
    expect(() => queryWords(".*(a+)+$ [")).not.toThrow();
    // A malformed escape: URLSearchParams keeps what it cannot decode as text.
    expect(parseSearchQuery("?q=%E0%A4%A")).not.toBeNull();
    // Blank or absent.
    expect(parseSearchQuery("?q=")).toBeNull();
    expect(parseSearchQuery("?q=%20%20")).toBeNull();
    expect(parseSearchQuery("?ws=dev")).toBeNull();
    expect(parseSearchQuery("")).toBeNull();
  });

  it("cuts a very long q to the search's limits", () => {
    const long = parseSearchQuery(`?q=${"x".repeat(100_000)}`);
    expect(long).toHaveLength(MAX_QUERY);
    const words = Array.from({ length: 40 }, (_, i) => `w${i}`).join("%20");
    expect(parseSearchQuery(`?q=${words}`)?.split(" ")).toHaveLength(MAX_WORDS);
    // A cut through an emoji leaves no lone surrogate, which encodeURIComponent would throw on.
    const emoji = parseSearchQuery(`?q=${"x".repeat(MAX_QUERY - 1)}${encodeURIComponent("😀")}`);
    expect(emoji).toBe("x".repeat(MAX_QUERY - 1));
    expect(() => marketplaceHref("dev", `${"x".repeat(MAX_QUERY - 1)}😀`)).not.toThrow();
    expect(() => marketplaceHref("dev", "\uD800 lone")).not.toThrow();
  });

  it("sets and removes q on an address, keeping the rest", () => {
    expect(searchWithQuery("?ws=dev", "dice")).toBe("?ws=dev&q=dice");
    expect(searchWithQuery("?ws=dev&q=old", "new words")).toBe("?ws=dev&q=new%20words");
    expect(searchWithQuery("?ws=dev&q=a&q=b", "c")).toBe("?ws=dev&q=c");
    expect(searchWithQuery("?ws=dev&q=old", "  ")).toBe("?ws=dev");
    expect(searchWithQuery("?q=old", "")).toBe("");
    expect(searchWithQuery("", "1+1")).toBe("?q=1%2B1");
    expect(parseSearchQuery(searchWithQuery("?ws=dev", "1+1 a&b"))).toBe("1+1 a&b");
  });

  it("keeps q when the workspace switches on the Marketplace or a store page, and only there", () => {
    expect(settingsRouteHref({ category: "plugins", page: "marketplace", plugin: null }, "workspace/folder", "work", "dice")).toBe("/settings/plugins/marketplace?ws=work&q=dice");
    expect(settingsRouteHref({ category: "plugins", page: "marketplace", plugin: "demo" }, "workspace/folder", "work", "dice")).toBe("/settings/plugins/marketplace/demo?ws=work&q=dice");
    expect(settingsRouteHref({ category: "workspace", page: "limits", plugin: null }, "workspace/folder", "work", "dice")).toBe("/settings/workspace/limits?ws=work");
  });
});

describe("cleanQuery, the one limit of typed and addressed text", () => {
  it("keeps one trailing space while typing, and no leading one", () => {
    expect(cleanQuery("foo ")).toBe("foo ");
    expect(cleanQuery("  foo   bar  ")).toBe("foo bar ");
    expect(cleanQuery("a\tb")).toBe("a b");
  });

  it("gives the address's q without its edges, or null", () => {
    expect(queryParamOf(" dice ")).toBe("dice");
    expect(queryParamOf("\u0000\u202E ")).toBeNull();
  });

  it("matches what the search reads: the words of q are the words searched", () => {
    const text = Array.from({ length: 20 }, (_, i) => `w${i}`).join(" ");
    const q = queryParamOf(text) ?? "";
    expect(queryWords(q)).toEqual(queryWords(text));
  });
});
