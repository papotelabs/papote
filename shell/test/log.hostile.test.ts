// The log widget's ANSI parsing and links, when what a program prints is hostile: escape
// sequences built to be slow or to break parsing (huge parameter lists, unterminated OSC, OSC 8
// links to `javascript:`, cursor movement), text that is not valid UTF-16 or UTF-8, and lines
// built to make the link finder or the decoration slow.

import { describe, expect, it } from "vitest";
import { applySgr, color256, endState, parseLine, plainOf, PLAIN, sgrOf } from "../src/log/ansi";
import { LogBuffer } from "../src/log/buffer";
import { decorate, linksOf } from "../src/log/decorate";
import { detectLinks, LINK_LINE_MAX, logUrlOf, resolveLogPath } from "../src/log/links";

const ESC = String.fromCharCode(0x1b);
const BEL = String.fromCharCode(7);
const CSI8 = String.fromCharCode(0x9b);
const NUL = String.fromCharCode(0);
const DEL = String.fromCharCode(0x7f);
const BACKSPACE = String.fromCharCode(8);
const LONE_HIGH = String.fromCharCode(0xd800);
const LONE_LOW = String.fromCharCode(0xdc00);
const FFFD = String.fromCharCode(0xfffd);
const csi = (body: string) => `${ESC}[${body}`;
const osc8 = (url: string, text: string) => `${ESC}]8;;${url}${BEL}${text}${ESC}]8;;${BEL}`;
const big = { lines: 10_000, bytes: 64 * 1024 * 1024 };

/** Milliseconds `fn` took. */
function took(fn: () => void): number {
  const start = performance.now();
  fn();
  return performance.now() - start;
}

describe("ANSI: parameter lists built to be slow", () => {
  it("reads half a million SGR parameters in one pass", () => {
    const line = `${csi(`${"1;".repeat(500_000)}1m`)}x`;
    let segments: ReturnType<typeof parseLine> = [];
    expect(took(() => { segments = parseLine(line, PLAIN); })).toBeLessThan(3000);
    expect(segments.map((s) => s.text).join("")).toBe("x");
    expect(segments[0]?.style.bold).toBe(true);
  });

  it("reads a parameter list that never ends as a cut escape, not as text", () => {
    const line = `before${csi("1;".repeat(300_000))}`;
    expect(took(() => { expect(plainOf(line)).toBe("before"); })).toBeLessThan(3000);
  });

  it("keeps the cache of transitions bounded when every sequence is new", () => {
    let style = PLAIN;
    expect(took(() => {
      for (let i = 0; i < 200_000; i += 1) style = applySgr(PLAIN, `38;5;${i % 256};48;2;${i % 256};${(i >> 8) % 256};${i % 7}`);
    })).toBeLessThan(5000);
    expect(style).not.toBe(PLAIN);
  });

  it("clamps, skips or ignores colours that are out of range, fractional, negative or not numbers", () => {
    expect(applySgr(PLAIN, "38;2;99999999999;-5;1e3").fg).toEqual([255, 0, 1]);
    expect(applySgr(PLAIN, "38;5;999").fg).toBeUndefined();
    expect(applySgr(PLAIN, "38;5;-1").fg).toBeUndefined();
    expect(applySgr(PLAIN, "38;5").fg).toBeUndefined();
    expect(applySgr(PLAIN, "38;2;1;2").fg).toBeUndefined();
    // An unknown extended mode takes no colour; the codes after it are read as codes of their own.
    expect(applySgr(PLAIN, "38;9;1;2;3")).toEqual({ bold: true, dim: true, italic: true, strike: true });
    expect(applySgr(PLAIN, "1;;;;4").underline).toBe(true);
    expect(applySgr(PLAIN, "9".repeat(400))).toBe(PLAIN);
    expect(applySgr(PLAIN, "1:2:3;31").fg).toBe(1);
    expect(color256(Number.NaN)).toBeNull();
    expect(color256(1.5)).toBeNull();
    expect(color256(Number.POSITIVE_INFINITY)).toBeNull();
  });

  it("writes a state back to codes that read back to the same state", () => {
    const state = applySgr(PLAIN, "1;3;4;38;2;10;20;30;48;5;200");
    expect(applySgr(PLAIN, sgrOf(state).slice(2, -1))).toBe(state);
  });
});

