// A file with a line over what one `.read` carries (1 MiB): the backend answers only the line's
// start and names it in `cut`. The buffer then holds less than the file, and offsets in it are not
// the file's: such a document is read-only, is never saved or merged, and is never taken as the
// whole text of the disk (rebase's reload, Keep mine, Take theirs, a diff's side).

import { describe, expect, it } from "vitest";
import { readSide } from "../src/editor/diffSides";
import { EditorDocument, type Call } from "../src/editor/document";
import { loadDocument, readOpen, readPart, readWhole, saveDocument } from "../src/editor/session";
import { applyEdit, rebaseDocument, resolveConflict, saveSynced } from "../src/editor/sync";

/** What `.read` answers for the cut line: its start. */
const START = "xxxxxxxx…";
const CUT_TEXT = `a\n${START}\nc`;

/** The file on disk: the line `.read` cuts, and whether `open` says so (an older backend does not). */
interface Disk {
  version: string;
  lines: string[];
  cut: number | null;
  says: boolean;
  /** Runs at each `.read` (the person typing while the file is read). */
  onRead?: () => void;
  /** `open` answers that the file is not text. */
  binary?: boolean;
}

type Handler = (args: Record<string, unknown>) => unknown;

const whole = (): Disk => ({ version: "v1", lines: ["a", "b"], cut: null, says: false });
const long = (says: boolean): Disk => ({ version: "v1", lines: ["a", "long", "c"], cut: 2, says });
/** The disk gets a line `.read` cuts, as `version`. */
function grow(disk: Disk, version: string): void {
  Object.assign(disk, { version, lines: ["a", "long", "c"], cut: 2 });
}

/** A document over `disk`, never sent inline: `.read` answers up to the cut line, it alone, then the rest. */
function setup(disk: Disk, more: Record<string, Handler> = {}) {
  const calls: string[] = [];
  const answers: Record<string, Handler> = {
    "ed.open": () => disk.binary === true ? { binary: true } : {
      version: disk.version, size: 1_500_000, lines: disk.lines.length, eol: "\n", encoding: "utf-8", mode: "buffer",
      ...(disk.says && disk.cut !== null ? { readOnly: true, readOnlyReason: "long-line" } : {}),
    },
    "ed.read": (a) => {
      disk.onRead?.();
      const from = Number(a.from);
      if (a.version !== disk.version) throw Object.assign(new Error("changed"), { code: "changed" });
      if (from === disk.cut) return { version: disk.version, from, to: from, text: START, cut: from };
      const to = disk.cut !== null && disk.cut > from ? disk.cut - 1 : disk.lines.length;
      return { version: disk.version, from, to, text: disk.lines.slice(from - 1, to).join("\n") };
    },
    ...more,
  };
  const call: Call = (handler, args) => {
    calls.push(handler);
    return Promise.resolve().then(() => {
      const answer = answers[handler];
      if (!answer) throw new Error(`no ${handler}`);
      return answer(args);
    });
  };
  const doc = new EditorDocument("k", "big.js", "ed", call);
  const events: [string, unknown][] = [];
  doc.emit = (name, payload) => { events.push([name, payload]); };
  return { doc, events, calls, call };
}

async function opened(disk: Disk, more: Record<string, Handler> = {}) {
  const s = setup(disk, more);
  await loadDocument(s.doc);
  return s;
}

const text = (doc: EditorDocument) => doc.state?.doc.toString();
const named = (events: [string, unknown][], name: string) => events.filter(([n]) => n === name).map(([, p]) => p);
const ready = (version: string, lines: number) => ({ version, mode: "buffer", lines, eol: "\n", encoding: "utf-8" });
const LOCKED = { readOnly: true, readOnlyReason: "long-line" };
const reload: Handler = (a) => ({ version: `not ${String(a.base)}`, reload: true });

