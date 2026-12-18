// The log widget's buffer and ANSI parsing (wiki: Log widget, "How lines arrive", "The cap and
// what is dropped", "ANSI colours"): lines split across chunks, the open line, `\r`, the cut of a
// long line, the cap and its dropped count, dividers and clear; SGR state across chunks and lines.

import { describe, expect, it } from "vitest";
import { applySgr, color256, endState, parseLine, plainOf, PLAIN } from "../src/log/ansi";
import { afterReturns, detectLevelOf, LogBuffer } from "../src/log/buffer";

const big = { lines: 10_000, bytes: 8 * 1024 * 1024 };
const texts = (b: LogBuffer) => Array.from({ length: b.held }, (_, i) => b.line(b.first + i)?.text);

describe("lines arriving in chunks", () => {
  it("splits at \\n and \\r\\n and keeps the last unfinished line open across chunks", () => {
    const b = new LogBuffer(big);
    b.appendChunk("one\r\ntw");
    expect(texts(b)).toEqual(["one", "tw"]);
    expect(b.isOpen(2)).toBe(true);
    b.appendChunk("o\nthree\n");
    expect(texts(b)).toEqual(["one", "two", "three"]);
    expect(b.isOpen(3)).toBe(false);
    expect([b.first, b.total, b.held]).toEqual([1, 3, 3]);
  });

  it("keeps an open line per stream, and close finishes it", () => {
    const b = new LogBuffer(big);
    b.appendChunk("out ", { stream: "stdout" });
    b.appendChunk("err line\n", { stream: "stderr" });
    b.appendChunk("done", { stream: "stdout" });
    expect(texts(b)).toEqual(["out done", "err line"]);
    b.close("stdout");
    b.appendChunk("next", { stream: "stdout" });
    expect(texts(b)).toEqual(["out done", "err line", "next"]);
  });

  it("draws an empty line for a bare newline", () => {
    const b = new LogBuffer(big);
    b.appendChunk("a\n\nb\n");
    expect(texts(b)).toEqual(["a", "", "b"]);
  });

  it("takes a chunk's ts and level for its lines, and lines a view built as they are", () => {
    const b = new LogBuffer(big);
    b.appendChunk("x\ny\n", { ts: 5, level: "warn", stream: "stderr" });
    b.appendLines([{ text: "built", level: "error", ts: 9, stream: "system" }]);
    expect(b.line(1)).toMatchObject({ text: "x", ts: 5, level: "warn", stream: "stderr" });
    expect(b.line(3)).toMatchObject({ text: "built", ts: 9, level: "error", stream: "system" });
  });
});

describe("carriage returns", () => {
  it("rewrite the line from what follows the last one, costing no new line", () => {
    const b = new LogBuffer(big);
    b.appendChunk("10%\r");
    b.appendChunk("20%\r");
    b.appendChunk("30%");
    expect(texts(b)).toEqual(["30%"]);
    b.appendChunk("\rdone\n");
    expect(texts(b)).toEqual(["done"]);
  });

  it("treat a \\r\\n cut between two reads as one line break", () => {
    const b = new LogBuffer(big);
    b.appendChunk("abc\r");
    b.appendChunk("\ndef\n");
    expect(texts(b)).toEqual(["abc", "def"]);
  });

  it("keep the colours in force where the line is rewritten", () => {
    expect(afterReturns("\x1b[31mred 1\rred 2", PLAIN)).toBe("\x1b[0;31mred 2");
    expect(parseLine(afterReturns("\x1b[31mred 1\rred 2", PLAIN), PLAIN)).toEqual([{ text: "red 2", style: { fg: 1 } }]);
  });
});

describe("a very long line", () => {
  it("is cut at 20,000 characters, and counts what was cut as more arrives", () => {
    const b = new LogBuffer(big);
    b.appendChunk("x".repeat(20_005));
    expect(b.line(1)?.text.length).toBe(20_000);
    expect(b.line(1)?.cut).toBe(5);
    b.appendChunk("yyy\n");
    expect(b.line(1)?.cut).toBe(8);
  });
});

