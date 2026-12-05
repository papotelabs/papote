// What the Log tab does with a link of its `ui-log` (views/logLinks.ts): a URL the shell opened, a
// workspace file opened in Files at its line, and the paths it cannot place.

import { describe, expect, it } from "vitest";
import { isAbsolutePath, linkOutcome } from "../views/logLinks.ts";

describe("a log link", () => {
  it("is a URL the shell opened", () => {
    expect(linkOutcome({ kind: "url", href: "http://localhost:5173/", text: "http://localhost:5173/", at: 3 }))
      .toEqual({ kind: "url", href: "http://localhost:5173/" });
  });

  it("opens a resolved path in Files at its line", () => {
    const outcome = linkOutcome({ kind: "path", path: "../../crates/papote-core/src/lib.rs", resolved: "crates/papote-core/src/lib.rs", line: 12, col: 5, text: "x", at: 1 });
    expect(outcome).toEqual({ kind: "file", path: "crates/papote-core/src/lib.rs", line: 12, href: "papote:files/crates/papote-core/src/lib.rs?line=12" });
  });

  it("encodes each segment, and leaves the line out when there is none", () => {
    const outcome = linkOutcome({ kind: "path", path: "a b/c#.ts", resolved: "a b/c#.ts", text: "x", at: 1 });
    expect(outcome).toMatchObject({ kind: "file", href: "papote:files/a%20b/c%23.ts" });
  });

  it("opens nothing for an absolute path or one above the workspace", () => {
    expect(linkOutcome({ kind: "path", path: "C:\\work\\a.rs", line: 3, text: "x", at: 1 })).toEqual({ kind: "absolute", path: "C:\\work\\a.rs" });
    expect(linkOutcome({ kind: "path", path: "/home/x/a.rs", text: "x", at: 1 }).kind).toBe("absolute");
    expect(linkOutcome({ kind: "path", path: "../../../a.js", text: "x", at: 1 })).toEqual({ kind: "outside", path: "../../../a.js" });
  });

  it("tells an absolute path by its start", () => {
    for (const p of ["C:\\a", "c:/a", "/a", "\\\\server\\share"]) expect(isAbsolutePath(p)).toBe(true);
    for (const p of ["a/b", "./a", "../a", "C:a"]) expect(isAbsolutePath(p)).toBe(false);
  });
});
