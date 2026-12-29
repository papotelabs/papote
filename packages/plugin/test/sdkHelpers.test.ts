import { describe, expect, it, vi } from "vitest";
import { askWith } from "../src/view/ask";
import { byteUnit, formats, sizeText } from "../src/view/format";
import { catalogue, fill, fillerFor, pluralKey, supported } from "../src/view/i18n";
import { createPoller, type PollTimers } from "../src/view/poller";
import { flattenTree, TreeRows, type TreeItem } from "../src/view/treeModel";
import { debounce, dirOf, fileLink, isObject, nameOf, plain, reason, segmentsOf, splitPath } from "../src/view/util";

describe("i18n", () => {
  it("falls back to en for a locale Intl does not know", () => {
    expect(supported("fr-FR")).toBe("fr-FR");
    expect(supported("not a locale!!")).toBe("en");
  });

  it("fills placeholders, numbers in the locale, unknown and inherited names as written", () => {
    expect(fill("{n} files in {dir}", { n: 1234, dir: "src" }, "en")).toBe("1,234 files in src");
    expect(fillerFor("de")("{n}", { n: 1234 })).toBe("1.234");
    expect(fill("{missing} {constructor}", {})).toBe("{missing} {constructor}");
  });

  it("builds a catalogue with plural forms and an English fallback", () => {
    const words = catalogue(
      { title: "Title", "files.one": "{count} file", "files.other": "{count} files" },
      { fr: { title: "Titre" } },
    );
    const fr = words("fr-FR");
    expect(fr.t("title")).toBe("Titre");
    expect(fr.plural("files", 1)).toBe("1 file");
    expect(words("en").plural("files", 3)).toBe("3 files");
    expect(words("en").t("title")).toBe("Title");
    expect(pluralKey("en", "files", 1)).toBe("files.one");
  });
});

describe("formats", () => {
  const f = formats("en");
  const now = new Date(2026, 10, 10, 15, 0, 0).getTime();

  it("counts bytes in binary units with three significant digits", () => {
    expect(f.bytes(0)).toBe("0 B");
    expect(f.bytes(512)).toBe("512 B");
    // `Intl`'s own spaces stay (a plain one in English, a no-break one in German).
    expect(f.bytes(1536)).toBe("1.5 KB");
    expect(f.bytesChange(-1536)).toBe("-1.5 KB");
    expect(f.bytesChange(2048)).toBe("+2 KB");
    // "KB" in every locale whose Intl writes "kB"; another locale's own unit stays.
    expect(formats("de").bytes(1536)).toMatch(/^1,5\sKB$/);
    expect(formats("fr").bytes(1536)).toMatch(/^1,5\s?ko$/);
    expect(sizeText(new Intl.NumberFormat("en", { style: "unit", unit: "megabyte", unitDisplay: "short" }), 3)).toBe("3 MB");
    expect(f.bytes(596 * 1024 * 1024)).toBe("596 MB");
    expect(f.bytes(Number.NaN)).toBe("0 B");
    expect(f.bytesChange(412 * 1024 * 1024)).toBe("+412 MB");
    expect(f.bytesChange(-1.2 * 1024 ** 3)).toMatch(/1\.2 GB$/);
    expect(byteUnit(2048)).toEqual({ unit: "kilobyte", value: 2 });
  });

  it("shows a duration in its largest parts", () => {
    expect(f.duration(0)).toBe("0 sec");
    expect(f.duration(45_000)).toBe("45 sec");
    expect(f.duration(65_000)).toMatch(/1 min.*5 sec/);
    expect(f.duration(12 * 60_000 + 30_000)).toBe("12 min");
    expect(f.duration(((3 * 24 + 4) * 60 + 12) * 60_000)).toMatch(/3 days.*4 hr.*12 min/);
    expect(f.duration(-5)).toBe("0 sec");
  });

  it("says how long ago", () => {
    expect(f.ago(now - 10_000, now, "just now")).toBe("just now");
    expect(f.ago(now + 10_000, now, "just now")).toBe("just now");
    expect(f.ago(now - 5 * 60_000, now)).toMatch(/5 min/);
    expect(f.ago(now - 3 * 3600_000, now)).toMatch(/3 hr/);
    expect(f.ago(now - 2 * 86_400_000, now)).toMatch(/2 days/);
    expect(f.ago(now - 400 * 86_400_000, now)).toMatch(/yr|year/);
  });

  it("names a moment by the day", () => {
    const sameDay = new Date(2026, 10, 10, 9, 5).getTime();
    expect(f.when(sameDay, now)).toBe(f.time(sameDay));
    const lastWeek = new Date(2026, 10, 8, 9, 5).getTime();
    expect(f.when(lastWeek, now)).toBe(new Intl.DateTimeFormat("en", { weekday: "short", hour: "numeric", minute: "2-digit" }).format(lastWeek));
    const old = new Date(2026, 9, 1, 9, 5).getTime();
    expect(f.when(old, now)).toBe(new Intl.DateTimeFormat("en", { dateStyle: "medium", timeStyle: "short" }).format(old));
    expect(f.clock(sameDay)).toMatch(/9:05:00/);
  });
});

