import { EditorSelection, EditorState } from "@codemirror/state";
import type { PreparedPreset } from "@bindings/PreparedPreset";
import { describe, expect, it } from "vitest";
import { pageOffsetField, setPageOffset } from "../src/editor/page";
import { selectionFacts, selectionLines, selectionText } from "../src/editor/selectionFacts";
import { editorPlaceOf, presetEntries } from "../src/editor/selectionPresets";
import type { PresetItem } from "../src/state/preparedMenu";
import { SEPARATOR, type MenuAction } from "../src/ui/lib/contextMenu";

const TEXT = ["one", "two", "three", "four", "five"].join("\n");

/** `anchor`, `head`: offsets in TEXT. */
function stateWith(anchor: number, head = anchor, offset = 0): EditorState {
  const state = EditorState.create({ doc: TEXT, selection: EditorSelection.single(anchor, head), extensions: pageOffsetField });
  return offset === 0 ? state : state.update({ effects: setPageOffset.of(offset) }).state;
}
/** The offset of line `n` (1-based) of TEXT, column `col`. */
const at = (n: number, col = 0) => TEXT.split("\n").slice(0, n - 1).reduce((sum, l) => sum + l.length + 1, 0) + col;

describe("selectionLines", () => {
  it("is null for an empty selection", () => {
    expect(selectionLines(stateWith(at(2, 1)), "a.rs")).toBeNull();
    expect(selectionFacts(stateWith(at(2, 1)), "a.rs")).toBeNull();
  });

  it("names one line as a single number", () => {
    expect(selectionLines(stateWith(at(2, 0), at(2, 3)), "src/a.rs")).toEqual({
      path: "src/a.rs", from: 2, to: 2, lines: "2", link: "file:src/a.rs#2",
    });
  });

  it("names a range, whichever way it was dragged", () => {
    const down = selectionLines(stateWith(at(2, 1), at(4, 2)), "a.rs");
    const up = selectionLines(stateWith(at(4, 2), at(2, 1)), "a.rs");
    expect(down).toEqual({ path: "a.rs", from: 2, to: 4, lines: "2-4", link: "file:a.rs#2-4" });
    expect(up).toEqual(down);
  });

  it("leaves out the line a whole-line selection ends at the start of", () => {
    expect(selectionLines(stateWith(at(2), at(4)), "a.rs")?.lines).toBe("2-3");
    // Within one line, the start of the next is the only line left: still that line.
    expect(selectionLines(stateWith(at(2), at(3)), "a.rs")?.lines).toBe("2");
  });

  it("counts a window page's lines as the file's", () => {
    expect(selectionLines(stateWith(at(1), at(2, 2), 99), "big.log")).toMatchObject({ from: 100, to: 101, lines: "100-101" });
  });
});

describe("selectionText", () => {
  it("is the buffer's text of the main selection", () => {
    const state = stateWith(at(2, 1), at(3, 2));
    expect(selectionText(state)).toBe("wo\nth");
    expect(selectionFacts(state, "a.rs")).toMatchObject({ lines: "2-3", selection: "wo\nth" });
  });
});

describe("editorPlaceOf", () => {
  it("takes the node's place, else none", () => {
    expect(editorPlaceOf("files.editor-selection", "dev", "files")).toEqual({ workspace: "dev", place: "files.editor-selection", owner: "files" });
    expect(editorPlaceOf("", "dev", "files")).toBeNull();
    expect(editorPlaceOf(3, "dev", "files")).toBeNull();
    expect(editorPlaceOf(undefined, null, "files")).toBeNull();
  });
});

describe("presetEntries", () => {
  const preset = (title: string): PreparedPreset => ({
    id: `files.${title}`, plugin: "files", place: "files.editor-selection", places: ["files.editor-selection"], title, prompt: "{{ fact.selection }}",
    syntax: "jinja", inputs: [], needsDialog: false, needs: [], priority: 0, hidden: false, edited: false, missing: [],
  });
  const item = (title: string, missing: string[] = []): PresetItem => ({
    preset: preset(title), plugin: null, id: `prepared.files.${title}`, icon: "wand", missing, place: "files.editor-selection", rawPlace: "files.editor-selection", file: null,
  });

  it("adds nothing when the place offers none", () => {
    expect(presetEntries([], () => undefined, () => undefined)).toEqual([]);
  });

  it("puts a line, the presets, then Configure…", () => {
    const picked: string[] = [];
    let configured = 0;
    const entries = presetEntries([item("explain"), item("review", ["path"])], (i) => picked.push(i.id), () => { configured += 1; });
    expect(entries[0]).toBe(SEPARATOR);
    const [explain, review, configure] = entries.slice(1) as MenuAction[];
    expect(explain).toMatchObject({ id: "prepared.files.explain", label: "explain", icon: "wand", disabled: false, detail: undefined });
    expect(review).toMatchObject({ id: "prepared.files.review", disabled: true, detail: "needs path" });
    expect(configure).toMatchObject({ id: "prepared.configure", icon: "settings" });
    explain?.run();
    configure?.run();
    expect(picked).toEqual(["prepared.files.explain"]);
    expect(configured).toBe(1);
  });
});
