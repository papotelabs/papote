// A Shift range over a long list (views/scenarioList.ts): the shell holds only the rows near the
// screen, so the `selected` of its event has holes; the list fills the range from every row it
// draws (filtered, in tree order), adds it to the selection with Ctrl, and sends the whole back.

import { afterEach, describe, expect, it, vi } from "vitest";
import type { Scenario } from "../shared/types.ts";
import { act, boot, changed } from "./harness.ts";
import { signIn } from "./fixtures.ts";
import type { FakeShell, Node } from "./fakeShell.ts";

afterEach(() => vi.useRealTimers());

const id = (i: number): string => `s${String(i).padStart(3, "0")}`;
const many: Scenario[] = Array.from({ length: 200 }, (_, i) => ({
  ...signIn, id: id(i), name: `Scenario ${String(i).padStart(3, "0")}`, tags: [i % 2 === 0 ? "even" : "odd"],
}));
/** The ids from `from` to `to`, both included, every `step`. */
const ids = (from: number, to: number, step = 1): string[] => {
  const out: string[] = [];
  for (let i = from; i <= to; i += step) out.push(id(i));
  return out;
};

const list = (shell: FakeShell): Node => shell.one("ui-tree");
const calls = (shell: FakeShell, handler: string) => shell.calls.filter((c) => c.handler === handler).map((c) => c.args);

interface Gesture { key: string; index: number; anchor?: number; selected: string[]; ctrl?: boolean; shift?: boolean; via?: "click" | "key" }
/** A select event as the shell sends it, `selected` holding only the rows it holds, which it shows until the view sets another. */
const select = (shell: FakeShell, g: Gesture) => {
  list(shell).props.selected = [...g.selected];
  return act(shell, list(shell), "select", {
    key: g.key, index: g.index, ...(g.anchor === undefined ? {} : { anchor: g.anchor }), selected: g.selected, via: g.via ?? "click",
    mods: { ctrl: g.ctrl ?? false, shift: g.shift ?? true, alt: false },
  });
};

describe("a Shift range over rows the shell does not hold", () => {
  it("takes every row from the anchor down to the row clicked, and sends the whole selection back", async () => {
    const { shell } = await boot({ scenarios: many, runs: [], findings: [] });
    await select(shell, { key: id(180), index: 180, anchor: 5, selected: ids(170, 180) });
    expect(list(shell).props.selected).toEqual(ids(5, 180));
    expect(shell.all("ui-page-header").some((h) => h.props.title === "176 scenarios selected")).toBe(true);
    await act(shell, shell.byText("ui-button", "Run 176 scenarios"));
    expect(calls(shell, "createBatch")).toEqual([{ scenarios: ids(5, 180) }]);
  });

  it("takes the rows upward too, and by Shift+keys", async () => {
    const { shell } = await boot({ scenarios: many, runs: [], findings: [] });
    await select(shell, { key: id(5), index: 5, anchor: 180, selected: ids(5, 15) });
    expect(list(shell).props.selected).toEqual(ids(5, 180));
    await select(shell, { key: id(199), index: 199, anchor: 0, selected: ids(190, 199), via: "key" });
    expect(list(shell).props.selected).toEqual(ids(0, 199));
  });

  it("adds the range to what was selected with Ctrl+Shift", async () => {
    const { shell } = await boot({ scenarios: many, runs: [], findings: [] });
    await select(shell, { key: id(190), index: 190, selected: [id(190)], shift: false });
    await select(shell, { key: id(5), index: 5, selected: [id(190), id(5)], ctrl: true, shift: false });
    await select(shell, { key: id(100), index: 100, anchor: 5, selected: [id(190), ...ids(5, 20)], ctrl: true });
    expect(list(shell).props.selected).toEqual([id(190), ...ids(5, 100)]);
    await act(shell, shell.byText("ui-button", "Run 97 scenarios"));
    expect(calls(shell, "createBatch")).toEqual([{ scenarios: [...ids(5, 100), id(190)] }]);
  });

  it("applies no range without Shift, anchor or not", async () => {
    const { shell } = await boot({ scenarios: many, runs: [], findings: [] });
    await select(shell, { key: id(100), index: 100, anchor: 5, selected: [id(5), id(100)], ctrl: true, shift: false });
    await act(shell, shell.byText("ui-button", "Run 2 scenarios"));
    expect(calls(shell, "createBatch")).toEqual([{ scenarios: [id(5), id(100)] }]);
  });

  it("fills the range from the rows the filter lets through", async () => {
    const { shell } = await boot({ scenarios: many, runs: [], findings: [] });
    await act(shell, shell.one("ui-chip", { label: "even" }), "press");
    // Row i now shows scenario 2i: rows 2 to 80 are scenarios 4 to 160.
    await select(shell, { key: id(160), index: 80, anchor: 2, selected: ids(150, 160, 2) });
    expect(list(shell).props.selected).toEqual(ids(4, 160, 2));
    await act(shell, shell.byText("ui-button", "Run 79 scenarios"));
    expect(calls(shell, "createBatch")).toEqual([{ scenarios: ids(4, 160, 2) }]);
  });

  it("takes the scenarios of a folder in the range, open or closed", async () => {
    const { shell } = await boot({ scenarios: [...box, ...many], runs: [], findings: [] });
    // Rows: dir:box, its three scenarios, then the 200 at the top level.
    await select(shell, { key: "dir:box", index: 0, anchor: 203, selected: ["dir:box", "box/a", "box/b", "box/c", ...ids(0, 40)] });
    expect(list(shell).props.selected).toEqual(["box/a", "box/b", "box/c", ...ids(0, 199)]);
    await act(shell, list(shell), "toggle", { key: "dir:box", expanded: false });
    // Closed: dir:box, then the 200.
    await select(shell, { key: id(150), index: 151, anchor: 0, selected: ids(140, 150) });
    await act(shell, shell.byText("ui-button", "Run 154 scenarios"));
    expect(calls(shell, "createBatch")).toEqual([{ scenarios: [...box.map((x) => x.id), ...ids(0, 150)] }]);
  });
});