describe("opening a file with a cut line", () => {
  it("is read-only, and ready says why, when only the read's cut tells it (an older backend)", async () => {
    const { doc, events, calls } = await opened(long(false));
    expect(text(doc)).toBe(CUT_TEXT);
    expect(doc.info).toMatchObject({ readOnly: true, readOnlyReason: "long-line", dirty: false });
    expect(events).toEqual([["ready", { ...ready("v1", 3), ...LOCKED }], ["dirty", { dirty: false, rev: 0 }]]);
    expect(calls).toEqual(["ed.open", "ed.read", "ed.read", "ed.read"]);
  });

  it("passes on open's own reason, with a cut line and without one", async () => {
    const cut = await opened(long(true));
    expect(cut.events[0]).toEqual(["ready", { ...ready("v1", 3), ...LOCKED }]);
    const inline = await opened(whole(), { "ed.open": () => ({ version: "v1", size: 3, lines: 2, mode: "buffer", text: "a\nb", readOnly: true, readOnlyReason: "long-line" }) });
    expect(inline.events[0]).toEqual(["ready", { ...ready("v1", 2), ...LOCKED }]);
    expect(inline.doc.info.readOnly).toBe(true);
    expect(inline.calls).toEqual(["ed.open"]);
  });

  it("never sends a save, nor takes an edit made against the file's text", async () => {
    const { doc, events, calls } = await opened(long(false), { "ed.save": () => ({ version: "v2" }) });
    // An edit that got past the widget's lock: still nothing of the cut text reaches the disk.
    doc.apply({ changes: { from: 0, insert: "X" } });
    await saveDocument(doc);
    await saveSynced(doc);
    applyEdit(doc, { base: "v1", changes: [{ from: 2, to: 3, insert: "B" }] });
    expect(calls).not.toContain("ed.save");
    expect(named(events, "error")).toEqual([{ code: "read-only", message: "The document is read-only." }]);
    expect(text(doc)).toBe(`X${CUT_TEXT}`);
  });

  it("keeps a file read in several whole parts editable, with no reason in ready", async () => {
    const lines = ["one", "two", "three"];
    const { doc, events, calls } = await opened({ ...whole(), lines }, {
      "ed.read": (a) => ({ version: "v1", from: a.from, to: a.from, text: lines[Number(a.from) - 1] }),
      "ed.save": () => ({ version: "v2" }),
    });
    expect(text(doc)).toBe("one\ntwo\nthree");
    expect(doc.info).toMatchObject({ readOnly: false, readOnlyReason: null });
    expect(events[0]).toEqual(["ready", ready("v1", 3)]);
    expect(events[0]?.[1]).not.toHaveProperty("readOnly");
    expect(events[0]?.[1]).not.toHaveProperty("readOnlyReason");
    doc.apply({ changes: { from: 0, insert: "X" } });
    await saveDocument(doc);
    expect(calls.at(-1)).toBe("ed.save");
    expect(doc.base).toBe("v2");
  });

  it("leaves window mode as it was: no reason, the page shown with the line's start", async () => {
    const { doc, events } = await opened(long(true), {
      "ed.open": () => ({ version: "v1", size: 99_000_000, lines: 3, eol: "\n", encoding: "utf-8", mode: "window", readOnly: true, readOnlyReason: "long-line" }),
    });
    expect(events[0]).toEqual(["ready", { ...ready("v1", 3), mode: "window" }]);
    expect(events[0]?.[1]).not.toHaveProperty("readOnlyReason");
    expect(doc.info).toMatchObject({ mode: "window", readOnly: true, readOnlyReason: null });
    expect(text(doc)).toBe(CUT_TEXT);
  });
});