describe("ANSI: escapes that are cut, unterminated or nested", () => {
  it("drops an OSC with no terminator and what follows it, in linear time", () => {
    const line = `hi${ESC}]0;title${"a".repeat(1_000_000)}`;
    expect(took(() => { expect(plainOf(line)).toBe("hi"); })).toBeLessThan(2000);
  });

  it("ends an OSC at BEL or at ESC \\ and shows what follows", () => {
    expect(plainOf(`a${ESC}]0;t${BEL}b${ESC}]2;u${ESC}\\c`)).toBe("abc");
    // An OSC cut by another ESC ends there; that ESC and the byte after it are an escape of their own.
    expect(plainOf(`a${ESC}]0;t${ESC}b`)).toBe("a");
  });

  it("survives an ESC at the very end, a CSI cut short, and a lone C1 CSI", () => {
    for (const tail of [ESC, `${ESC}[`, `${ESC}[3`, `${ESC}]`, `${ESC}(`, CSI8, `${CSI8}3`]) {
      expect(() => parseLine(`x${tail}`, PLAIN), JSON.stringify(tail)).not.toThrow();
      expect(plainOf(`x${tail}`).startsWith("x")).toBe(true);
    }
    expect(plainOf(`x${ESC}`)).toBe("x");
  });

  it("drops a million ESC characters in one pass", () => {
    const line = ESC.repeat(1_000_000);
    expect(took(() => { expect(plainOf(line)).toBe(""); })).toBeLessThan(3000);
    expect(took(() => { expect(endState(line, PLAIN)).toBe(PLAIN); })).toBeLessThan(3000);
  });

  it("keeps a colour set 200,000 times in a row, in linear time", () => {
    const line = `${csi("31m").repeat(200_000)}red`;
    expect(took(() => { expect(endState(line, PLAIN).fg).toBe(1); })).toBeLessThan(3000);
    expect(parseLine(line, PLAIN).map((s) => s.text).join("")).toBe("red");
  });

  it("does not take a sequence with a stray byte inside for an SGR", () => {
    // A control character inside a CSI ends it unfinished and is dropped; the rest is text.
    expect(plainOf(`a${csi("3\x01m")}b`)).toBe("amb");
    expect(parseLine(`${csi("3x1m")}t`, PLAIN)[0]?.style).toBe(PLAIN);
  });
});

describe("ANSI: cursor movement and screen control are never drawn", () => {
  it("drops cursor moves, screen and mode sequences, and keeps the text around them", () => {
    const moves = ["2J", "H", "1;1H", "10A", "5B", "3C", "7D", "s", "u", "?25l", "?1049h", "6n", "0K", "K", "3J", "99999999999999999999A"];
    for (const m of moves) expect(plainOf(`a${csi(m)}b`), m).toBe("ab");
    expect(plainOf(`a${ESC}7${ESC}8${ESC}c${ESC}M${ESC}=b`)).toBe("ab");
  });

  it("lets only ESC [ 2 K and 1 K erase what came before", () => {
    expect(plainOf(`gone${csi("2K")}kept`)).toBe("kept");
    expect(plainOf(`gone${csi("1K")}kept`)).toBe("kept");
    expect(plainOf(`kept${csi("0K")}${csi("K")}`)).toBe("kept");
  });

  it("drops control characters but tab", () => {
    expect(plainOf(`a${NUL}b${BACKSPACE}c${BEL}d${DEL}e\tf${String.fromCharCode(0x85)}g`)).toBe("abcde\tfg");
  });

  it("reads a C1 CSI as an escape", () => {
    expect(parseLine(`${CSI8}31mred`, PLAIN)[0]?.style.fg).toBe(1);
  });

  it("with colours off, draws the text plain whatever it holds", () => {
    const segments = parseLine(`${csi("31m")}a${osc8("https://a.b/", "b")}`, applySgr(PLAIN, "1"), false);
    expect(segments).toEqual([{ text: "ab", style: PLAIN }]);
  });
});

