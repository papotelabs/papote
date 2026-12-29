import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";
import type { LogTimestamps } from "@papote/plugin";
import { PLAIN } from "../src/log/ansi";
import { LogBuffer, type HeldLine } from "../src/log/buffer";
import { createTimeColumn, widestTime, type TimeColumn } from "../src/log/timeColumn";

const lineAt = (ts: number | undefined): HeldLine => ({ text: "x", stream: "stdout", entry: PLAIN, cut: 0, ts });
/** Intl writes a narrow no-break space before AM/PM on recent ICU: compared as a plain space. */
const plain = (s: string | undefined) => s?.replace(/\s/g, " ");

function column(locale: string, timestamps: LogTimestamps = "time"): { col: TimeColumn; setMode: (m: LogTimestamps) => void; dispose: () => void } {
  return createRoot((dispose) => {
    const [mode, setMode] = createSignal<LogTimestamps>(timestamps);
    const buffer = new LogBuffer({ lines: 10, bytes: 10_000 });
    const col = createTimeColumn({ buffer: () => buffer, tick: () => 0, first: () => 1, total: () => 0, timestamps: mode, locale: () => locale });
    return { col, setMode, dispose };
  });
}

const afternoon = new Date(2026, 10, 24, 16, 37, 15).getTime();
const noon = new Date(2026, 10, 24, 12, 13, 29).getTime();
const midnight = new Date(2026, 10, 24, 0, 5, 9).getTime();

describe("the log's time column", () => {
  it("writes the locale's 12-hour clock in en-US, padded so every hour lines up", () => {
    const { col, dispose } = column("en-US");
    expect(plain(col.timeOf(lineAt(afternoon))?.text)).toBe(" 4:37:15 PM");
    expect(plain(col.timeOf(lineAt(noon))?.text)).toBe("12:13:29 PM");
    expect(plain(col.timeOf(lineAt(midnight))?.text)).toBe("12:05:09 AM");
    // Copy takes the same padded time and a space: the lines' text starts at one column.
    expect(plain(col.prefix(lineAt(afternoon)))).toBe(" 4:37:15 PM ");
    expect(col.width()).toBe("max(5.6rem, calc(11ch + 0.7rem))");
    dispose();
  });

  it("writes a 24-hour clock where the locale does (en-GB), 00 at midnight", () => {
    const { col, dispose } = column("en-GB");
    expect(col.timeOf(lineAt(afternoon))?.text).toBe("16:37:15");
    expect(col.timeOf(lineAt(midnight))?.text).toBe("00:05:09");
    expect(col.prefix(lineAt(midnight))).toBe("00:05:09 ");
    expect(col.width()).toBe("max(5.6rem, calc(8ch + 0.7rem))");
    dispose();
  });

  it("keeps the full date and time as the title, nothing for a line without time", () => {
    const { col, dispose } = column("en-GB");
    expect(col.timeOf(lineAt(afternoon))?.title).toBe(new Intl.DateTimeFormat("en-GB", { dateStyle: "medium", timeStyle: "medium" }).format(afternoon));
    expect(col.timeOf(lineAt(undefined))).toBeNull();
    expect(col.prefix(lineAt(undefined))).toBe("");
    dispose();
  });

  it("leaves the width to the class outside the time of day, and copies no time when off", () => {
    const { col, setMode, dispose } = column("en-US", "elapsed");
    expect(col.width()).toBeUndefined();
    setMode("off");
    expect(col.width()).toBeUndefined();
    expect(col.prefix(lineAt(afternoon))).toBe("");
    dispose();
  });
});

describe("widestTime", () => {
  it("counts the longest time the locale writes in a day", () => {
    expect(widestTime("en-US")).toBe(11);
    expect(widestTime("en-GB")).toBe(8);
  });
});
