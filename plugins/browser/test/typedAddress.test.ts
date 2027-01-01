// addressRefusal (views/typedAddress.ts): what the Browser tab refuses before any call.

import { describe, expect, it } from "vitest";
import { addressRefusal, holdsCredential } from "../views/typedAddress.ts";

describe("holdsCredential", () => {
  it("is true of any text with a user part, a query or a fragment, whether or not it would open", () => {
    const texts = [["u", "a.test"].join("@"), ["u:p", "a.test/x"].join("@"), "https://a.test/?k=1", "a.test#x", "localhost:3000/?",
      "https://a.test/search?q=two words&k=1", ["u", " a.test/x"].join("@"), "who is this?", "javascript:a?b"];
    for (const text of texts) expect(holdsCredential(text)).toBe(true);
  });
  it("is false of a plain address, a phrase without those characters, and nothing", () => {
    for (const text of ["docs.rs/serde", "https://a.test/x", "rust serde docs", "", "about:blank"]) expect(holdsCredential(text)).toBe(false);
  });
});

describe("addressRefusal", () => {
  it.each(["hello world", "  a b  ", "example.com/a b", "foo\tbar", "javascript: alert(1)"])("refuses %j as not an address", (text) => {
    expect(addressRefusal(text)).toBe("addrNotAddress");
  });

  it.each([
    "file:///etc/passwd", "ftp://x", "FILE:///C:/x", "ws://host/", "javascript://%0aalert(1)",
    "javascript:alert(1)", "JavaScript:1", "data:text/html,<b>1</b>", "file:/x", "blob:abc", "view-source:http://a.test", "chrome:settings", "about:config",
  ])("refuses %j by its scheme", (text) => {
    expect(addressRefusal(text)).toBe("addrScheme");
  });

  it.each([
    "localhost:1", "example.com:8080", "192.168.0.1", "docs.rs", "about:blank", "ABOUT:BLANK", " about:blank ",
    "http://a.test/", "HTTPS://a.test/x?q=1 ".trim(), "https://a.test/a%20b", "  docs.rs  ", "", "   ", "mailto:x@y.z",
  ])("lets %j be tried", (text) => {
    expect(addressRefusal(text)).toBeNull();
  });

  it.each(["[::1]:3000", "[::1]:3000/path?q=1", "http://[::1]:3000/", "localhost:3000/a", "my-host.test:8443", "a.test:1/x#y"])("takes %j as a host and port, not a scheme", (text) => {
    expect(addressRefusal(text)).toBeNull();
  });

  it.each([
    ["  docs.rs", null], ["docs.rs  ", null], ["\thttp://a.test/\n", null],
    ["  javascript:alert(1)  ", "addrScheme"], ["\nfile:///etc/passwd", "addrScheme"], ["  a b  ", "addrNotAddress"],
  ] as const)("trims %j before judging it", (text, expected) => {
    expect(addressRefusal(text)).toBe(expected);
  });

  it.each([
    ["HTTP://A.TEST/", null], ["Https://a.test", null], ["FTP://x.test", "addrScheme"], ["JAVASCRIPT:alert(1)", "addrScheme"],
    ["DATA:text/plain,x", "addrScheme"], ["View-Source:http://a.test", "addrScheme"], ["WS://a.test", "addrScheme"],
  ] as const)("reads the scheme of %j whatever its case", (text, expected) => {
    expect(addressRefusal(text)).toBe(expected);
  });

  it("lets a very long address be tried, and refuses one with a space however long", () => {
    const long = `https://a.test/${"a".repeat(100_000)}`;
    expect(addressRefusal(long)).toBeNull();
    expect(addressRefusal(`${long} b`)).toBe("addrNotAddress");
    expect(addressRefusal(`ftp://${"a".repeat(100_000)}`)).toBe("addrScheme");
  });

  it.each(["a.test/\nx", "a.test/\rx", "a.test/\u000bx", "a.test/\u000cx", "a.test/\u00a0x", "a.test/\u2028x"])("refuses %j, which holds a line break or a space of another kind", (text) => {
    expect(addressRefusal(text)).toBe("addrNotAddress");
  });
});
