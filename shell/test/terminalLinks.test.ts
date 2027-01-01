// Links in the terminal (wiki: Terminal widget, "Links"): the log's rules on the rows xterm draws
// (schemes, the loopback `http:` hosts, the path forms, 4,000 characters and 20 links a line), a
// line wrapped over rows and wide characters mapped to their cells, the `link` event's payload,
// Ctrl or Cmd click only, and OSC 8 under the same rule.

import type { TerminalLinkEvent } from "@papote/plugin";
import { describe, expect, it, vi } from "vitest";
import { isLinkClick, linksAtRow, linkTooltip, terminalLinkEvent, type LinkBuffer, type LinkRow } from "../src/terminal/links";
import { activateLink, oscLinkHandler, terminalLinkProvider, type LinkRoute } from "../src/terminal/linkProvider";
import type { ILink } from "@xterm/xterm";
import type { OpenResult } from "../src/state/external";
import { logUrlOf } from "../src/log/links";

/** A buffer of rows `cols` wide: each string one logical line, wrapped; a `＊`-wide char takes two cells. */
function buffer(lines: string[], cols = 80): LinkBuffer {
  const rows: LinkRow[] = [];
  for (const line of lines) {
    const cells: { chars: string; width: number }[] = [];
    for (const ch of line) {
      const wide = /[\u3000-\u9fff\uff00-\uffef]/.test(ch);
      cells.push({ chars: ch, width: wide ? 2 : 1 });
      if (wide) cells.push({ chars: "", width: 0 });
    }
    if (cells.length === 0) cells.push({ chars: "", width: 1 });
    for (let i = 0; i < cells.length; i += cols) {
      const part = cells.slice(i, i + cols);
      rows.push({
        isWrapped: i > 0,
        length: cols,
        getCell: (x) => {
          const c = part[x] ?? { chars: "", width: 1 };
          return { getChars: () => c.chars, getWidth: () => c.width };
        },
      });
    }
  }
  return { getLine: (y) => rows[y] };
}

const spans = (text: string) => linksAtRow(buffer([text], 1000), 1).map((l) => l.span);

describe("URLs", () => {
  it("takes https anywhere and http only on a loopback host", () => {
    const found = spans("a https://example.com/x b http://localhost:5173/ c http://127.0.0.1:8080 d http://[::1]:3000/ e http://example.com/");
    expect(found.map((s) => (s.kind === "url" ? s.href : s.path))).toEqual([
      "https://example.com/x",
      "http://localhost:5173/",
      "http://127.0.0.1:8080/",
      "http://[::1]:3000/",
    ]);
  });

  it("leaves other schemes as text", () => {
    expect(spans("ftp://example.com/a file:///etc/passwd javascript:alert(1) ssh://host")).toEqual([]);
  });

  it("drops a sentence's trailing punctuation", () => {
    expect(spans("see https://example.com/a.")).toMatchObject([{ kind: "url", href: "https://example.com/a" }]);
  });
});

describe("paths", () => {
  it("knows path, path:line, path:line:col and path(line,col), relative or absolute", () => {
    const found = spans("src/a.ts b.rs:12 /home/me/c.py:3:9 C:\\w\\d.cs(7,2) ./e.md");
    expect(found).toMatchObject([
      { kind: "path", path: "src/a.ts" },
      { kind: "path", path: "b.rs", line: 12 },
      { kind: "path", path: "/home/me/c.py", line: 3, col: 9 },
      { kind: "path", path: "C:\\w\\d.cs", line: 7, col: 2 },
      { kind: "path", path: "./e.md" },
    ]);
  });

  it("takes a bare file name only with a line number", () => {
    expect(spans("readme.md and version 1.2.3")).toEqual([]);
  });
});

describe("the limits of a line", () => {
  it("finds at most 20 links in a line", () => {
    const line = Array.from({ length: 30 }, (_, i) => `https://e.com/${String(i)}`).join(" ");
    expect(spans(line)).toHaveLength(20);
  });

  it("finds none in a line past 4,000 characters, even wrapped over rows", () => {
    const long = `https://example.com/ ${"x".repeat(4000)}`;
    expect(linksAtRow(buffer([long], 100), 1)).toEqual([]);
    expect(linksAtRow(buffer([long], 100), 30)).toEqual([]);
    expect(linksAtRow(buffer([`https://example.com/ ${"x".repeat(3900)}`], 100), 1)).toHaveLength(1);
  });
});