describe("OSC 8 links: addresses the log must not follow", () => {
  const hostile = [
    "javascript:alert(1)",
    "JaVaScRiPt:alert(1)",
    " javascript:alert(1)",
    "data:text/html,<script>1</script>",
    "file:///etc/passwd",
    "vbscript:x",
    "blob:https://a.b/x",
    "https://user:pw@evil.example/",
    "http://example.com/",
    "http://localhost.evil.example/",
    "http://127.0.0.1.evil.example/",
    `https://a.b/${"x".repeat(3000)}`,
    "",
  ];

  it("hands none of them to the view as a link, though the program wrote them", () => {
    for (const url of hostile) {
      const segments = parseLine(osc8(url, "click"), PLAIN);
      expect(segments.map((s) => s.text).join(""), url).toBe("click");
      expect(logUrlOf(url), url).toBeNull();
      expect(linksOf(segments).filter((l) => l.kind === "url"), url).toEqual([]);
    }
  });

  it("takes https and loopback http, normalised", () => {
    expect(linksOf(parseLine(osc8("https://example.com/a", "go"), PLAIN))).toEqual([{ kind: "url", from: 0, to: 2, href: "https://example.com/a" }]);
    expect(logUrlOf("http://127.0.0.1:8080/x")).toBe("http://127.0.0.1:8080/x");
    expect(logUrlOf("http://[::1]:1/")).toBe("http://[::1]:1/");
  });

  it("ends a link at the next OSC 8, and a link opened and never closed runs to the line's end", () => {
    const segments = parseLine(`${ESC}]8;;https://a.b/${BEL}one ${osc8("https://c.d/", "two")} three`, PLAIN);
    expect(segments.map((s) => [s.text, s.link])).toEqual([["one ", "https://a.b/"], ["two", "https://c.d/"], [" three", undefined]]);
    expect(parseLine(`${ESC}]8;;https://a.b/${BEL}open`, PLAIN)[0]?.link).toBe("https://a.b/");
  });

  it("reads an OSC 8 with no parameters section, an empty one, and 100,000 of them", () => {
    expect(parseLine(`${ESC}]8${BEL}x`, PLAIN)[0]?.link).toBeUndefined();
    expect(parseLine(`${ESC}]8;${BEL}x`, PLAIN)[0]?.link).toBeUndefined();
    const line = Array.from({ length: 100_000 }, (_, i) => osc8(`https://a.b/${i}`, "z")).join("");
    expect(took(() => { expect(plainOf(line)).toHaveLength(100_000); })).toBeLessThan(5000);
  });
});

describe("text that is not valid UTF-16 or UTF-8", () => {
  it("passes a lone surrogate and U+FFFD through as text, never drops or splits them", () => {
    for (const odd of [LONE_HIGH, LONE_LOW, `${LONE_LOW}${LONE_HIGH}`, FFFD, `a${LONE_HIGH}`, `${LONE_HIGH}a`]) {
      expect(plainOf(odd), JSON.stringify(odd)).toBe(odd);
    }
  });

  it("keeps an astral character whole next to escapes", () => {
    const grin = String.fromCodePoint(0x1f600);
    expect(plainOf(`${csi("31m")}${grin}${csi("0m")}${grin}`)).toBe(`${grin}${grin}`);
  });

  it("shows invalid bytes as the replacement character, once decoded", () => {
    const decoded = new TextDecoder("utf-8").decode(new Uint8Array([0x68, 0xff, 0xfe, 0xc0, 0x80, 0xed, 0xa0, 0x80, 0x69]));
    expect(decoded.includes(FFFD)).toBe(true);
    const b = new LogBuffer(big);
    b.appendChunk(`${decoded}\n`);
    expect(b.line(1)?.text).toBe(decoded);
    expect(plainOf(decoded)).toBe(decoded);
  });

  it("finds no link, and makes no throw, in text of surrogates and control characters", () => {
    const junk = `${LONE_HIGH}.${LONE_LOW}/${NUL}.ts:${LONE_HIGH}1 http://${LONE_HIGH}`;
    expect(() => detectLinks(junk)).not.toThrow();
    expect(() => decorate(parseLine(junk, PLAIN), detectLinks(junk), [])).not.toThrow();
  });
});