describe("util", () => {
  it("guards plain objects", () => {
    expect(isObject({})).toBe(true);
    expect(isObject([])).toBe(false);
    expect(isObject(null)).toBe(false);
    expect(isObject("x")).toBe(false);
  });

  it("reads the message of anything thrown", () => {
    expect(reason(new Error("boom"))).toBe("boom");
    expect(reason("plain")).toBe("plain");
  });

  it("splits paths", () => {
    expect(dirOf("a/b/c.rs")).toBe("a/b");
    expect(dirOf("c.rs")).toBe("");
    expect(nameOf("a/b/c.rs")).toBe("c.rs");
    expect(nameOf("c.rs")).toBe("c.rs");
    expect(splitPath("a/b")).toEqual({ name: "b", dir: "a" });
    expect(segmentsOf("a//b/")).toEqual(["a", "b"]);
  });

  it("links a file at a line", () => {
    expect(fileLink("src/a b.rs")).toBe("papote:files/src/a%20b.rs");
    expect(fileLink("src/a.rs", 12)).toBe("papote:files/src/a.rs?line=12");
    expect(fileLink("src/a.rs", 0)).toBe("papote:files/src/a.rs");
  });

  it("cleans control and bidi characters", () => {
    expect(plain("a\u202Eb\u0007c\td\ne")).toBe("a b c\td e");
    expect(plain("fine")).toBe("fine");
  });

  it("debounces to the last call, with cancel and flush", () => {
    vi.useFakeTimers();
    try {
      const fn = vi.fn();
      const d = debounce(fn, 100);
      d(1);
      d(2);
      vi.advanceTimersByTime(99);
      expect(fn).not.toHaveBeenCalled();
      vi.advanceTimersByTime(1);
      expect(fn.mock.calls).toEqual([[2]]);
      d(3);
      d.cancel();
      vi.advanceTimersByTime(500);
      expect(fn).toHaveBeenCalledTimes(1);
      d(4);
      d.flush();
      expect(fn.mock.calls).toEqual([[2], [4]]);
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("askWith", () => {
  it("answers ok with the checked value, or why not", async () => {
    const check = (v: unknown) => (typeof v === "number" ? v : null);
    expect(await askWith(() => Promise.resolve(3), "h", {}, check, "unreadable")).toEqual({ ok: true, value: 3 });
    expect(await askWith(() => Promise.resolve("x"), "h", {}, check, "unreadable")).toEqual({ ok: false, reason: "unreadable" });
    expect(await askWith(() => Promise.reject(new Error("down")), "h", {}, check, "unreadable")).toEqual({ ok: false, reason: "down" });
  });
});

/** Timers run by hand. */
function manualTimers() {
  const pending = new Map<number, { fn: () => void; ms: number }>();
  let next = 1;
  const timers: PollTimers = {
    set: (fn, ms) => {
      pending.set(next, { fn, ms });
      return next++;
    },
    clear: (h) => { pending.delete(h as number); },
  };
  return {
    timers,
    count: () => pending.size,
    fire: () => {
      const first = [...pending.entries()][0];
      if (!first) throw new Error("no timer");
      pending.delete(first[0]);
      first[1].fn();
    },
    ms: () => [...pending.values()][0]?.ms,
  };
}

const settle = () => new Promise<void>((resolve) => { setTimeout(resolve, 0); });

describe("poller", () => {
  it("reads at once, then on the timer counted from the end of a read, never overlapping", async () => {
    const t = manualTimers();
    const answers: number[] = [];
    const gate: { release: () => void } = { release: () => undefined };
    let n = 0;
    const p = createPoller({
      read: () => new Promise<number>((resolve) => { const v = ++n; gate.release = () => { resolve(v); }; }),
      onAnswer: (v) => answers.push(v),
      everyMs: 5000,
      timers: t.timers,
    });
    p.start();
    p.refresh();
    p.refresh();
    expect(n).toBe(1);
    expect(t.count()).toBe(0);
    gate.release();
    await settle();
    // The refreshes asked while it ran make one more read, not two.
    expect(n).toBe(2);
    gate.release();
    await settle();
    expect(answers).toEqual([1, 2]);
    expect(t.ms()).toBe(5000);
    t.fire();
    expect(n).toBe(3);
  });

  it("drops the answer of an invalidated read", async () => {
    const t = manualTimers();
    const resolvers: ((v: string) => void)[] = [];
    const answers: string[] = [];
    const p = createPoller({
      read: () => new Promise<string>((resolve) => { resolvers.push(resolve); }),
      onAnswer: (v) => answers.push(v),
      everyMs: 1000,
      timers: t.timers,
    });
    p.start();
    p.invalidate();
    resolvers[0]?.("old");
    resolvers[1]?.("new");
    await settle();
    expect(answers).toEqual(["new"]);
  });

  it("now() resolves once the answer was handed over, and at once when hidden", async () => {
    const t = manualTimers();
    const answers: number[] = [];
    let n = 0;
    const p = createPoller({
      read: () => Promise.resolve(++n),
      onAnswer: (v) => answers.push(v),
      everyMs: 1000,
      timers: t.timers,
    });
    await p.now();
    expect(answers).toEqual([]);
    p.start();
    await p.now();
    expect(answers).toEqual([1, 2]);
    p.setVisible(false);
    await p.now();
    expect(n).toBe(2);
  });

  it("pauses when hidden and reads again at once when shown", async () => {
    const t = manualTimers();
    const read = vi.fn(() => Promise.resolve(1));
    const p = createPoller({ read, onAnswer: () => undefined, everyMs: 1000, timers: t.timers });
    p.start();
    await settle();
    expect(t.count()).toBe(1);
    p.setVisible(false);
    expect(t.count()).toBe(0);
    p.refresh();
    expect(read).toHaveBeenCalledTimes(1);
    p.setVisible(true);
    expect(read).toHaveBeenCalledTimes(2);
    await settle();
    expect(t.count()).toBe(1);
  });

  it("does not start while hidden, keeps going after a failure, and stops for good", async () => {
    const t = manualTimers();
    let visible = false;
    const errors: unknown[] = [];
    const read = vi.fn(() => Promise.reject(new Error("no")));
    const p = createPoller({ read, onAnswer: () => undefined, onError: (e) => errors.push(e), everyMs: () => 10, isVisible: () => visible, timers: t.timers });
    p.start();
    expect(read).not.toHaveBeenCalled();
    visible = true;
    p.setVisible(true);
    await settle();
    expect(errors).toHaveLength(1);
    expect(t.count()).toBe(1);
    p.stop();
    expect(t.count()).toBe(0);
    expect(p.running).toBe(false);
  });

  it("reports a read that throws instead of returning a promise", async () => {
    const t = manualTimers();
    const errors: unknown[] = [];
    const read = vi.fn((): Promise<number> => { throw new Error("sync"); });
    const p = createPoller({ read, onAnswer: () => undefined, onError: (e) => errors.push(e), everyMs: 1000, timers: t.timers });
    p.start();
    await settle();
    expect(errors).toEqual([new Error("sync")]);
    expect(t.count()).toBe(1);
    p.stop();
  });
});

describe("tree rows", () => {
  const tree: TreeItem<string>[] = [
    { key: "a", value: "A", children: () => [{ key: "a/x", value: "x" }, { key: "a/y", value: "y", children: () => [{ key: "a/y/z", value: "z" }] }] },
    { key: "b", value: "B" },
  ];

  it("flattens only what is open", () => {
    expect(flattenTree(tree, () => false).map((r) => r.key)).toEqual(["a", "b"]);
    const rows = flattenTree(tree, (k) => k === "a" || k === "a/y");
    expect(rows.map((r) => [r.key, r.depth, r.expanded, r.expandable])).toEqual([
      ["a", 0, true, true],
      ["a/x", 1, false, false],
      ["a/y", 1, true, true],
      ["a/y/z", 2, false, false],
      ["b", 0, false, false],
    ]);
  });

  it("keeps its rows until invalidated or opened", () => {
    let calls = 0;
    const rows = new TreeRows<string>(() => { calls += 1; return tree; });
    expect(rows.rows()).toBe(rows.rows());
    expect(calls).toBe(1);
    rows.setOpen("a", true);
    expect(rows.indexOf("a/y")).toBe(2);
    expect(rows.row("b")?.value).toBe("B");
    expect(rows.isOpen("a")).toBe(true);
    rows.closeAll();
    expect(rows.indexOf("a/y")).toBe(-1);
    rows.invalidate();
    rows.rows();
    expect(calls).toBeGreaterThan(2);
  });
});
