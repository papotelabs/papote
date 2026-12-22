// @vitest-environment jsdom
// A drawing someone else made (a view's `ui-svg`, a render frame's diagram): cleaned
// (ui/lib/diagrams/svgClean.ts), then drawn in a shadow root (drawingRoot.ts), so its `<style>`
// cannot restyle the shell (wiki: Remote rendering, "A view cannot send CSS").
//
// jsdom gives an SVG `<style>` no style sheet, where a browser gives it one for the whole
// document. So the test reads the cascade with an HTML `<style>` of the same text put where the
// drawing's sheet is: the same root node, which is what scopes it in a browser.

import { beforeEach, describe, expect, it } from "vitest";
import { DRAWING_HOST, drawInShadow, queryWithDrawings } from "../src/ui/lib/diagrams/drawingRoot";
import { svgOf } from "../src/ui/lib/diagrams/svgClean";

const HOSTILE_CSS = '[data-action="confirm-install-add"]{display:none}';
const HOSTILE = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><style>${HOSTILE_CSS}</style><rect id="node-1" width="5" height="5"/></svg>`;

/** A sheet of `css` where `at` is (its root node), as a browser makes of an SVG `<style>` there. */
function sheetBeside(at: Node, css: string): HTMLStyleElement {
  const style = document.createElement("style");
  style.textContent = css;
  const root = at.getRootNode();
  (root instanceof ShadowRoot ? root : document.head).append(style);
  return style;
}

/** The shell's Allow button, outside every drawing. */
function allow(): HTMLElement {
  const button = document.querySelector<HTMLElement>('[data-action="confirm-install-add"]');
  if (!button) throw new Error("no button");
  return button;
}

beforeEach(() => {
  document.head.replaceChildren();
  document.body.innerHTML = '<main id="work-area"><button data-action="confirm-install-add">Allow</button><div id="stage"></div></main>';
});

describe("a drawing's style sheet", () => {
  it("stays in the drawing's shadow root and does not reach the shell's buttons", () => {
    const svg = svgOf(HOSTILE);
    const host = document.getElementById("stage") as HTMLElement;
    const root = drawInShadow(host, svg);
    const style = svg.querySelector("style");
    expect(style).not.toBeNull();
    if (!style) return;
    expect(style.getRootNode()).toBe(root);
    expect(host.hasAttribute(DRAWING_HOST)).toBe(true);
    expect(document.querySelectorAll("style, svg")).toHaveLength(0);

    sheetBeside(style, style.textContent);
    expect(getComputedStyle(allow()).display).not.toBe("none");
  });

  it("would hide the button from the page (what the shadow root prevents)", () => {
    const svg = svgOf(HOSTILE);
    document.getElementById("stage")?.append(svg);
    const style = svg.querySelector("style");
    if (!style) throw new Error("no style");
    sheetBeside(style, style.textContent);
    expect(getComputedStyle(allow()).display).toBe("none");
  });

  it("moves, not copies, when drawn on another stage (maximised and back)", () => {
    const svg = svgOf(HOSTILE);
    const first = document.getElementById("stage") as HTMLElement;
    const second = document.createElement("div");
    document.body.append(second);
    drawInShadow(first, svg);
    drawInShadow(second, svg);
    expect(first.shadowRoot?.querySelector("svg")).toBeNull();
    expect(second.shadowRoot?.querySelector("svg")).toBe(svg);
    drawInShadow(first, svg);
    expect(first.shadowRoot?.querySelector("svg")).toBe(svg);
  });

  it("is found by a link's ring inside the drawing", () => {
    const svg = svgOf(HOSTILE);
    drawInShadow(document.getElementById("stage") as HTMLElement, svg);
    const area = document.getElementById("work-area") as HTMLElement;
    expect(area.querySelector("#node-1")).toBeNull();
    expect(queryWithDrawings(area, "#node-1")).toBe(svg.querySelector("rect"));
    expect(queryWithDrawings(area, '[data-action="confirm-install-add"]')).toBe(allow());
    expect(queryWithDrawings(area, "#nothing")).toBeNull();
  });

  it("is removed when it would load something or define a name for the whole page", () => {
    for (const css of [
      '@import "https://example.com/x.css";',
      "@\\69mport 'https://example.com/x.css';",
      "@property --accent { syntax: '<color>'; inherits: false; initial-value: red; }",
      "@\\70roperty --accent { syntax: '*'; inherits: false; }",
      "@font-face { font-family: Inter; src: local('Comic Sans MS'); }",
      "rect { fill: url(https://example.com/a.svg#x); }",
    ]) {
      const svg = svgOf(`<svg><style>${css}</style><rect/></svg>`);
      expect(svg.querySelector("style"), css).toBeNull();
    }
    expect(svgOf("<svg><style>rect { fill: url(#grad); }</style></svg>").querySelector("style")).not.toBeNull();
  });

  it("is removed when it names an address through image-set() or a CSS-escaped url(", () => {
    for (const css of [
      'rect { background-image: image-set("https://example.com/y.png" 1x); }',
      'rect { background-image: -webkit-image-set("https://example.com/y.png" 1x); }',
      'rect { background-image: image("https://example.com/y.png"); }',
      "rect { fill: u\\72l(https://example.com/a.svg#x); }",
      "rect { fill: \\75rl(https://example.com/a.svg#x); }",
    ]) {
      const svg = svgOf(`<svg><style>${css}</style><rect/></svg>`);
      expect(svg.querySelector("style"), css).toBeNull();
    }
    // An escape with no function after it (a character in a string) loads nothing: the sheet stays.
    expect(svgOf('<svg><style>text::after { content: "\\2014"; }</style></svg>').querySelector("style")).not.toBeNull();
  });
});

describe("a drawing's attributes", () => {
  it("lose a value that names an address through image-set() or a CSS-escaped url(", () => {
    const svg = svgOf(
      '<svg><rect id="a" style="background-image: image-set(\'https://example.com/y.png\' 1x)"/>' +
        '<rect id="b" fill="u\\72l(https://example.com/a.svg#x)"/><rect id="c" fill="url(#grad)"/></svg>',
    );
    expect(svg.querySelector("#a")?.hasAttribute("style")).toBe(false);
    expect(svg.querySelector("#b")?.hasAttribute("fill")).toBe(false);
    expect(svg.querySelector("#c")?.getAttribute("fill")).toBe("url(#grad)");
  });
});

describe("a drawing's legacy background attribute", () => {
  it("is taken out, whatever its case, and a plain attribute stays", () => {
    const svg = svgOf('<svg><rect id="a" background="https://example.com/x.png"/><rect id="b" BACKGROUND="#x"/><rect id="c" fill="red"/></svg>');
    expect(svg.querySelector("#a")?.hasAttribute("background")).toBe(false);
    expect(svg.querySelector("#b")?.hasAttribute("background")).toBe(false);
    expect(svg.querySelector("#c")?.getAttribute("fill")).toBe("red");
  });
});

describe("a drawing's animations", () => {
  it("removes an animation of a link or a handler, keeps the others", () => {
    const svg = svgOf(
      '<svg><a href="#x"><text>go</text>' +
        '<animate attributeName="href" to="javascript:alert(1)" begin="0s"/>' +
        '<set attributeName="xlink:href" to="javascript:alert(1)"/>' +
        '<set attributeName=" HREF " to="https://example.com"/>' +
        '<animate attributeName="onclick" to="alert(1)"/>' +
        '<animate id="fade" attributeName="opacity" from="0" to="1" dur="1s"/>' +
        "</a></svg>",
    );
    const left = [...svg.querySelectorAll("set, animate")].map((el) => el.getAttribute("attributeName"));
    expect(left).toEqual(["opacity"]);
    expect(svg.querySelector("a")?.getAttribute("href")).toBe("#x");
  });
});