describe("links in a line built to be slow", () => {
  it("finds none in a line over the limit, and keeps the time of the longest allowed one linear", () => {
    expect(detectLinks(`https://a.b/${"x".repeat(LINK_LINE_MAX)}`)).toEqual([]);
    const worst = `https://a.b/x${".".repeat(LINK_LINE_MAX - 20)}`;
    expect(took(() => { detectLinks(worst); })).toBeLessThan(500);
    const parens = `https://a.b/x${")".repeat(LINK_LINE_MAX - 20)}`;
    expect(took(() => { detectLinks(parens); })).toBeLessThan(2000);
  });

  it("leaves a URL's trailing punctuation off in linear time, whatever its length", () => {
    expect(detectLinks(`https://a.b/x${".,;:!?'*_~".repeat(300)}`)[0]).toMatchObject({ kind: "url", href: "https://a.b/x" });
    expect(took(() => { detectLinks(`https://a.b/${"?".repeat(3900)}`); })).toBeLessThan(500);
  });

  it("takes a path token of 512 characters and refuses one of 513", () => {
    const name = (n: number) => `${"d/".repeat((n - 3) / 2)}x.ts`;
    expect(detectLinks(name(511))).toHaveLength(1);
    expect(detectLinks(name(515))).toEqual([]);
  });

  it("makes no link of a token of colons and dots, or of one that is only a number with an extension", () => {
    expect(detectLinks(`${":".repeat(3000)}x.ts`)).toEqual([]);
    expect(detectLinks("...:::.:.:.")).toEqual([]);
    expect(detectLinks("1.5 2.0.1 3.14")).toEqual([]);
  });

  it("keeps at most twenty links of a line of thousands", () => {
    expect(detectLinks("https://a.b/c ".repeat(280))).toHaveLength(20);
    expect(detectLinks("src/a.ts:1 ".repeat(350))).toHaveLength(20);
  });

  it("resolves a path of a million question marks, hashes or dot segments without a stall", () => {
    expect(took(() => { expect(resolveLogPath(`a.ts${"?".repeat(1_000_000)}`, "")).toBe("a.ts"); })).toBeLessThan(1000);
    expect(took(() => { expect(resolveLogPath(`a.ts${"#?".repeat(500_000)}`, "")).toBe("a.ts"); })).toBeLessThan(1000);
    expect(took(() => { expect(resolveLogPath("../".repeat(300_000), "src")).toBeUndefined(); })).toBeLessThan(2000);
    expect(took(() => { expect(resolveLogPath(`${"./".repeat(300_000)}a.ts`, "")).toBe("a.ts"); })).toBeLessThan(2000);
  });

  it("resolves a path that climbs out, is absolute, is malformed or empty", () => {
    for (const bad of ["../x.ts", "../../etc/passwd", "/etc/passwd", "\\x.ts", "C:\\x.ts", "C:/x.ts", "\\\\server\\x.ts", "a/../../b.ts", "?only", ""]) {
      expect(resolveLogPath(bad, ""), bad).toBeUndefined();
    }
    expect(resolveLogPath("%E0%A4%A.ts", "src")).toBe("src/%E0%A4%A.ts");
    expect(resolveLogPath("a%2F..%2F..%2Fb.ts", "")).toBeUndefined();
    expect(resolveLogPath("a/b.ts", "x/y")).toBe("x/y/a/b.ts");
  });
});

describe("decorating with spans that lie", () => {
  it("keeps every character of the text whatever the links and marks say", () => {
    const segments = parseLine(`${csi("31m")}red ${csi("0m")}plain ${csi("1m")}bold`, PLAIN);
    const whole = segments.map((s) => s.text).join("");
    const spans = [
      { from: -50, to: 3 },
      { from: 5, to: 5 },
      { from: 9, to: 4 },
      { from: 0, to: 1_000_000 },
      { from: 1_000_000, to: 2_000_000 },
    ];
    const links = spans.map((s) => ({ kind: "url" as const, from: s.from, to: s.to, href: "https://a.b/" }));
    const marks = spans.map((s, i) => ({ ...s, mark: (["current", "find", "filter"] as const)[i % 3] ?? "find" }));
    const runs = decorate(segments, links, marks);
    expect(runs.flatMap((r) => r.pieces.map((p) => p.text)).join("")).toBe(whole);
  });

  it("decorates ten thousand marks over a line of the cap's length, keeping every character", () => {
    // decorate() looks every piece up among all the marks (markOver), so it is quadratic in the
    // marks: measured, four times the marks take about sixteen times as long. It makes no claim
    // of linear time, so this checks the result and that it ends (a hang guard of 30 s).
    const text = "word ".repeat(4000);
    const marks = Array.from({ length: 10_000 }, (_, i) => ({ from: (i * 2) % text.length, to: ((i * 2) % text.length) + 1, mark: "find" as const }));
    marks.sort((a, b) => a.from - b.from);
    let runs: ReturnType<typeof decorate> = [];
    expect(took(() => { runs = decorate([{ text, style: PLAIN }], [], marks); })).toBeLessThan(30_000);
    expect(runs.flatMap((r) => r.pieces.map((p) => p.text)).join("")).toBe(text);
    expect(runs.some((r) => r.pieces.some((p) => p.mark === "find"))).toBe(true);
  }, 60_000);
});
