// @vitest-environment jsdom
// A file with a line `.read` cuts, drawn (editorLongLine.test.ts has the document's side): the
// editor's text takes no typing and its `ready` says why, and a `ui-diff` refuses a side that is
// such a document or such a file rather than compare a text that is less than the file's.

import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { CodeEditor } from "../src/editor/CodeEditor";
import { DiffView } from "../src/editor/DiffView";
import { cleanMounts, flush, keepTrack, mountPart, stubLayout, viewIn, viewsIn, type Answer } from "./editorMount";

beforeAll(stubLayout);
afterEach(cleanMounts);

/** A three-line file read in parts, whose second line `.read` cuts (under the diff's 2 MB: the line is what refuses it). */
const cutFile: Record<string, Answer> = {
  "ed.open": () => ({ version: "v1", size: 1_500_000, lines: 3, eol: "\n", encoding: "utf-8", mode: "buffer" }),
  "ed.read": (args) => {
    const from = Number(args.from);
    return from === 2 ? { version: "v1", from, to: from, text: "start…", cut: 2 } : { version: "v1", from, to: from, text: `line ${String(from)}` };
  },
};

describe("a file with a cut line, drawn", () => {
  it("takes no typing, and ready says why", async () => {
    keepTrack("cut1");
    const m = mountPart(CodeEditor, "ui-code-editor", { doc: "cut1", path: "big.js", source: "ed" }, cutFile);
    await flush();
    const view = viewIn(m.host);
    expect(view.state.doc.toString()).toBe("line 1\nstart…\nline 3");
    expect(view.state.readOnly).toBe(true);
    expect(m.events.find(([name]) => name === "ready")?.[1]).toMatchObject({ version: "v1", readOnly: true, readOnlyReason: "long-line" });
  });

  it("is not a side of a diff, as a document or as a file", async () => {
    keepTrack("cut2");
    mountPart(CodeEditor, "ui-code-editor", { doc: "cut2", path: "big.js", source: "ed" }, cutFile);
    await flush();
    const whole: Answer = () => ({ version: "h1", size: 3, lines: 2, eol: "\n", encoding: "utf-8", mode: "buffer", text: "a\nb" });
    const head = { label: "HEAD", source: "git", args: { path: "big.js" } };
    const answers = { ...cutFile, "git.open": whole };
    for (const b of [{ label: "Yours", doc: "cut2" }, { label: "On disk", source: "ed", args: { path: "big.js" } }]) {
      const m = mountPart(DiffView, "ui-diff", { path: "big.js", a: head, b }, answers);
      await flush();
      expect(m.events.filter(([name]) => name === "error").map(([, p]) => p), b.label).toEqual([{ code: "long-line", message: `${b.label} has a line too long for the editor to hold whole.` }]);
      expect(viewsIn(m.host), b.label).toHaveLength(0);
    }
  });
});
