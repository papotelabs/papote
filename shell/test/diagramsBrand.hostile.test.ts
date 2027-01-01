// The diagram viewer's layout, zoom and size rules, and the avatar and plugin-look helpers, when
// their input is hostile: not-a-list props, duplicate and prototype-named ids, cycles, numbers
// that are not numbers, hostile text, and very large data URLs.

import { describe, expect, it } from "vitest";
import { base64Bytes, encodeAvatar, splitDataUrl } from "../src/ui/brand/avatarChoice";
import { agentIconOf } from "../src/ui/brand/avatarFace";
import { agentLookOf, agentRoleOf, type MarkedPlugins } from "../src/ui/brand/agentLook";
import { layout } from "../src/ui/lib/diagrams/graphLayout";
import { MAX_ZOOM, MIN_ZOOM, naturalSize, panBy, zoomAt } from "../src/ui/lib/diagrams/zoom";

describe("diagrams: layout, zoom and sizes", () => {
  it("lays out nothing without throwing, from anything that is not a list", () => {
    for (const bad of [undefined, null, 5, "x", {}, [null, 3, "n", [], { id: 5 }]]) {
      const out = layout({ nodes: bad, edges: bad, groups: bad, direction: bad });
      expect(out.nodes).toEqual([]);
      expect(Number.isFinite(out.width) && Number.isFinite(out.height)).toBe(true);
    }
  });

  it("drops duplicate ids, edges to nothing and self-loops, and survives cycles and a prototype-named id", () => {
    const nodes = [{ id: "a" }, { id: "a" }, { id: "b" }, { id: "__proto__" }, { id: "constructor" }, { id: "<b>\u202E" }];
    const edges = [
      { from: "a", to: "b" }, { from: "b", to: "a" }, { from: "a", to: "a" }, { from: "a", to: "nope" }, { from: "nope", to: "a" },
      { from: "__proto__", to: "constructor" }, { from: "constructor", to: "__proto__" }, null, 3,
    ];
    const out = layout({ nodes, edges });
    expect(out.nodes.map((n) => n.node.id).sort()).toEqual(["<b>\u202E", "__proto__", "a", "b", "constructor"]);
    expect(out.edges).toHaveLength(4);
    for (const p of out.nodes) expect(Number.isFinite(p.x) && Number.isFinite(p.y) && p.w > 0 && p.h > 0).toBe(true);
    for (const e of out.edges) expect(e.path).not.toMatch(/NaN|undefined|Infinity/);
  });

  it("lays out a long chain and a dense graph within the caps, both directions", () => {
    const nodes = Array.from({ length: 5_000 }, (_, i) => ({ id: `n${String(i)}`, label: "x".repeat(i % 400) }));
    const chain = nodes.slice(1).map((n, i) => ({ from: `n${String(i)}`, to: n.id }));
    for (const direction of ["down", "right", "sideways", 7]) {
      const out = layout({ nodes: nodes.slice(0, 300), edges: chain.slice(0, 299), direction });
      expect(out.nodes.length).toBeGreaterThan(0);
      expect(Number.isFinite(out.width)).toBe(true);
      expect(out.edges.every((e) => !/NaN/.test(e.path))).toBe(true);
    }
    const big = layout({ nodes, edges: chain });
    expect(big.notes.length).toBeGreaterThan(0);
    expect(Number.isFinite(big.height)).toBe(true);
  });

  it("routes a back edge and a forward edge in both directions without NaN", () => {
    for (const direction of ["down", "right"]) {
      const out = layout({ nodes: [{ id: "a" }, { id: "b" }, { id: "c" }], edges: [{ from: "a", to: "b" }, { from: "b", to: "c" }, { from: "c", to: "a" }], direction });
      expect(out.edges).toHaveLength(3);
      for (const e of out.edges) {
        expect(e.path.startsWith("M")).toBe(true);
        expect(Number.isFinite(e.lx) && Number.isFinite(e.ly)).toBe(true);
      }
    }
  });

  it("keeps the zoom inside its limits under any factor and pans a drawing that fits back to its centre", () => {
    const content = { w: 400, h: 300 };
    const box = { w: 800, h: 600 };
    let view = { scale: 1, x: 0, y: 0 };
    for (let n = 0; n < 200; n += 1) view = zoomAt(view, 1.3, 10, 10, content, box);
    expect(view.scale).toBe(MAX_ZOOM);
    for (let n = 0; n < 400; n += 1) view = zoomAt(view, 0.7, 10, 10, content, box);
    expect(view.scale).toBe(MIN_ZOOM);
    expect(panBy(view, 1e9, -1e9, content, box)).toEqual({ scale: MIN_ZOOM, x: (800 - 40) / 2, y: (600 - 30) / 2 });
    for (const factor of [0, -1, Number.POSITIVE_INFINITY]) {
      const out = zoomAt({ scale: 1, x: 0, y: 0 }, factor, 1, 1, content, box);
      expect(out.scale === MIN_ZOOM || out.scale === MAX_ZOOM || out.scale === 1).toBe(true);
    }
  });

  it("reads a size from a viewBox or width and height, and from nothing else", () => {
    expect(naturalSize("0 0 100 50", null, null)).toEqual({ w: 100, h: 50 });
    expect(naturalSize("0,0,100,50", null, null)).toEqual({ w: 100, h: 50 });
    expect(naturalSize("0 0 0 50", "10", "20")).toEqual({ w: 10, h: 20 });
    expect(naturalSize("0 0 -5 50", null, null)).toBeNull();
    expect(naturalSize("0 0 NaN 50", null, null)).toBeNull();
    expect(naturalSize("0 0 Infinity 50", null, null)).toBeNull();
    expect(naturalSize("1 2 3", null, null)).toBeNull();
    expect(naturalSize(null, "100px", "50px")).toEqual({ w: 100, h: 50 });
    expect(naturalSize(null, "100%", "50")).toBeNull();
    expect(naturalSize(null, "1e3", "5")).toBeNull();
    expect(naturalSize(null, "<svg>", "\u202E5")).toBeNull();
    expect(naturalSize("", "", "")).toBeNull();
    expect(naturalSize(null, null, null)).toBeNull();
  });
});