describe("the cap", () => {
  it("drops the oldest whole lines past the line cap and counts them", () => {
    const b = new LogBuffer({ lines: 3, bytes: big.bytes });
    b.appendChunk("1\n2\n3\n4\n5\n");
    expect(texts(b)).toEqual(["3", "4", "5"]);
    expect([b.first, b.total, b.dropped]).toEqual([3, 5, 2]);
    expect(b.takeDropped()).toBe(2);
    expect(b.takeDropped()).toBe(0);
  });

  it("drops by bytes too, whichever is reached first, and when the caps are lowered", () => {
    const b = new LogBuffer({ lines: 100, bytes: 10_000 });
    for (let i = 0; i < 20; i += 1) b.appendChunk(`${"z".repeat(1000)}\n`);
    expect(b.bytes).toBeLessThanOrEqual(10_000);
    expect(b.held).toBeLessThan(20);
    const before = b.held;
    b.setCaps({ lines: 2, bytes: 10_000 });
    expect(b.held).toBe(2);
    expect(b.dropped).toBe(20 - 2);
    expect(before).toBeGreaterThan(2);
  });

  it("forgets an open line that was dropped: its stream starts a new one", () => {
    const b = new LogBuffer({ lines: 2, bytes: big.bytes });
    b.appendChunk("open");
    b.appendChunk("a\n", { stream: "stderr" });
    b.appendChunk("b\n", { stream: "stderr" });
    b.appendChunk(" more");
    expect(texts(b)).toEqual(["b", " more"]);
  });

  it("restarts the numbering and the dropped count on clear", () => {
    const b = new LogBuffer({ lines: 2, bytes: big.bytes });
    b.appendChunk("1\n2\n3\n");
    b.clear();
    expect([b.first, b.total, b.held, b.dropped]).toEqual([1, 0, 0, 0]);
    b.appendChunk("again\n");
    expect(b.line(1)?.text).toBe("again");
  });

  // No wall-clock bound: under coverage on a loaded runner this took 2.6 s against 0.4 s alone, so a
  // time limit fails the machine, not the code. Dropping a line moves `head`, never shifts the array.
  it("holds 200,000 lines pushed in 2 MiB chunks to the cap", () => {
    const b = new LogBuffer({ lines: 100_000, bytes: 64 * 1024 * 1024 });
    const line = `${"w".repeat(40)} \x1b[32mok\x1b[0m\n`;
    const chunk = line.repeat(Math.floor((2 * 1024 * 1024) / line.length));
    while (b.total < 200_000) b.appendChunk(chunk);
    expect(b.held).toBe(100_000);
    expect(b.first).toBe(b.total - 100_000 + 1);
    expect(b.dropped).toBe(b.total - 100_000);
  }, 30_000);
});

describe("dividers and levels", () => {
  it("counts a divider as a line of stream system", () => {
    const b = new LogBuffer(big);
    b.appendChunk("a\n");
    b.divider("Exited with code 101", "danger");
    expect(b.line(2)).toMatchObject({ text: "Exited with code 101", stream: "system", divider: "danger" });
  });

  it("guesses a level only when asked", () => {
    expect(detectLevelOf("ERROR boom")).toBe("error");
    expect(detectLevelOf("  WARNING: x")).toBe("warn");
    expect(detectLevelOf("error[E0425]: cannot find value")).toBe("error");
    expect(detectLevelOf("warning: unused")).toBe("warn");
    expect(detectLevelOf("\x1b[33mwarning\x1b[0m: unused")).toBe("warn");
    expect(detectLevelOf("no error here")).toBeUndefined();
    const b = new LogBuffer(big);
    b.appendChunk("ERROR a\n");
    b.detectLevel = true;
    b.appendChunk("ERROR b\n");
    expect([b.line(1)?.level, b.line(2)?.level]).toEqual([undefined, "error"]);
  });
});