describe("cells", () => {
  it("gives the cells a link covers, from 1, both ends included", () => {
    const [link] = linksAtRow(buffer(["ab https://e.com/x"]), 1);
    expect(link?.start).toEqual({ x: 4, y: 1 });
    expect(link?.end).toEqual({ x: 18, y: 1 });
  });

  it("finds a link wrapped over two rows from either", () => {
    const b = buffer(["one", `${"z".repeat(15)} https://example.com/long`], 20);
    const fromFirst = linksAtRow(b, 2);
    const fromSecond = linksAtRow(b, 3);
    expect(fromFirst).toHaveLength(1);
    expect(fromSecond).toEqual(fromFirst);
    expect(fromFirst[0]?.start).toEqual({ x: 17, y: 2 });
    expect(fromFirst[0]?.end).toEqual({ x: 20, y: 3 });
    expect(linksAtRow(b, 1)).toEqual([]);
  });

  it("counts a wide character's two cells", () => {
    const [link] = linksAtRow(buffer(["日本 src/a.ts:3"]), 1);
    expect(link?.start).toEqual({ x: 6, y: 1 });
    expect(link?.end).toEqual({ x: 15, y: 1 });
  });
});

describe("the link event", () => {
  const [path] = spans("src/main.rs:4:2");
  const [url] = spans("https://example.com/");

  it("sends a URL with its address and line", () => {
    if (!url) throw new Error("no url");
    expect(terminalLinkEvent(url, 7, "shell")).toEqual({ kind: "url", href: "https://example.com/", at: 7 });
  });

  it("resolves a relative path against cwd", () => {
    if (!path) throw new Error("no path");
    expect(terminalLinkEvent(path, 3, "shell")).toEqual({ kind: "path", path: "src/main.rs", resolved: "shell/src/main.rs", line: 4, col: 2, at: 3 });
  });

  it("sends no resolved for an absolute path, one above the root, or without cwd", () => {
    const [abs] = spans("/etc/hosts.txt");
    const [up] = spans("../../x.ts:1");
    if (!abs || !up || !path) throw new Error("no path");
    expect(terminalLinkEvent(abs, 1, "shell")).toEqual({ kind: "path", path: "/etc/hosts.txt", at: 1 });
    expect(terminalLinkEvent(up, 1, "shell")).toEqual({ kind: "path", path: "../../x.ts", line: 1, at: 1 });
    expect(terminalLinkEvent(path, 1, undefined)).not.toHaveProperty("resolved");
  });

  it("names the target in the tooltip", () => {
    if (!path || !url) throw new Error("no link");
    expect(linkTooltip(terminalLinkEvent(path, 1, "shell"), false, "en")).toBe("shell/src/main.rs, line 4, column 2 · Ctrl click opens it");
    expect(linkTooltip(terminalLinkEvent(url, 1, "shell"), true, "en")).toContain("https://example.com/ · Cmd click");
  });
});

function route(over: Partial<LinkRoute> = {}) {
  const events: [string, unknown][] = [];
  const said: string[] = [];
  const tips: (string | null)[] = [];
  const open = vi.fn<(href: string) => Promise<OpenResult>>(() => Promise.resolve("browser"));
  const r: LinkRoute = {
    enabled: () => true,
    cwd: () => "shell",
    emit: (n, p) => { events.push([n, p]); },
    say: (t) => { said.push(t); },
    tooltip: (t) => { tips.push(t); },
    open,
    mac: false,
    locale: () => "en",
    ...over,
  };
  return { r, events, said, tips, open };
}

const click = (mods: { ctrlKey?: boolean; metaKey?: boolean } = {}) => ({ ctrlKey: false, metaKey: false, button: 0, ...mods }) as MouseEvent;

function provided(b: LinkBuffer, r: LinkRoute, row = 1): ILink[] {
  let out: ILink[] | undefined;
  terminalLinkProvider(() => b, r).provideLinks(row, (l) => { out = l; });
  return out ?? [];
}

