// The `file:` link the views hand to menus and prepared conversations (views/util.ts): a name
// with `#` or `%` must read back as itself (review P1); the backend's `links::file_link` writes
// the same string, which its test checks.

import { describe, expect, it } from "vitest";
import { fileMenuContext } from "../views/headMenu.ts";
import { fileUri } from "../views/util.ts";

describe("fileUri", () => {
  it("escapes only what the link parser would read otherwise", () => {
    expect(fileUri("C#/100%.md")).toBe("file:C%23/100%25.md");
    expect(fileUri("a\\b\tc.rs")).toBe("file:a%5Cb%09c.rs");
    expect(fileUri("src/a b/é.rs")).toBe("file:src/a b/é.rs");
  });

  it("is the link of the open file's menu", () => {
    expect(fileMenuContext("C#/x.md")).toEqual({ path: "C#/x.md", link: "file:C%23/x.md" });
  });
});
