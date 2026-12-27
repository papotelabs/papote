// @vitest-environment jsdom
// A fenced block drawn by a plugin's frame (ui/lib/diagrams/MarkdownDiagram.tsx), drawn: a theme
// switch draws it again, and the new drawing reaches the page (wiki: Diagrams plugin › Protocol),
// rather than the viewer keeping the one it was made with. A tree drawn as a picture disposes the
// runtime of each tree a new one replaces. A drawing in the document is capped again when the
// window gets shorter, and a press does not capture the pointer (a graph node's click reaches it).

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const drawInFrame = vi.fn<() => Promise<string>>();
vi.mock("../src/state/frames", () => ({ drawInFrame, framesAvailable: () => true }));

const { FrameDiagram } = await import("../src/ui/lib/diagrams/MarkdownDiagram");
const { setThemeChoice } = await import("../src/state/theme");
const { UiPicture } = await import("../src/ui/lib/diagrams/UiPicture");
const { ViewRuntime } = await import("../src/plugins/runtime");
const { DiagramViewer } = await import("../src/ui/lib/diagrams/DiagramViewer");
const { svgOf } = await import("../src/ui/lib/diagrams/svgClean");

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
});

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

/** Lets the resource's promise and the redraw run. */
async function drawn(): Promise<void> {
  for (let i = 0; i < 4; i++) await new Promise((r) => setTimeout(r, 0));
}

/** The id of the rectangle the page shows, inside the drawing's shadow root. */
function shownRect(host: HTMLElement): string | null {
  const stages = [...host.querySelectorAll("figure div")].filter((d) => d.shadowRoot !== null);
  return stages[0]?.shadowRoot?.querySelector("rect")?.id ?? null;
}

describe("a fenced block drawn by a frame", () => {
  it("shows the drawing made after a theme switch", async () => {
    setThemeChoice("light");
    let n = 0;
    drawInFrame.mockImplementation(() => { n += 1; return Promise.resolve(`<svg viewBox="0 0 10 10"><rect id="drawing-${String(n)}" width="5" height="5"/></svg>`); });
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(FrameDiagram, { lang: "mermaid", source: "graph TD; a-->b", drawer: { workspace: "w", plugin: "diagrams", frame: "draw" } }), host);
    await drawn();
    expect(shownRect(host)).toBe("drawing-1");
    setThemeChoice("dark");
    await drawn();
    expect(drawInFrame).toHaveBeenCalledTimes(2);
    expect(shownRect(host)).toBe("drawing-2");
  });
});

describe("a tree drawn as a picture", () => {
  it("disposes the runtime of the tree a new one replaces, not only the last", () => {
    const disposed = vi.spyOn(ViewRuntime.prototype, "dispose");
    const text = (id: string) => ({ id, kind: "element" as const, tag: "ui-text", props: {}, events: [], children: [{ id: `${id}t`, kind: "text" as const, data: id }] });
    const [node, setNode] = createSignal(text("first"));
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(UiPicture, { workspace: "w", plugin: "mockups", lang: "ui", width: 320, get node() { return node(); }, label: "Mockup" }), host);
    expect(disposed).toHaveBeenCalledTimes(0);
    setNode(text("second"));
    expect(disposed).toHaveBeenCalledTimes(1);
    dispose();
    dispose = undefined;
    expect(disposed).toHaveBeenCalledTimes(2);
    disposed.mockRestore();
  });
});

describe("a drawing in the document", () => {
  const tall = () => svgOf('<svg viewBox="0 0 100 1000"><rect width="100" height="1000"/></svg>');

  it("is capped again at 70% of the window when the window gets shorter", () => {
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(DiagramViewer, { svg: tall(), label: "Tall", fit: "none" }), host);
    const box = host.querySelector<HTMLElement>("figure > div");
    const before = window.innerHeight;
    expect(box?.style.blockSize).toBe(`${String(Math.round(before * 0.7))}px`);
    vi.stubGlobal("innerHeight", 400);
    window.dispatchEvent(new Event("resize"));
    expect(box?.style.blockSize).toBe("280px");
    vi.stubGlobal("innerHeight", before);
  });

  it("does not capture the pointer on a press, so the click reaches what was pressed", () => {
    const capture = vi.fn();
    HTMLElement.prototype.setPointerCapture = capture;
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(DiagramViewer, { svg: tall(), label: "Tall" }), host);
    const box = host.querySelector<HTMLElement>("figure > div");
    const pointer = (type: string, x: number) => new MouseEvent(type, { bubbles: true, button: 0, clientX: x, clientY: 0 });
    box?.dispatchEvent(pointer("pointerdown", 10));
    box?.dispatchEvent(pointer("pointermove", 11));
    box?.dispatchEvent(pointer("pointerup", 11));
    expect(capture).not.toHaveBeenCalled();
    // A drag past the slop pans, and captures then.
    box?.dispatchEvent(pointer("pointerdown", 10));
    box?.dispatchEvent(pointer("pointermove", 30));
    expect(capture).toHaveBeenCalledTimes(1);
  });
});
