// @vitest-environment jsdom
// Kept under `keep` (useKept.ts): a zoomable figure's zoom and pan (diagrams/ZoomPane.tsx), the
// "Show source" fold of a diagram that was not drawn (MarkdownDiagram.tsx), and a `ui-conflict`'s
// choices, tied to the text they were made on and told to the owner again (git/conflictKept.ts).

import { createComponent, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { Conflict } from "../src/ui/lib/git/Conflict";
import { choicesFor, readChoices, textHash } from "../src/ui/lib/git/conflictKept";
import { Pane, readView, type PaneApi } from "../src/ui/lib/diagrams/ZoomPane";
import { keptKeys, stubLayout } from "./keptLayout";

vi.mock("../src/state/frames", () => ({
  framesAvailable: () => true,
  drawInFrame: () => Promise.reject(new Error("Parse error on line 1")),
}));

const { FrameDiagram } = await import("../src/ui/lib/diagrams/MarkdownDiagram");

let unstub: () => void = () => undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  unstub = stubLayout();
});
afterAll(() => { unstub(); vi.unstubAllGlobals(); });

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

function draw(part: () => JSX.Element): HTMLElement {
  dispose?.();
  document.body.innerHTML = "";
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(part, host);
  return host;
}

describe("a figure's zoom and pan", () => {
  /** A 200 × 200 drawing in a 100 px box: fitted, it is drawn at half its size. */
  const pane = (keep?: string) => {
    let api: PaneApi | undefined;
    const host = draw(() => createComponent(Pane, {
      draw: () => document.createElement("span"), size: { w: 200, h: 200 }, height: () => 100, cap: 1,
      plainWheel: false, gestures: true, api: (a) => { api = a; }, keep, keepAt: "pre0.",
    }));
    const stage = host.firstElementChild?.firstElementChild;
    if (!api || !(stage instanceof HTMLElement)) throw new Error("no pane");
    return { api, scale: () => /scale\(([\d.]+)\)/.exec(stage.style.transform)?.[1] };
  };

  it("are kept as the person zooms, drawn again, and forgotten when fitted", () => {
    const first = pane("fig");
    expect(first.scale()).toBe("0.5");
    first.api.zoom(2);
    expect(first.scale()).toBe("1");
    expect(keptKeys()).toEqual(["papote.ui.element:fig#pre0.zoom"]);
    const again = pane("fig");
    expect(again.scale()).toBe("1");
    again.api.fit();
    expect(again.scale()).toBe("0.5");
    expect(keptKeys()).toEqual([]);
  });

  it("are not kept with no name", () => {
    pane().api.zoom(2);
    expect(keptKeys()).toEqual([]);
    expect(pane().scale()).toBe("0.5");
  });

  it("are read back only as a positive scale and a finite offset", () => {
    expect(readView({ scale: 2, x: -3, y: 4 })).toEqual({ scale: 2, x: -3, y: 4 });
    for (const bad of [null, { scale: 0, x: 0, y: 0 }, { scale: 1, x: "0", y: 0 }, { scale: Infinity, x: 0, y: 0 }]) expect(readView(bad)).toBeUndefined();
  });
});

describe("a diagram that was not drawn", () => {
  const diagram = () => draw(() => createComponent(FrameDiagram, {
    lang: "mermaid", source: "graph", drawer: { workspace: "dev", plugin: "diagrams", frame: "render" }, kept: { keep: "doc", at: "pre0." },
  }));
  const fold = async (host: HTMLElement) => {
    await vi.waitFor(() => { expect(host.querySelector("[data-diagram-failed] details")).not.toBeNull(); });
    const el = host.querySelector<HTMLDetailsElement>("[data-diagram-failed] details");
    if (!el) throw new Error("no fold");
    return el;
  };

  it("keeps its source shown, under the document's name and its place", async () => {
    const el = await fold(diagram());
    expect(el.open).toBe(false);
    el.open = true;
    el.dispatchEvent(new Event("toggle"));
    expect(keptKeys()).toEqual(["papote.ui.element:doc#pre0.source"]);
    expect((await fold(diagram())).open).toBe(true);
  });
});