describe("the disk's whole text when the file has a cut line", () => {
  it("is refused, at the first cut line or as soon as open says so", async () => {
    const disk = whole();
    const { doc, calls } = await opened(disk);
    grow(disk, "v2");
    calls.length = 0;
    await expect(readWhole(doc)).rejects.toMatchObject({ code: "long-line" });
    expect(calls).toEqual(["ed.open", "ed.read", "ed.read"]);
    disk.says = true;
    calls.length = 0;
    await expect(readWhole(doc)).rejects.toMatchObject({ code: "long-line" });
    expect(calls).toEqual(["ed.open"]);
    Object.assign(disk, { version: "v3", cut: null });
    await expect(readWhole(doc)).resolves.toEqual({ version: "v3", text: "a\nlong\nc" });
  });

  it("a clean buffer is opened again and shows read-only", async () => {
    const disk = whole();
    const { doc, events } = await opened(disk, { "ed.changes": reload });
    grow(disk, "v2");
    await rebaseDocument(doc);
    expect(doc.info).toMatchObject({ phase: { kind: "ready" }, readOnly: true, readOnlyReason: "long-line", dirty: false });
    expect(doc.base).toBe("v2");
    expect(text(doc)).toBe(CUT_TEXT);
    expect(named(events, "ready").at(-1)).toEqual({ ...ready("v2", 3), ...LOCKED });
    expect(named(events, "conflict")).toEqual([]);
  });

  it("a buffer typed in while the disk is read keeps the person's text", async () => {
    const disk = whole();
    const { doc, events } = await opened(disk, { "ed.changes": reload });
    grow(disk, "v2");
    disk.onRead = () => {
      disk.onRead = undefined;
      doc.apply({ changes: { from: 0, insert: "typed " } });
    };
    await rebaseDocument(doc);
    expect(named(events, "conflict")).toEqual([{ theirs: "not v1" }]);
    expect(text(doc)).toBe("typed a\nb");
    expect(doc.info).toMatchObject({ readOnly: false, dirty: true });
    expect(doc.base).toBe("v1");
  });

  it("a dirty buffer keeps its text: Keep mine is refused and says why, Take theirs opens the file again", async () => {
    const disk = whole();
    const { doc, events } = await opened(disk, { "ed.changes": reload });
    doc.apply({ changes: { from: 0, insert: "mine " } });
    grow(disk, "v2");
    await rebaseDocument(doc);
    expect(named(events, "conflict")).toEqual([{ theirs: "not v1" }]);

    await resolveConflict(doc, "mine");
    expect(named(events, "error")).toEqual([{ code: "long-line", message: expect.stringContaining("too long") as unknown }]);
    expect(named(events, "resolved")).toEqual([]);
    expect(text(doc)).toBe("mine a\nb");
    expect(doc.base).toBe("v1");
    expect(doc.info).toMatchObject({ readOnly: false, dirty: true });
    // Still offsets in the text of v1, which the buffer holds whole.
    expect(doc.changesSinceBase()).toEqual([{ from: 0, to: 0, insert: "mine " }]);

    await resolveConflict(doc, "theirs");
    expect(text(doc)).toBe(CUT_TEXT);
    expect(doc.info).toMatchObject({ readOnly: true, readOnlyReason: "long-line", dirty: false });
    expect(events.slice(-3)).toEqual([
      ["ready", { ...ready("v2", 3), ...LOCKED }],
      ["dirty", { dirty: false, rev: 0 }],
      ["resolved", { choice: "theirs", version: "v2", rev: 0 }],
    ]);
  });

  it("says any other failure of the read as before, the buffer untouched", async () => {
    const disk = whole();
    const { doc, events } = await opened(disk, { "ed.changes": reload });
    disk.binary = true;
    await rebaseDocument(doc);
    doc.apply({ changes: { from: 0, insert: "mine " } });
    await resolveConflict(doc, "mine");
    expect(named(events, "error").map((e) => (e as { code: string }).code)).toEqual(["binary", "binary"]);
    expect(text(doc)).toBe("mine a\nb");
    expect(doc.info).toMatchObject({ phase: { kind: "ready" }, readOnly: false });
  });

  it("Take theirs says the failure, not resolved, when the file cannot be opened again", async () => {
    const disk = whole();
    let broken = false;
    const { doc, events } = await opened(disk, {
      "ed.read": () => {
        if (broken) throw Object.assign(new Error("gone"), { code: "unavailable" });
        return { version: "v1", from: 1, to: 2, text: "a\nb" };
      },
    });
    doc.apply({ changes: { from: 0, insert: "mine " } });
    Object.assign(disk, { version: "v2", lines: ["a", "long", "c"], cut: 2, says: true });
    broken = true;
    await resolveConflict(doc, "theirs");
    expect(doc.info.phase).toEqual({ kind: "failed", code: "unavailable", message: "gone" });
    expect(named(events, "error")).toEqual([{ code: "unavailable", message: "gone" }]);
    expect(named(events, "resolved")).toEqual([]);
  });
});