describe("brand: avatars and plugin looks", () => {
  const dataUrl = (mime: string, data: string) => `data:${mime};base64,${data}`;

  it("splits only a well-formed base64 data URL", () => {
    expect(splitDataUrl(dataUrl("image/png", "QUJD"))).toEqual({ mime: "image/png", data: "QUJD" });
    for (const bad of ["", "data:", "data:image/png;base64,", "data:;base64,QUJD", "data:image/png,QUJD", "image/png;base64,QUJD", "DATA:image/png;base64,QUJD"]) {
      expect(splitDataUrl(bad)).toBeNull();
    }
    // A newline inside the data still belongs to the data.
    expect(splitDataUrl(dataUrl("image/png", "QU\nJD"))?.data).toBe("QU\nJD");
  });

  it("splits a 10 MB URL without taking long", () => {
    const start = Date.now();
    const out = splitDataUrl(dataUrl("image/webp", "A".repeat(10_000_000)));
    expect(out?.data.length).toBe(10_000_000);
    expect(Date.now() - start).toBeLessThan(1_000);
  });

  it("counts the bytes of base64 and never answers less than none", () => {
    expect(base64Bytes("QUJD")).toBe(3);
    expect(base64Bytes("QUI=")).toBe(2);
    expect(base64Bytes("QQ==")).toBe(1);
    expect(base64Bytes("")).toBe(0);
    for (const odd of ["=", "==", "===", "A", "AA="]) expect(base64Bytes(odd)).toBeGreaterThanOrEqual(0);
  });

  it("tries the encodings in order and gives up when none fits or the canvas answers nonsense", () => {
    const tried: string[] = [];
    const big = "A".repeat(400_000);
    const out = encodeAvatar((mime) => {
      tried.push(mime);
      return mime === "image/jpeg" ? dataUrl("image/jpeg", "QUJD") : dataUrl(mime, big);
    });
    expect(out).toEqual({ kind: "image", mime: "image/jpeg", data: "QUJD" });
    expect(tried.slice(0, 3)).toEqual(["image/webp", "image/png", "image/webp"]);
    expect(encodeAvatar(() => dataUrl("image/png", big))).toBeNull();
    expect(encodeAvatar(() => "")).toBeNull();
    expect(encodeAvatar(() => "\u0000<script>")).toBeNull();
    // A canvas that cannot write WebP gives PNG instead: that is not the type asked.
    expect(encodeAvatar((mime) => dataUrl(mime === "image/webp" || mime === "image/png" ? "image/png" : "image/gif", "QUJD"))).toEqual({ kind: "image", mime: "image/png", data: "QUJD" });
  });

  it("finds a role's icon by own name only", () => {
    for (const name of ["__proto__", "constructor", "toString", "hasOwnProperty", "x.__proto__", "x.CONSTRUCTOR", "a-toString", ""]) {
      expect(typeof agentIconOf(name)).toBe("string");
      expect(agentRoleOf(name)).toBeNull();
      expect(agentLookOf(name, null).icon).toBe("bot");
    }
    expect(agentIconOf("plugin.Writer")).toBe("pencil");
    expect(agentRoleOf("p.INVESTIGATOR")).toBe("investigator");
  });

  it("resolves an agent's field only from plugins it is given, whatever they are called", () => {
    const mark = { pieces: [] } as unknown as NonNullable<MarkedPlugins[string]>;
    const plugins = Object.assign(Object.create(null) as Record<string, unknown>, { good: mark, nothing: null, plain: {} }) as MarkedPlugins;
    expect(agentLookOf("good.writer", { good: { mark: { colouring: "iris", pieces: [] } } })).toMatchObject({ field: "good", colouring: "iris" });
    for (const name of ["toString.writer", "__proto__.writer", "constructor.writer", ".writer", "writer", "ghost.writer", "a.b.c", "constructor-writer"]) {
      expect(agentLookOf(name, plugins), name).toMatchObject({ field: null, colouring: "neutral", badge: null });
    }
    // A plugin with no mark, or none at all, is a field with no colouring of its own.
    for (const name of ["nothing.writer", "plain.writer", "good.writer"]) expect(agentLookOf(name, plugins), name).toMatchObject({ colouring: "neutral", badge: null });
    expect(agentLookOf("good.writer", null).field).toBeNull();
    expect(agentLookOf("good.writer", undefined).field).toBeNull();
    // A plugin named by JSON, so with an own `__proto__` key, is found like any other.
    const parsed = JSON.parse('{"__proto__": {"mark": {"colouring": "fig", "pieces": []}}}') as MarkedPlugins;
    expect(agentLookOf("__proto__.writer", parsed)).toMatchObject({ field: "__proto__", colouring: "fig" });
  });
});