describe("a conflict's choices", () => {
  const text = "a\n<<<<<<< ours\nx\n=======\ny\n>>>>>>> theirs\nb\n<<<<<<< ours\nm\n=======\nn\n>>>>>>> theirs\n";
  const conflict = (keep: string | undefined, onChange = vi.fn(), body = text) => ({
    onChange,
    host: draw(() => createComponent(Conflict, { label: "Conflicts", text: body, keep, onChange })),
  });
  const press = (host: HTMLElement, action: string, index = 0) => {
    host.querySelector<HTMLElement>(`[data-conflict="${String(index)}"] [data-conflict-action="${action}"]`)?.click();
  };

  it("are kept with their text while partial, drawn again and told to the owner marked restored", () => {
    const first = conflict("file:a.txt");
    press(first.host, "theirs");
    const made = first.onChange.mock.calls[0]?.[0] as { text: string; resolved: number; total: number };
    // A press's change is not marked.
    expect(made).toEqual({ text: expect.any(String) as string, resolved: 1, total: 2 });
    expect(keptKeys()).toEqual(["papote.ui.element:file:a.txt#choices"]);
    const again = conflict("file:a.txt");
    expect(again.onChange).toHaveBeenCalledOnce();
    expect(again.onChange).toHaveBeenCalledWith({ ...made, restored: true });
    expect(again.host.querySelector('[data-conflict="0"] [data-conflict-action="undo"]')).not.toBeNull();
    // Undone: nothing is kept.
    press(again.host, "undo");
    expect(keptKeys()).toEqual([]);
  });

  it("are not kept once complete, stay drawn, and are kept again when an Undo makes them partial", () => {
    const first = conflict("file:a.txt");
    press(first.host, "theirs", 0);
    press(first.host, "ours", 1);
    expect(first.onChange).toHaveBeenLastCalledWith({ text: "a\ny\nb\nm\n", resolved: 2, total: 2 });
    expect(keptKeys()).toEqual([]);
    expect(first.host.querySelectorAll('[data-conflict-action="undo"]')).toHaveLength(2);
    press(first.host, "undo", 1);
    expect(keptKeys()).toEqual(["papote.ui.element:file:a.txt#choices"]);
    press(first.host, "both", 1);
    // Drawn again after the set was made complete: nothing comes back, nothing is told.
    const again = conflict("file:a.txt");
    expect(again.onChange).not.toHaveBeenCalled();
    expect(again.host.querySelector('[data-conflict-action="undo"]')).toBeNull();
  });

  it("are none for another text, and are not kept with no name", () => {
    press(conflict("file:a.txt").host, "ours");
    const other = conflict("file:a.txt", vi.fn(), `${text}more\n`);
    expect(other.onChange).not.toHaveBeenCalled();
    expect(other.host.querySelector('[data-conflict-action="undo"]')).toBeNull();
    dispose?.();
    localStorage.clear();
    const plain = conflict(undefined);
    press(plain.host, "ours");
    expect(keptKeys()).toEqual([]);
    expect(conflict(undefined).host.querySelector('[data-conflict-action="undo"]')).toBeNull();
  });

  it("are read back only as valid pairs, and only for conflicts the text has", () => {
    expect(textHash("a")).not.toBe(textHash("b"));
    expect(readChoices({ hash: "h", choices: [[0, "ours"], [3, "both"]] })).toEqual({ hash: "h", choices: [[0, "ours"], [3, "both"]] });
    for (const bad of [null, { hash: 1, choices: [] }, { hash: "h", choices: [[0, "mine"]] }, { hash: "h", choices: [[-1, "ours"]] }, { hash: "h", choices: [0] }]) expect(readChoices(bad)).toBeUndefined();
    expect([...choicesFor({ hash: "h", choices: [[0, "ours"], [3, "both"]] }, "h", 2)]).toEqual([[0, "ours"]]);
    expect(choicesFor({ hash: "h", choices: [[0, "ours"]] }, "other", 2).size).toBe(0);
    expect(choicesFor(null, "h", 2).size).toBe(0);
  });
});