describe("ANSI", () => {
  it("reads SGR colours and styles, and their offs", () => {
    expect(applySgr(PLAIN, "1;31")).toEqual({ bold: true, fg: 1 });
    expect(applySgr(applySgr(PLAIN, "1;31"), "22;39")).toBe(PLAIN);
    expect(applySgr(PLAIN, "94;102")).toEqual({ fg: 12, bg: 10 });
    expect(applySgr(PLAIN, "38;5;208")).toEqual({ fg: [255, 135, 0] });
    expect(applySgr(PLAIN, "38;2;1;2;300")).toEqual({ fg: [1, 2, 255] });
    expect(applySgr(PLAIN, "48;5;3")).toEqual({ bg: 3 });
    expect(applySgr(applySgr(PLAIN, "3;4;7;9;2"), "0")).toBe(PLAIN);
    expect(color256(232)).toEqual([8, 8, 8]);
  });

  it("splits a line into styled runs, the colour kept from the line before", () => {
    const entry = endState("\x1b[32mgreen starts", PLAIN);
    expect(entry).toEqual({ fg: 2 });
    expect(parseLine("still \x1b[0mplain", entry)).toEqual([
      { text: "still ", style: { fg: 2 } },
      { text: "plain", style: PLAIN },
    ]);
  });

  it("completes an escape cut by a read: the open line is parsed whole", () => {
    const b = new LogBuffer(big);
    b.appendChunk("a\x1b[3");
    expect(plainOf(b.line(1)?.text ?? "")).toBe("a");
    b.appendChunk("1mred\n");
    expect(parseLine(b.line(1)?.text ?? "", PLAIN)).toEqual([{ text: "a", style: PLAIN }, { text: "red", style: { fg: 1 } }]);
  });

  it("drops every other sequence and control character, never drawing debris", () => {
    expect(plainOf("\x1b[2Jcleared\x1b[?25l \x07bell\x1b]0;title\x07 ok\x1b(B\x00\x7f")).toBe("cleared bell ok");
    expect(plainOf("\x1b]8;;https://a.b\x1b\\link\x1b]8;;\x1b\\")).toBe("link");
    expect(plainOf("tab\there")).toBe("tab\there");
  });

  it("drops DCS, SOS, PM and APC strings whole, up to ST or BEL (sixel, kitty graphics, tmux)", () => {
    expect(plainOf("a\x1bPq#0;2;0;0;0~~~\x1b\\b")).toBe("ab");
    expect(plainOf("a\x1b_Gf=100;QUJDRA==\x1b\\b")).toBe("ab");
    expect(plainOf("a\x1b^private\x07b\x1bXsos\x1b\\c")).toBe("abc");
  });

  it("reads colon sub-parameters as one group, skipping a colour's colour-space slot", () => {
    expect(applySgr(PLAIN, "38:2::255:0:0")).toEqual({ fg: [255, 0, 0] });
    expect(applySgr(PLAIN, "38:2:0:0:255:0")).toEqual({ fg: [0, 255, 0] });
    expect(applySgr(PLAIN, "48:2:1:2:3")).toEqual({ bg: [1, 2, 3] });
    expect(applySgr(PLAIN, "1;38:5:208;4:3")).toEqual({ bold: true, fg: [255, 135, 0], underline: true });
    expect(applySgr(applySgr(PLAIN, "4"), "4:0")).toBe(PLAIN);
  });

  it("erases the line before ESC [ 2 K, and strips everything with ansi off", () => {
    expect(plainOf("progress 10%\x1b[2Kprogress 20%")).toBe("progress 20%");
    expect(parseLine("\x1b[31mred", PLAIN, false)).toEqual([{ text: "red", style: PLAIN }]);
  });
});