describe("activation", () => {
  it("is Ctrl or Cmd with the main button; a plain click selects", () => {
    expect(isLinkClick({ ctrlKey: true, metaKey: false, button: 0 })).toBe(true);
    expect(isLinkClick({ ctrlKey: false, metaKey: true, button: 0 })).toBe(true);
    expect(isLinkClick({ ctrlKey: false, metaKey: false, button: 0 })).toBe(false);
    expect(isLinkClick({ ctrlKey: true, metaKey: false, button: 2 })).toBe(false);
  });

  it("opens a URL outside Papote and sends the event, on Ctrl click only", () => {
    const { r, events, open } = route();
    const [link] = provided(buffer(["go https://example.com/"]), r);
    link?.activate(click(), "");
    expect(events).toEqual([]);
    link?.activate(click({ ctrlKey: true }), "");
    expect(open).toHaveBeenCalledWith("https://example.com/");
    expect(events).toEqual([["link", { kind: "url", href: "https://example.com/", at: 1 }]]);
  });

  it("opens the system browser, past the Browser tab, when Shift is held too", () => {
    const { r, open } = route();
    const [link] = provided(buffer(["go https://example.com/"]), r);
    link?.activate({ ctrlKey: true, metaKey: false, shiftKey: true, button: 0 } as MouseEvent, "");
    expect(open).toHaveBeenCalledWith("https://example.com/", { system: true });
  });

  it("sends a path without opening anything", () => {
    const { r, events, open } = route();
    const [link] = provided(buffer(["x", "error at src/a.ts:3"]), r, 2);
    link?.activate(click({ metaKey: true }), "");
    expect(open).not.toHaveBeenCalled();
    expect(events).toEqual([["link", { kind: "path", path: "src/a.ts", resolved: "shell/src/a.ts", line: 3, at: 2 }]]);
  });

  it("says a URL that would not open", async () => {
    const { r, said } = route({ open: () => Promise.resolve("failed") });
    activateLink(r, { kind: "url", href: "https://example.com/", at: 1 } satisfies TerminalLinkEvent);
    await Promise.resolve();
    await Promise.resolve();
    expect(said).toEqual(["The link could not be opened."]);
  });

  it("underlines on hover and shows the target as the tooltip", () => {
    const { r, tips } = route();
    const [link] = provided(buffer(["https://example.com/"]), r);
    expect(link?.decorations).toEqual({ pointerCursor: false, underline: true });
    link?.hover?.(click(), "");
    link?.leave?.(click(), "");
    expect(tips).toEqual(["https://example.com/ · Ctrl click opens it in a browser", null]);
  });

  it("finds nothing when the links prop is off", () => {
    const { r } = route({ enabled: () => false });
    expect(provided(buffer(["https://example.com/"]), r)).toEqual([]);
  });
});

describe("OSC 8", () => {
  const range = { start: { x: 1, y: 4 }, end: { x: 5, y: 4 } };

  it("follows the same rule as a URL in the text", () => {
    expect(logUrlOf("https://example.com/")).toBe("https://example.com/");
    expect(logUrlOf("http://localhost:3000/")).toBe("http://localhost:3000/");
    expect(logUrlOf("http://example.com/")).toBeNull();
    expect(logUrlOf("file:///etc/passwd")).toBeNull();
    expect(logUrlOf("https://user:pw@example.com/")).toBeNull();
  });

  it("opens an allowed address on Ctrl click, and neither shows nor opens another", () => {
    const { r, events, open, tips } = route();
    const handler = oscLinkHandler(r);
    expect(handler.allowNonHttpProtocols).toBe(false);
    handler.activate(click(), "https://example.com/", range);
    handler.activate(click({ ctrlKey: true }), "http://example.com/", range);
    handler.hover?.(click(), "http://example.com/", range);
    expect(events).toEqual([]);
    expect(tips).toEqual([]);
    handler.activate(click({ ctrlKey: true }), "https://example.com/", range);
    expect(open).toHaveBeenCalledWith("https://example.com/");
    expect(events).toEqual([["link", { kind: "url", href: "https://example.com/", at: 4 }]]);
  });
});
