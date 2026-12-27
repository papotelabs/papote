// Mermaid as the render frame draws it (frame/draw.ts), run in Node: Mermaid 13 needs no DOM.
// Each kind of diagram is drawn in the theme's colours, a block that cannot be drawn says why, and
// a hostile block gives a drawing that can neither run nor reach out, whatever its own
// `%%{init}%%` or front matter asks. The shell cleans every SVG again (svgClean.ts): these tests
// hold what Mermaid itself answers, so a Mermaid that loosens it fails here before it ships.

import { describe, expect, it } from "vitest";
import { draw } from "../frame/draw.ts";

const mermaid = (source: string, theme: Record<string, unknown> = { dark: false }) => draw({ lang: "mermaid", source, theme });

/** An opening or closing tag with double-quoted attributes: all Mermaid writes. */
const TAG = /<(\/?)([A-Za-z][\w:.-]*)((?:\s+[\w:.-]+="[^"]*")*)\s*\/?>/g;

/** Elements that run, load, or carry HTML or a style sheet. */
const RUNS_OR_LOADS = [
  "script", "foreignobject", "style", "iframe", "frame", "object", "embed", "img", "link", "meta", "base", "form", "input", "button",
  "textarea", "select", "audio", "video", "set", "animate", "animatetransform", "animatemotion",
];

/** The opening tags of `svg`, each with its attributes. Fails when the text holds anything but whole tags and escaped text. */
function tagsOf(svg: string): { name: string; attrs: [string, string][] }[] {
  expect(svg.replace(TAG, "")).not.toMatch(/[<>]/);
  return [...svg.matchAll(TAG)]
    .filter((m) => m[1] === "")
    .map((m) => ({ name: m[2] ?? "", attrs: [...(m[3] ?? "").matchAll(/([\w:.-]+)="([^"]*)"/g)].map((a): [string, string] => [a[1] ?? "", a[2] ?? ""]) }));
}

/** An address that leaves the document: any scheme but a raster `data:` image, or another host (`//host`). */
function leaves(address: string): boolean {
  const a = address.trim();
  if (/^[a-z][a-z0-9+.-]*:/i.test(a)) return !/^data:image\/(png|jpeg|gif|webp)[;,]/i.test(a);
  return /^[/\\]{2}/.test(a);
}

/** Fails when `svg` holds an element, a handler, a link or a value that could run or reach out. */
function expectInert(svg: string): void {
  for (const { name, attrs } of tagsOf(svg)) {
    expect(RUNS_OR_LOADS, `<${name}>`).not.toContain(name.toLowerCase());
    for (const [attr, value] of attrs) {
      const where = `${name}[${attr}="${value.slice(0, 80)}"]`;
      const local = attr.toLowerCase().replace(/^[^:]*:/, "");
      expect(local.startsWith("on"), where).toBe(false);
      expect(value, where).not.toContain("evil.test");
      if (local === "href" || local === "src") expect(leaves(value), where).toBe(false);
      else expect(/url\((?!#)|javascript:|@import|expression\(/i.test(value), where).toBe(false);
    }
  }
}

const KINDS: [string, string, string][] = [
  ["flowchart", "flowchart TD\n  A[Start] --> B{Is it ok?}\n  B -- Yes --> C(Rounded)\n  subgraph Group\n    C --> D((Circle))\n  end", "Start"],
  ["sequence", "sequenceDiagram\n  participant A as Alice\n  actor B as Bob\n  A->>B: Hello Bob\n  Note right of B: Bob thinks\n  B-->>A: Hi Alice", "Hello Bob"],
  ["class", "classDiagram\n  class Animal {\n    +String name\n    +eat() void\n  }\n  Animal <|-- Dog\n  note for Dog \"Good boy\"", "Animal"],
  ["state", "stateDiagram-v2\n  [*] --> Idle\n  Idle --> Running : start\n  Running --> [*]", "Idle"],
  ["ER", "erDiagram\n  CUSTOMER ||--o{ ORDER : places\n  CUSTOMER {\n    string name\n  }", "CUSTOMER"],
  ["gantt", "gantt\n  dateFormat YYYY-MM-DD\n  section Design\n  Draft :done, a1, 2026-01-01, 10d\n  Review :active, a2, after a1, 5d", "Draft"],
];

describe("a Mermaid block", () => {
  it.each(KINDS)("draws a %s diagram in the theme's colours, light and dark", async (_kind, source, word) => {
    const light = await mermaid(source, { dark: false, accent: "#123456", accentSoft: "#abcdef", font: "Test Sans" });
    expect(light.startsWith("<svg ")).toBe(true);
    // The shell sizes a drawing by the width and height of its viewBox (DiagramViewer's `naturalSize`).
    expect(light).toMatch(/^<svg [^>]*viewBox="-?[\d.]+ -?[\d.]+ [1-9][\d.]* [1-9][\d.]*"/);
    expect(light).toContain(`>${word}<`);
    for (const fromTheme of ["#123456", "#abcdef", "Test Sans"]) expect(light).toContain(fromTheme);
    expectInert(light);
    const dark = await mermaid(source, { dark: true });
    for (const fromTheme of ["#e4dbf0", "#332c40"]) expect(dark).toContain(fromTheme);
    expect(dark).not.toContain("#efeaf4");
    expectInert(dark);
  });

  it("gives each drawing an id of its own", async () => {
    const ids = await Promise.all([mermaid("flowchart LR\n  A --> B"), mermaid("flowchart LR\n  A --> B")]);
    const [first, second] = ids.map((svg) => /^<svg [^>]*\bid="(diagrams-\d+)"/.exec(svg)?.[1]);
    expect(first).toBeDefined();
    expect(second).toBeDefined();
    expect(first).not.toBe(second);
  });

  it("says where a block is wrong, and draws the next one", async () => {
    await expect(mermaid("flowchart TD\n  A --> \n  B --x-- [")).rejects.toThrow(/line 3/);
    expect((await mermaid("flowchart LR\n  A --> B")).startsWith("<svg ")).toBe(true);
  });

  it("says a text is no diagram, without the hint meant for integrators", async () => {
    const failed = await mermaid("hello world").then(() => null, (e: unknown) => e);
    expect(failed).toBeInstanceOf(Error);
    const message = failed instanceof Error ? failed.message : "";
    expect(message).toContain("No diagram type detected");
    expect(message).toContain("hello world");
    expect(message).not.toMatch(/\n|registerPlugins/);
    await expect(mermaid("")).rejects.toThrow(/No diagram type detected/);
  });

  it("draws label tags as text: formatting stays, any other tag shows as written", async () => {
    const svg = await mermaid('flowchart LR\n  A["one<br/>two"] --> B["<b>bold</b> <span style=\'color:red\'>span</span>"]');
    expect(svg).toContain('font-weight="bold">bold<');
    expect(svg).toContain("&lt;span");
    expectInert(svg);
  });
});

const X = "alert(1)";
const init = (config: unknown) => `%%{init: ${JSON.stringify(config)}}%%`;
const LOOSE = { securityLevel: "loose", htmlLabels: true, imageLabels: true, linkSchemes: ["javascript"], secure: [], flowchart: { htmlLabels: true } };

/** Blocks Mermaid draws: what each asks for must not be in the drawing. */
const HOSTILE: [string, string][] = [
  ["tags in labels", `flowchart LR\n  A["<script>${X}</script>s"] --> B["<img src=x onerror=${X}>i"]\n  B --> C["<svg onload=${X}></svg><iframe src='https://evil.test/f'></iframe>"]\n  C --> D["<a href='javascript:${X}'>js</a> <a href='https://evil.test/a'>out</a>"]`],
  ["tags in edge labels", `flowchart LR\n  A -->|"<img src=x onerror=${X}>"| B\n  A -- "<script>${X}</script>" --> C`],
  ["tags in a subgraph title", `flowchart LR\n  subgraph S ["<script>${X}</script>"]\n    A --> B\n  end`],
  ["a javascript: link", `flowchart LR\n  A --> B\n  click A href "javascript:${X}"`],
  ["a javascript: link in another case", `flowchart LR\n  A --> B\n  click A href "JaVaScRiPt:${X}"`],
  ["a javascript: link after a space", `flowchart LR\n  A --> B\n  click A href " javascript:${X}"`],
  ["a javascript: link split by a tab", `flowchart LR\n  A --> B\n  click A href "java\tscript:${X}"`],
  ["a javascript: link split by an entity", `flowchart LR\n  A --> B\n  click A href "java&#x09;script:${X}"`],
  ["a vbscript: link", `flowchart LR\n  A --> B\n  click A href "vbscript:msgbox(1)"`],
  ["a data: page link", `flowchart LR\n  A --> B\n  click A href "data:text/html,<script>${X}</script>"`],
  ["a link to another host", `flowchart LR\n  A --> B\n  click A "https://evil.test/c" _blank`],
  ["a link to another host without a scheme", `flowchart LR\n  A --> B\n  click A href "//evil.test/x"`],
  ["a link written with backslashes", `flowchart LR\n  A --> B\n  click A href "\\\\evil.test\\x"`],
  ["a click callback", `flowchart LR\n  A --> B\n  click A call cb()`],
  ["tags in a tooltip", `flowchart LR\n  A --> B\n  click A href "/rel" "tip <script>${X}</script>"`],
  ["Markdown links", `flowchart LR\n  A["\`[js](javascript:alert) [out](https://evil.test/md) [host](//evil.test/x)\`"] --> B`],
  ["a Markdown image", `flowchart LR\n  A["\`![alt](https://evil.test/p2.png)\`"] --> B`],
  ["an image tag", `flowchart LR\n  A["<img src='https://evil.test/p1.png'>"] --> B`],
  ["image shapes", `flowchart LR\n  C@{ img: "https://evil.test/p3.png", label: "x", h: 40 }\n  D@{ img: "//evil.test/p4.png", label: "y", h: 40 }\n  E@{ img: "data:image/svg+xml,<svg onload=${X}>", label: "z", h: 40 }\n  C --> D --> E`],
  ["an icon name with a handler", `flowchart LR\n  C@{ icon: "fa:user\\" onload=\\"${X}", label: "x" }\n  C --> D`],
  ["a style that loads", `flowchart LR\n  A:::x --> B\n  classDef x fill:red;background:url(https://evil.test/s)`],
  ["tags in the title", `---\ntitle: "</title><script>${X}</script>"\n---\nflowchart LR\n  A --> B`],
  ["tags in the accessible title", `flowchart LR\n  accTitle: </title><script>${X}</script>\n  accDescr: </desc><img src=x onerror=${X}>\n  A-->B`],
  ["tags written as entities", `flowchart LR\n  A["#60;script#62;${X}#60;/script#62; &lt;img src=x onerror=${X}&gt;"] --> B`],
  ["a sequence diagram", `sequenceDiagram\n  participant A as <script>${X}</script>\n  link A: Js @ javascript:${X}\n  link A: Out @ https://evil.test/dash\n  A->>A: <img src=x onerror=${X}>\n  Note over A: <svg onload=${X}>`],
  ["a class diagram", `classDiagram\n  class Shape["<img src=x onerror=${X}>"]\n  Shape : +draw() <script>\n  click Shape href "javascript:${X}"`],
  ["a class diagram's link", `classDiagram\n  class Shape\n  link Shape "https://evil.test/cl" "tip"`],
  ["a state diagram", `stateDiagram-v2\n  s1 : <img src=x onerror=${X}><script>${X}</script>\n  [*] --> s1\n  click s1 href "javascript:${X}"`],
  ["an ER diagram", `erDiagram\n  "A<img src=x onerror=${X}>" ||--o{ B : "<script>${X}</script>"`],
  ["a gantt chart", `gantt\n  dateFormat YYYY-MM-DD\n  title <script>${X}</script>\n  section <img src=x onerror=${X}>\n  Task <b onclick=${X}>x</b> :t1, 2026-01-01, 3d\n  click t1 href "javascript:${X}"`],
  ["a pie chart", `pie title <script>${X}</script>\n  "<img src=x onerror=${X}>" : 3\n  "b" : 1`],
  ["a git graph", `gitGraph\n  commit id: "<script>${X}</script>" tag: "<img src=x onerror=${X}>"`],
];

/**
 * What a block's own settings ask for, in a directive and in front matter, and a text the drawing
 * must still hold: an image tag shown as written (labels stayed text), or the node's name.
 */
const SETTINGS: [string, string, string][] = [
  ["a looser security level in a directive", `${init(LOOSE)}\nflowchart LR\n  A["<img src='https://evil.test/p.png'><b>b</b>"] --> B\n  click A call cb()\n  click B href "javascript:${X}"`, "&lt;img"],
  ["a looser security level in front matter", `---\nconfig:\n  securityLevel: loose\n  imageLabels: true\n  linkSchemes: [javascript]\n  themeVariables:\n    mainBkg: "url(https://evil.test/fm)"\n---\nflowchart LR\n  A["<img src='https://evil.test/p5.png'>"] --> B\n  click B href "javascript:${X}"`, "&lt;img"],
  ["a style sheet and colours that load", `${init({ themeCSS: "@import url(https://evil.test/x.css);", themeVariables: { primaryColor: "url(https://evil.test/z)", mainBkg: "red;background:url(https://evil.test/m)", lineColor: '#0f0" onload="alert(1)' } })}\nflowchart LR\n  A --> B`, ">A<"],
  ["a font that closes the style", `${init({ fontFamily: "x);--_mb:red;background:url(https://evil.test/f);--y:(", themeVariables: { fontFamily: 'y"><script>alert(1)</script>' } })}\nflowchart LR\n  A --> B`, ">A<"],
];

/** Attempts to break out of an attribute: Mermaid reads them as syntax errors. */
const REFUSED: [string, string][] = [
  ["a quote in a label", `flowchart LR\n  A['x" onload="${X}'] --> B`],
  ["a quote in a style", `flowchart LR\n  A --> B\n  style A fill:#f00" onload="${X}`],
  ["a quote in a node id", `flowchart LR\n  a"onload="${X} --> b`],
];

describe("a hostile Mermaid block", () => {
  it.each(HOSTILE)("%s: the drawing neither runs nor reaches out", async (_what, source) => {
    expectInert(await mermaid(source));
  });

  it.each(SETTINGS)("%s: the block's own settings loosen nothing", async (_what, source, held) => {
    const svg = await mermaid(source);
    expectInert(svg);
    expect(svg).toContain(held);
  });

  it.each(REFUSED)("%s is refused", async (_what, source) => {
    await expect(mermaid(source)).rejects.toThrow(/line \d+/);
  });

  it("keeps a link inside the document, and a raster image written in the block", async () => {
    const svg = await mermaid('flowchart LR\n  A --> B\n  C@{ img: "data:image/png;base64,iVBORw0KGgo=", label: "x", h: 40 }\n  click A href "/docs/page"\n  click B href "#part"');
    expect(svg).toContain('<a href="/docs/page"');
    expect(svg).toContain('<a href="#part"');
    expect(svg).toContain('<image href="data:image/png;base64,iVBORw0KGgo="');
    expectInert(svg);
  });
});