describe("a document that holds a cut text", () => {
  it("is opened again on rebase, never given the disk's changes; editable once the line is gone", async () => {
    const disk = long(true);
    const { doc, events, calls } = await opened(disk, {
      // An older backend: offsets in the file's text, which the buffer does not hold.
      "ed.changes": () => ({ version: "v2", changes: [{ from: 2, to: 1_500_000, insert: "" }] }),
      "ed.save": () => ({ version: "v9" }),
    });
    Object.assign(disk, { version: "v2", lines: ["A", "long", "c"] });
    calls.length = 0;
    await rebaseDocument(doc);
    expect(calls).toEqual(["ed.open", "ed.read", "ed.read", "ed.read"]);
    expect(text(doc)).toBe(`A\n${START}\nc`);
    expect(doc.base).toBe("v2");
    expect(doc.info).toMatchObject({ readOnly: true, readOnlyReason: "long-line" });

    // No edits to settle: neither choice reads or changes anything.
    calls.length = 0;
    await resolveConflict(doc, "mine");
    await resolveConflict(doc, "theirs");
    expect(calls).toEqual([]);
    expect(named(events, "resolved")).toEqual([]);

    Object.assign(disk, { version: "v3", lines: ["A", "short", "c"], cut: null });
    await rebaseDocument(doc);
    expect(text(doc)).toBe("A\nshort\nc");
    expect(doc.info).toMatchObject({ readOnly: false, readOnlyReason: null });
    expect(named(events, "ready").at(-1)).toEqual(ready("v3", 3));
    expect(named(events, "ready").at(-1)).not.toHaveProperty("readOnly");
    doc.apply({ changes: { from: 0, insert: "X" } });
    await saveDocument(doc);
    expect(calls.at(-1)).toBe("ed.save");
    expect(calls).not.toContain("ed.changes");
  });
});

describe("answers that lie about a cut line", () => {
  const part = { version: "v", from: 2, to: 4, text: "x" };

  it("keeps a cut that is a line of the part, and refuses any other value", () => {
    expect(readPart({ ...part, cut: 3 })).toEqual({ ...part, cut: 3 });
    expect(readPart({ ...part, cut: null })).toEqual(part);
    expect(readPart(part)).not.toHaveProperty("cut");
    for (const cut of [0, 1, 5, -2, 2.5, Number.NaN, "2", true, false, {}, [2]]) {
      expect(() => readPart({ ...part, cut }), JSON.stringify(cut)).toThrow(/cut is not a line/);
    }
  });

  it("fails the load rather than show a text whose cut cannot be read", async () => {
    const { doc, events } = await opened(whole(), { "ed.read": () => ({ version: "v1", from: 1, to: 2, text: "a\nb", cut: "1" }) });
    expect(doc.info.phase).toMatchObject({ kind: "failed", code: "bad-answer" });
    expect(named(events, "ready")).toEqual([]);
    expect(doc.state).toBeNull();
  });

  it("takes only the known reason from open, which makes it read-only even sent alone", () => {
    const ok = { version: "v1", size: 5, lines: 2, mode: "buffer" };
    for (const readOnlyReason of ["LONG-LINE", "encoding", "", 5, true, null, {}, ["long-line"]]) {
      const said = readOpen({ ...ok, readOnly: true, readOnlyReason });
      expect(said, JSON.stringify(readOnlyReason)).toMatchObject({ readOnly: true });
      expect(said, JSON.stringify(readOnlyReason)).not.toHaveProperty("readOnlyReason");
      expect(readOpen({ ...ok, readOnlyReason }), JSON.stringify(readOnlyReason)).not.toHaveProperty("readOnly");
    }
    expect(readOpen({ ...ok, readOnlyReason: "long-line" })).toMatchObject({ readOnly: true, readOnlyReason: "long-line" });
    expect(readOpen({ ...ok, readOnly: false, readOnlyReason: "long-line" })).toMatchObject({ readOnly: true });
  });
});

describe("a diff's side with a cut line", () => {
  const side = { kind: "source" as const, label: "On disk", source: "ed", args: { path: "big.js" } };

  it("is not compared: by the read's cut, or by open's reason before anything is read", async () => {
    const older = setup(long(false));
    await expect(readSide(older.call, side)).rejects.toMatchObject({ code: "long-line", message: expect.stringContaining("On disk") as unknown });
    const newer = setup(long(true));
    await expect(readSide(newer.call, side)).rejects.toMatchObject({ code: "long-line" });
    expect(newer.calls).toEqual(["ed.open"]);
    const fine = setup(whole());
    expect((await readSide(fine.call, side)).toString()).toBe("a\nb");
  });
});