/** Scenarios in folder `dir`, named after `names`. */
const inDir = (dir: string, names: string[]): Scenario[] => names.map((name) => ({ ...signIn, id: `${dir}/${name}`, dir, name: `${dir} ${name}` }));
const box = inDir("box", ["a", "b", "c"]);
const collapse = (shell: FakeShell, dir: string) => act(shell, list(shell), "toggle", { key: `dir:${dir}`, expanded: false });

// The shell's `anchor` is a row number it keeps while the rows change under it: each event below
// carries the stale anchor and the `selected` the shell builds from it, from the rows it holds.
describe("a Shift range after the rows changed", () => {
  it("starts at the row last clicked after a folder above it closed", async () => {
    const { shell } = await boot({ scenarios: [...box, ...many], runs: [], findings: [] });
    // Rows: dir:box, box/a..c, then scenario i at row 4 + i.
    await select(shell, { key: id(50), index: 54, selected: [id(50)], shift: false });
    await collapse(shell, "box");
    // Now scenario i is at row 1 + i; the shell still starts at row 54, holding rows 90 to 110.
    await select(shell, { key: id(100), index: 101, anchor: 54, selected: ids(89, 100) });
    expect(list(shell).props.selected).toEqual(ids(50, 100));
  });

  it("starts at the row last clicked after the filter changed", async () => {
    const { shell } = await boot({ scenarios: many, runs: [], findings: [] });
    await select(shell, { key: id(10), index: 10, selected: [id(10)], shift: false });
    await act(shell, shell.one("ui-chip", { label: "even" }), "press");
    // Row i now shows scenario 2i: scenario 10 is row 5, the shell's anchor still row 10.
    await select(shell, { key: id(40), index: 20, anchor: 10, selected: ids(20, 40, 2) });
    expect(list(shell).props.selected).toEqual(ids(10, 40, 2));
  });

  it("starts at the row last clicked after a refresh added a scenario above it", async () => {
    const { shell, backend } = await boot({ scenarios: many, runs: [], findings: [] });
    await select(shell, { key: id(100), index: 100, selected: [id(100)], shift: false });
    backend.scenarios.push(...inDir("new", ["x"]));
    await changed(shell);
    // Rows: dir:new, new/x, then scenario i at row 2 + i; the shell holds rows 130 to 160.
    await select(shell, { key: id(150), index: 152, anchor: 100, selected: ids(128, 150) });
    expect(list(shell).props.selected).toEqual(ids(100, 150));
  });

  it("falls back to the shell's anchor when the row last clicked is gone, else to the row clicked alone", async () => {
    const { shell, backend } = await boot({ scenarios: many, runs: [], findings: [] });
    await select(shell, { key: id(100), index: 100, selected: [id(100)], shift: false });
    backend.scenarios = backend.scenarios.filter((x) => x.id !== id(100));
    await changed(shell);
    // Row 100 is scenario 101 now; scenario i above it at row i - 1.
    await select(shell, { key: id(150), index: 149, anchor: 100, selected: ids(101, 150) });
    expect(list(shell).props.selected).toEqual(ids(101, 150));

    await select(shell, { key: id(180), index: 179, selected: [id(180)], shift: false });
    backend.scenarios = backend.scenarios.filter((x) => x.id < id(150));
    await changed(shell);
    // 149 rows left: neither scenario 180 nor row 179 is there.
    await select(shell, { key: id(120), index: 119, anchor: 179, selected: ids(120, 149) });
    expect(list(shell).props.selected).toEqual([id(120)]);
  });

  it("keeps with Ctrl+Shift what was selected before, not the shell's range from its stale anchor", async () => {
    const { shell } = await boot({ scenarios: [...box, ...many], runs: [], findings: [] });
    await select(shell, { key: id(50), index: 54, selected: [id(50)], shift: false });
    await select(shell, { key: id(150), index: 154, selected: [id(50), id(150)], ctrl: true, shift: false });
    await collapse(shell, "box");
    // Scenario i at row 1 + i; the shell ranges from its row 154 and holds rows 110 to 160.
    await select(shell, { key: id(120), index: 121, anchor: 154, selected: [id(50), id(150), ...ids(120, 149), ...ids(151, 153)], ctrl: true });
    expect(list(shell).props.selected).toEqual([id(50), ...ids(120, 150)]);
    await act(shell, shell.byText("ui-button", "Run 32 scenarios"));
    expect(calls(shell, "createBatch")).toEqual([{ scenarios: [id(50), ...ids(120, 150)] }]);
  });

  it("starts a Shift+arrow range at the row last selected by key", async () => {
    const { shell } = await boot({ scenarios: [...box, ...many], runs: [], findings: [] });
    await select(shell, { key: id(10), index: 14, selected: [id(10)], shift: false, via: "key" });
    await collapse(shell, "box");
    // Scenario 10 is row 11; Shift+Down goes to row 12, the shell ranging from its row 14.
    await select(shell, { key: id(11), index: 12, anchor: 14, selected: ids(11, 13), via: "key" });
    expect(list(shell).props.selected).toEqual([id(10), id(11)]);
  });
});

