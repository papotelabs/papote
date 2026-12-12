// Links in a log's lines (wiki: Log widget, "Links"): https always, http only on loopback hosts,
// other schemes and other http hosts as text, paths in Windows and POSIX forms with line and
// column, and a program's OSC 8 links under the same rule.

import { describe, expect, it } from "vitest";
import { parseLine, PLAIN } from "../src/log/ansi";
import { decorate, linksOf } from "../src/log/decorate";
import { detectLinks, LINK_LINE_MAX, LINKS_PER_LINE, logUrlOf, resolveLogPath } from "../src/log/links";

const kinds = (text: string) => detectLinks(text).map((l) => (l.kind === "url" ? `url ${l.href}` : `path ${l.path}${l.line === undefined ? "" : `:${l.line}`}${l.col === undefined ? "" : `:${l.col}`}`));
const words = (text: string) => detectLinks(text).map((l) => text.slice(l.from, l.to));

describe("URLs", () => {
  it("takes https anywhere and http on localhost, 127.0.0.1 and [::1]", () => {
    expect(kinds("see https://vite.dev/guide/dep-pre-bundling.html#customizing-the-behavior")).toEqual(["url https://vite.dev/guide/dep-pre-bundling.html#customizing-the-behavior"]);
    expect(kinds("  ➜  Local:   http://localhost:1420/")).toEqual(["url http://localhost:1420/"]);
    expect(kinds("listening on http://127.0.0.1:8080/")).toEqual(["url http://127.0.0.1:8080/"]);
    expect(kinds("bound to http://[::1]:3000/api")).toEqual(["url http://[::1]:3000/api"]);
  });

  it("leaves http on another host as plain text, not a link and not a path", () => {
    expect(detectLinks("  ➜  Network: http://192.168.1.20:1420/")).toEqual([]);
    expect(detectLinks("GET http://example.com/a/b.js:3 failed")).toEqual([]);
  });

  it("takes no other scheme", () => {
    expect(detectLinks("javascript:alert(1) file:///etc/passwd data:text/html,x ftp://a.b/c")).toEqual([]);
    expect(logUrlOf("javascript:alert(1)")).toBeNull();
    expect(logUrlOf("https://user:pw@example.com/")).toBeNull();
    expect(logUrlOf("http://localhost.evil.com/")).toBeNull();
  });

  it("leaves trailing punctuation out, and keeps a balanced parenthesis", () => {
    expect(words("Docs: https://example.com/a.")).toEqual(["https://example.com/a"]);
    expect(words("(see https://example.com/a)")).toEqual(["https://example.com/a"]);
    expect(words("https://en.wikipedia.org/wiki/Rust_(language), then")).toEqual(["https://en.wikipedia.org/wiki/Rust_(language)"]);
  });
});

describe("paths", () => {
  it("finds rustc, Node and Python forms, relative and absolute, with line and column", () => {
    expect(kinds("  --> crates/papote-core/src/log_store.rs:88:13")).toEqual(["path crates/papote-core/src/log_store.rs:88:13"]);
    expect(kinds("thread 'x' panicked at crates/papote-core/src/log_store.rs:241:9:")).toEqual(["path crates/papote-core/src/log_store.rs:241:9"]);
    expect(kinds("    at Object.<anonymous> (C:\\work\\app\\index.js:12:5)")).toEqual(["path C:\\work\\app\\index.js:12:5"]);
    expect(kinds("    at main (/home/x/app/src/main.ts:3:1)")).toEqual(["path /home/x/app/src/main.ts:3:1"]);
    expect(kinds('  File "/home/x/a.py", line 3, in <module>')).toEqual(["path /home/x/a.py"]);
    expect(kinds("error in ./src/a/b.tsx")).toEqual(["path ./src/a/b.tsx"]);
    expect(kinds("C:/work/a.rs:3 and C:\\work\\b.rs:4")).toEqual(["path C:/work/a.rs:3", "path C:\\work\\b.rs:4"]);
  });

  it("takes the (line,col) form after a path", () => {
    const text = "C:\\work\\a.cs(12,5): error CS1002";
    expect(kinds(text)).toEqual(["path C:\\work\\a.cs:12:5"]);
    expect(words(text)).toEqual(["C:\\work\\a.cs(12,5)"]);
  });

  it("takes a bare name only with a line number", () => {
    expect(kinds("index.js:1228:14")).toEqual(["path index.js:1228:14"]);
    expect(detectLinks("papote@0.2.0 dev, v0.2.0 in 11.02s, README.md")).toEqual([]);
    expect(detectLinks("connect ECONNREFUSED 127.0.0.1:8080")).toEqual([]);
    expect(detectLinks("node:internal/modules/cjs/loader:1228:14 papote_server::ws: ping")).toEqual([]);
  });

  it("resolves a relative path against cwd and refuses one that climbs out", () => {
    expect(resolveLogPath("src/main.rs", "crates/papote-core")).toBe("crates/papote-core/src/main.rs");
    expect(resolveLogPath("./a/../b%20c.ts?x=1", "")).toBe("b c.ts");
    expect(resolveLogPath("../../x.ts", "a")).toBeUndefined();
    expect(resolveLogPath("C:\\work\\a.rs", "x")).toBeUndefined();
    expect(resolveLogPath("/home/a.rs", "x")).toBeUndefined();
  });
});

describe("limits", () => {
  it("finds nothing on a line over 4,000 characters, and at most 20 links a line", () => {
    expect(detectLinks(`https://example.com/ ${"x".repeat(LINK_LINE_MAX)}`)).toEqual([]);
    expect(detectLinks(Array.from({ length: 30 }, (_, i) => `https://e.com/${i}`).join(" "))).toHaveLength(LINKS_PER_LINE);
  });

  it("stays linear on a long hostile token", () => {
    const text = `${"a/".repeat(1900)}b`;
    const start = performance.now();
    detectLinks(text);
    detectLinks(`${"a.".repeat(1900)}:`);
    expect(performance.now() - start).toBeLessThan(200);
  });
});

describe("OSC 8", () => {
  const ESC = "\x1b";
  const osc = (url: string, text: string) => `${ESC}]8;;${url}${ESC}\\${text}${ESC}]8;;${ESC}\\`;

  it("makes a link of an allowed address, around the words the program wrote", () => {
    const segs = parseLine(`see ${osc("https://docs.rs/x", "the docs")} now`, PLAIN);
    expect(segs.map((s) => s.text).join("")).toBe("see the docs now");
    const links = linksOf(segs);
    expect(links).toEqual([{ kind: "url", from: 4, to: 12, href: "https://docs.rs/x" }]);
  });

  it("draws a refused address as text", () => {
    const segs = parseLine(`${osc("file:///etc/passwd", "secrets")} and ${osc("http://10.0.0.2/", "lan")}`, PLAIN);
    expect(linksOf(segs)).toEqual([]);
    expect(segs.map((s) => s.text).join("")).toBe("secrets and lan");
  });

  it("keeps one link across colours, and highlights inside it", () => {
    const segs = parseLine(`${ESC}]8;;https://a.dev/${ESC}\\${ESC}[31mred${ESC}[32mgreen${ESC}]8;;${ESC}\\ tail`, PLAIN);
    const runs = decorate(segs, linksOf(segs), [{ from: 2, to: 5, mark: "find" }]);
    expect(runs).toHaveLength(2);
    expect(runs[0]?.link?.kind).toBe("url");
    expect(runs[0]?.pieces.map((p) => [p.text, p.mark])).toEqual([["re", null], ["d", "find"], ["gr", "find"], ["een", null]]);
    expect(runs[1]?.link).toBeNull();
  });
});
