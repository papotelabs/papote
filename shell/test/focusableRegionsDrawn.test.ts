// @vitest-environment jsdom
// The boxes the keyboard scrolls (tabindex 0) are named regions or groups, not bare boxes; the options
// of a list whose field keeps the focus (aria-activedescendant) are focusable by script, so never a
// tab stop (SonarQube S6845, S6852).

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { TerminalPasteDialog } from "../src/terminal/TerminalPasteDialog";
import { documentMarkdown } from "../src/state/markdown";
import { CodeBlock } from "../src/ui/lib/copy/Copy";
import { DiagramViewer } from "../src/ui/lib/diagrams/DiagramViewer";
import { Scroll } from "../src/ui/lib/display";
import { DOC_LOOK } from "../src/ui/lib/markdownLook";
import { MdBlocks } from "../src/ui/lib/MarkdownTree";
import { Suggestions } from "../src/ui/lib/Suggestions";

let dispose: (() => void) | undefined;
let host: HTMLElement;

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
});
afterAll(() => {
  vi.unstubAllGlobals();
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

function draw(component: () => unknown): void {
  host = document.createElement("div");
  document.body.append(host);
  dispose = render(component as () => never, host);
}

describe("a focusable scroll box", () => {
  it("is a named region in a document: its code blocks are groups, its tables regions", () => {
    const blocks = documentMarkdown("```sh\nls\n```\n\n| a | b |\n| - | - |\n| 1 | 2 |\n", 0, false, undefined);
    draw(() => createComponent(MdBlocks, { blocks, draw: { look: DOC_LOOK, image: () => null, local: () => undefined } }));
    const pre = host.querySelector("pre");
    expect(pre?.getAttribute("role")).toBe("group");
    expect(pre?.getAttribute("aria-label")).toBe("Code");
    expect(pre?.tabIndex).toBe(0);
    const table = host.querySelector("table")?.parentElement;
    expect(table?.getAttribute("role")).toBe("region");
    expect(table?.getAttribute("aria-label")).toBe("Table");
    expect(table?.tabIndex).toBe(0);
  });

  it("is a group for a code block, named by the caller", () => {
    draw(() => createComponent(CodeBlock, { text: "x", label: "Command", copy: () => Promise.resolve(null) }));
    const pre = host.querySelector("pre");
    expect(pre?.getAttribute("role")).toBe("group");
    expect(pre?.getAttribute("aria-label")).toBe("Command");
    expect(pre?.tabIndex).toBe(0);
  });

  it("is a region for a scroll box", () => {
    draw(() => createComponent(Scroll, { label: "History" }));
    const box = host.querySelector("section");
    expect(box?.getAttribute("role")).toBe("region");
    expect(box?.getAttribute("aria-label")).toBe("History");
    expect(box?.tabIndex).toBe(0);
  });

  it("is a group for a picture that zooms, and none when it does not", () => {
    const svg = () => {
      const el = document.createElementNS("http://www.w3.org/2000/svg", "svg");
      el.setAttribute("viewBox", "0 0 100 50");
      return el;
    };
    draw(() => createComponent(DiagramViewer, { svg: svg(), label: "Flow" }));
    const figure = host.querySelector("figure");
    expect(figure?.getAttribute("role")).toBe("group");
    expect(figure?.getAttribute("aria-label")).toBe("Flow");
    expect(figure?.tabIndex).toBe(0);
    dispose?.();
    host.remove();
    draw(() => createComponent(DiagramViewer, { svg: svg(), label: "Meter", zoom: false }));
    expect(host.querySelector("figure")?.hasAttribute("tabindex")).toBe(false);
  });
});

describe("the preview of a multi-line paste", () => {
  it("is a named region the keyboard can scroll", () => {
    Object.assign(HTMLDialogElement.prototype, {
      showModal(this: HTMLDialogElement) { this.setAttribute("open", ""); },
      close(this: HTMLDialogElement) { this.removeAttribute("open"); },
    });
    draw(() => createComponent(TerminalPasteDialog, { question: { data: new TextEncoder().encode("a\nb\nc"), lines: 3, preview: ["a", "b"] }, onAnswer: () => undefined }));
    const preview = document.querySelector<HTMLElement>("[data-paste-preview]");
    expect(preview?.getAttribute("role")).toBe("region");
    expect(preview?.getAttribute("aria-label")).toBeTruthy();
    expect(preview?.tabIndex).toBe(0);
  });
});

describe("the options of the suggestion list", () => {
  it("can take focus by script only, and a press chooses without taking it from the field", () => {
    const anchor = document.createElement("input");
    document.body.append(anchor);
    const onPick = vi.fn();
    draw(() => createComponent(Suggestions, {
      id: "sg",
      anchor,
      open: true,
      items: [{ value: "a", label: "Alpha" }, { value: "b", label: "Beta" }],
      active: 0,
      field: "Name",
      onPick,
      onHover: () => undefined,
    }));
    const options = [...document.querySelectorAll<HTMLElement>('[role="option"]')];
    expect(options).toHaveLength(2);
    expect(options.map((o) => o.getAttribute("tabindex"))).toEqual(["-1", "-1"]);
    const down = new Event("pointerdown", { bubbles: true, cancelable: true });
    options[1]?.dispatchEvent(down);
    expect(down.defaultPrevented).toBe(true);
    options[1]?.click();
    expect(onPick).toHaveBeenCalledWith(1);
  });
});