describe("a Shift range over a folder's row", () => {
  const scenarios = [...inDir("a1", ["x"]), ...box, ...many];

  it("takes of an open folder only the scenarios in the range", async () => {
    const { shell } = await boot({ scenarios, runs: [], findings: [] });
    // Rows: dir:a1, a1/x, dir:box, box/a, box/b, box/c, then the 200.
    await select(shell, { key: "a1/x", index: 1, selected: ["a1/x"], shift: false });
    await select(shell, { key: "box/a", index: 3, anchor: 1, selected: ["a1/x", "dir:box", "box/a"] });
    expect(list(shell).props.selected).toEqual(["a1/x", "box/a"]);
    await act(shell, shell.byText("ui-button", "Run 2 scenarios"));
    expect(calls(shell, "createBatch")).toEqual([{ scenarios: ["a1/x", "box/a"] }]);
    await act(shell, shell.byText("ui-button", "Delete 2 scenarios"));
    await act(shell, shell.one("ui-confirm"), "confirm");
    expect(calls(shell, "deleteScenario")).toEqual([{ id: "a1/x" }, { id: "box/a" }]);
  });

  it("takes every scenario of a closed folder", async () => {
    const { shell } = await boot({ scenarios, runs: [], findings: [] });
    await collapse(shell, "box");
    // Rows: dir:a1, a1/x, dir:box, then scenario i at row 3 + i.
    await select(shell, { key: "a1/x", index: 1, selected: ["a1/x"], shift: false });
    await select(shell, { key: id(2), index: 5, anchor: 1, selected: ["a1/x", "dir:box", ...ids(0, 2)] });
    await act(shell, shell.byText("ui-button", "Run 7 scenarios"));
    expect(calls(shell, "createBatch")).toEqual([{ scenarios: ["a1/x", ...box.map((x) => x.id), ...ids(0, 2)] }]);
  });
});
