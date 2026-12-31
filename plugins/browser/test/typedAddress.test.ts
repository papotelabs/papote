// addressRefusal (views/typedAddress.ts): what the Browser tab refuses before any call.

import { describe, expect, it } from "vitest";
import { addressRefusal } from "../views/typedAddress.ts";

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
});
