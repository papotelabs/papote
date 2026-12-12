// @vitest-environment jsdom
// The code editor drawn (review S10, 2026-12-07): work an editor started that answers after its
// view went (the 3 s ring timer, a go-to-definition answer, a page of a huge file) must not hand
// the document the dead view's state, and `ready` is said once per load and per node shown, not
// again on a page swap. Mounts `CodeEditor` (and so `EditorSurface`) as a view places it.

import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { CodeEditor } from "../src/editor/CodeEditor";
import { languageActionsOf } from "../src/editor/extensionView";
import { ringField } from "../src/editor/reveal";
import { WINDOW_LINES } from "../src/editor/session";
import { cleanMounts, flush, mountPart, names, storedDoc, stubLayout, viewIn, type Answer } from "./editorMount";

beforeAll(stubLayout);
afterEach(() => { cleanMounts(); vi.useRealTimers(); });

let ids = 0;
const freshId = () => `late${String(++ids)}`;

/** A `ui-code-editor` showing document `doc`. */
const editor = (doc: string, answers: Record<string, Answer>, props: Record<string, unknown> = {}) =>
  mountPart(CodeEditor, "ui-code-editor", { doc, path: "a.rs", source: "ed", ...props }, answers);

const TEXT = "fn main() {}\nlet x = 1;\n";
const open = (text = TEXT): Answer => () => ({ version: "v1", size: text.length, lines: text.split("\n").length, eol: "\n", encoding: "utf-8", mode: "buffer", text });

/** A huge file of `lines` lines, `line n` each, read a page at a time; `hold()` makes reads wait for `release()`. */
function hugeFile(lines: number) {
  let held = false;
  let waiting: (() => void)[] = [];
  const answers: Record<string, Answer> = {
    "ed.open": () => ({ version: "v1", size: 1, lines, eol: "\n", encoding: "utf-8", mode: "window" }),
    "ed.read": (args) => {
      const from = Number(args.from);
      const to = Math.min(Number(args.to), lines);
      const text = Array.from({ length: to - from + 1 }, (_, i) => `line ${String(from + i)}`).join("\n");
      const part = { version: "v1", from, to, text };
      return held ? new Promise((resolve) => { waiting.push(() => { resolve(part); }); }) : part;
    },
  };
  return {
    answers,
    hold: () => { held = true; },
    release: () => { held = false; for (const go of waiting.splice(0)) go(); waiting = []; },
  };
}

describe("ready", () => {
  it("is said once when a node shows a document that loads, then dirty", async () => {
    const m = editor(freshId(), { "ed.open": open() });
    await flush();
    expect(m.host.querySelector("[data-phase]")?.getAttribute("data-phase")).toBe("ready");
    expect(names(m.events).filter((n) => n === "ready" || n === "dirty")).toEqual(["ready", "dirty"]);
  });

  it("is said again, once, for a document shown again", async () => {
    const id = freshId();
    const first = editor(id, { "ed.open": open() });
    await flush();
    first.unmount();
    const again = editor(id, { "ed.open": open() });
    await flush();
    expect(names(again.events).filter((n) => n === "ready" || n === "dirty")).toEqual(["ready", "dirty"]);
  });

  it("is not said again when another page of a huge file comes in", async () => {
    const lines = WINDOW_LINES * 3;
    const id = freshId();
    const m = editor(id, hugeFile(lines).answers);
    await flush();
    expect(storedDoc(id).info.page?.from).toBe(1);
    m.command("reveal", { line: lines - 10 });
    await flush();
    expect(storedDoc(id).info.page?.from).toBeGreaterThan(1);
    expect(names(m.events).filter((n) => n === "ready")).toHaveLength(1);
  });
});

describe("work that answers after the editor went", () => {
  it("a ring's timer leaves the document as typed since", async () => {
    const id = freshId();
    const m = editor(id, { "ed.open": open() });
    await flush();
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    m.command("reveal", { line: 1, ring: true });
    m.unmount();
    // The tab is gone; the document stays, and is edited while no node shows it.
    const doc = storedDoc(id);
    doc.apply({ changes: { from: 0, insert: "// note\n" } });
    const rev = doc.rev;
    vi.advanceTimersByTime(3000);
    expect(doc.state?.doc.toString()).toBe(`// note\n${TEXT}`);
    expect(doc.rev).toBe(rev);
    expect(doc.info.dirty).toBe(true);
    expect(doc.changesSinceBase()).toEqual([{ from: 0, to: 0, insert: "// note\n" }]);
  });

  it("a transaction sent to a retired view is dropped", async () => {
    const id = freshId();
    const m = editor(id, { "ed.open": open() });
    await flush();
    const v = viewIn(m.host);
    m.unmount();
    const doc = storedDoc(id);
    doc.apply({ changes: { from: 0, insert: "a" } });
    const state = doc.state;
    v.dispatch({ changes: { from: 0, to: 2 } });
    expect(doc.state).toBe(state);
    expect(doc.state?.doc.toString()).toBe(`a${TEXT}`);
  });

  it("a definition list that comes after a tab switch leaves the new editor's state the document's", async () => {
    let answer: (value: unknown) => void = () => undefined;
    const answers: Record<string, Answer> = {
      "ed.open": open(),
      "ed.extend": (args) => (args.slot === "files.editor.definition" ? new Promise((resolve) => { answer = resolve; }) : { results: [] }),
      "ed.live": () => ({ results: [] }),
    };
    const props = { extensions: ["files.editor.definition"] };
    const id = freshId();
    const first = editor(id, answers, props);
    await flush();
    const old = viewIn(first.host);
    expect(languageActionsOf(old)?.definition(old, 3)).toBe(true);
    await flush();
    first.unmount();
    const again = editor(id, answers, props);
    await flush();
    const live = viewIn(again.host);
    live.dispatch({ selection: { anchor: 5 } });
    answer({ results: [{ slot: "files.editor.definition", plugin: "rust", priority: 1, items: [{ path: "a.rs", line: 1 }, { path: "b.rs", line: 2 }] }] });
    await flush();
    expect(storedDoc(id).state).toBe(live.state);
    expect(names(first.events)).not.toContain("navigate");
  });

  it("a page read after the editor went does not put the old page back", async () => {
    const lines = WINDOW_LINES * 3;
    const file = hugeFile(lines);
    const id = freshId();
    const m = editor(id, file.answers);
    await flush();
    file.hold();
    m.command("reveal", { line: lines - 10 });
    await flush();
    m.unmount();
    file.release();
    await flush();
    const doc = storedDoc(id);
    const shown = doc.info.page;
    expect(shown?.from).toBeGreaterThan(1);
    // The text is the page the store says it holds, not the page the dead view had.
    expect(doc.state?.doc.line(1).text).toBe(`line ${String(shown?.from)}`);
  });
});

describe("the ring", () => {
  it("is cleared after 3 s in each editor, whichever rang last", async () => {
    const a = editor(freshId(), { "ed.open": open() });
    const b = editor(freshId(), { "ed.open": open() });
    await flush();
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    a.command("reveal", { line: 1, ring: true });
    vi.advanceTimersByTime(1000);
    b.command("reveal", { line: 2, ring: true });
    const ringed = (host: HTMLElement) => viewIn(host).state.field(ringField).size;
    expect(ringed(a.host)).toBe(1);
    vi.advanceTimersByTime(2000);
    expect(ringed(a.host)).toBe(0);
    expect(ringed(b.host)).toBe(1);
    vi.advanceTimersByTime(1000);
    expect(ringed(b.host)).toBe(0);
  });
});
