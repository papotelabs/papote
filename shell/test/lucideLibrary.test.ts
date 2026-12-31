// @vitest-environment jsdom
// The whole Lucide library (ui/lib/lucide): its chunk read into names and drawings, older names
// drawn as their current ones, a load made once, a failed one retried only after RETRY_MS; and
// LucideIcon drawing a name the shell does not hold once the chunk is in, the placeholder when it
// failed, the shell's own drawings at once.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { COMMON_ICONS, ICON_CATALOGUE } from "@papote/plugin";
import { LucideIcon, iconFor } from "../src/ui/lib/Icon";
import { Pending, Placeholder, drawingFor, nodesDrawing } from "../src/ui/lib/lucide/draw";
import { RETRY_MS, lucideDrawings, lucideTags, parseLibrary, parseTags } from "../src/ui/lib/lucide/library";

const FAKE = JSON.stringify({
  version: "0.0.1",
  icons: { "zodiac-virgo": ["M1 1", ["circle", { cx: "12", cy: "12", r: "3", onclick: "x" }], ["script", {}]], house: ["M2 2"] },
  aliases: { "old-virgo": "zodiac-virgo", "to-nothing": "gone" },
});

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  vi.useRealTimers();
  lucideDrawings.reset();
  lucideTags.reset();
});

function mount(name: string): SVGElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(LucideIcon, { name }), host);
  const svg = host.querySelector("svg");
  if (!svg) throw new Error("no svg");
  return svg;
}
const shapes = (svg: Element) => [...svg.children].map((c) => c.tagName);

describe("the library's chunk", () => {
  it("offers the common icons first, then the rest; an older name draws its current one", () => {
    const lib = parseLibrary(FAKE);
    expect(lib.version).toBe("0.0.1");
    expect(lib.names).toEqual(["house", "zodiac-virgo"]);
    expect(lib.drawing("old-virgo")).toBe(lib.drawing("zodiac-virgo"));
    for (const name of ["to-nothing", "toString", "constructor", "__proto__"]) expect(lib.drawing(name), name).toBeUndefined();
  });

  it("reads a file of another shape as an empty library, and tags by own key", () => {
    expect(parseLibrary("[1]").names).toEqual([]);
    expect(parseLibrary(JSON.stringify({ icons: { a: "x" }, aliases: { b: 3 } })).drawing("a")).toBeUndefined();
    const tags = parseTags(JSON.stringify({ tags: { house: "home,dwelling", bad: 3 } }));
    expect([...tags]).toEqual([["house", "home,dwelling"]]);
  });

  it("is the SDK's catalogue, and draws each of its names and Lucide's older ones", async () => {
    const lib = await lucideDrawings.load();
    if (!lib) throw new Error("the chunk did not load");
    expect(lib.names).toEqual([...ICON_CATALOGUE]);
    expect(lib.names.slice(0, COMMON_ICONS.length)).toEqual([...COMMON_ICONS]);
    for (const name of ICON_CATALOGUE) expect(lib.drawing(name), name).toBeDefined();
    for (const name of ["home", "file-json", "triangle-alert"]) expect(lib.drawing(name), name).toBeDefined();
    const tags = await lucideTags.load();
    expect(tags?.get("house")).toContain("home");
  });
});

describe("a load", () => {
  it("is made once, however many ask", async () => {
    const fetch = vi.fn(() => Promise.resolve(FAKE));
    lucideDrawings.reset(fetch);
    const [a, b] = await Promise.all([lucideDrawings.load(), lucideDrawings.load()]);
    expect(a).toBe(b);
    expect(await lucideDrawings.load()).toBe(a);
    expect(fetch).toHaveBeenCalledTimes(1);
  });

  it("that fails is not tried again before RETRY_MS, then is", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    const fetch = vi.fn<() => Promise<string>>().mockRejectedValueOnce(new Error("offline")).mockResolvedValueOnce("not json").mockResolvedValue(FAKE);
    lucideDrawings.reset(fetch);
    expect(await lucideDrawings.load()).toBeNull();
    expect(lucideDrawings.failed()).toBe(true);
    expect(await lucideDrawings.load()).toBeNull();
    expect(fetch).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(RETRY_MS);
    // A text that does not parse fails too.
    expect(await lucideDrawings.load()).toBeNull();
    vi.advanceTimersByTime(RETRY_MS);
    expect((await lucideDrawings.load())?.version).toBe("0.0.1");
    expect(lucideDrawings.failed()).toBe(false);
    expect(fetch).toHaveBeenCalledTimes(3);
  });

  it("still on its way when the chunk is reset changes nothing", async () => {
    let answer: (text: string) => void = () => undefined;
    lucideDrawings.reset(() => new Promise<string>((resolve) => { answer = resolve; }));
    const late = lucideDrawings.load();
    lucideDrawings.reset(() => Promise.resolve(FAKE));
    answer(FAKE);
    expect(await late).toBeNull();
    expect(lucideDrawings.value()).toBeNull();
  });
});

describe("LucideIcon", () => {
  it("draws the shell's own icons at once, without the chunk", () => {
    const fetch = vi.fn(() => Promise.resolve(FAKE));
    lucideDrawings.reset(fetch);
    const svg = mount("house");
    expect(shapes(svg)).toEqual(["path", "path"]);
    expect(drawingFor("house", (n) => (n === "house" ? iconFor("house") : undefined))).toBe(iconFor("house"));
    expect(fetch).not.toHaveBeenCalled();
  });

  it("draws any other Lucide name once its chunk is in, its shapes only", async () => {
    lucideDrawings.reset(() => Promise.resolve(FAKE));
    const svg = mount("old-virgo");
    expect(shapes(svg)).toEqual([]);
    await vi.waitFor(() => { expect(shapes(svg)).toEqual(["path", "circle"]); });
    expect(svg.querySelector("circle")?.getAttribute("onclick")).toBeNull();
    expect(svg.querySelector("path")?.getAttribute("d")).toBe("M1 1");
    expect(svg.querySelector("circle")?.namespaceURI).toBe("http://www.w3.org/2000/svg");
  });

  it("draws the placeholder for a name no one holds, a malformed one, or when the chunk failed", async () => {
    lucideDrawings.reset(() => Promise.resolve(FAKE));
    await lucideDrawings.load();
    const none = () => undefined;
    for (const name of ["no-such-icon", "toString", "Bad Name", "a".repeat(65), "", null]) expect(drawingFor(name, none), String(name)).toBe(Placeholder);
    lucideDrawings.reset(() => Promise.reject(new Error("offline")));
    expect(drawingFor("zodiac-virgo", none)).toBe(Pending);
    const svg = mount("zodiac-virgo");
    await vi.waitFor(() => { expect(shapes(svg)).toEqual(["rect", "path"]); });
  });

  it("keeps one drawing per name, so a redraw keeps it", async () => {
    lucideDrawings.reset(() => Promise.resolve(FAKE));
    await lucideDrawings.load();
    const none = () => undefined;
    expect(drawingFor("zodiac-virgo", none)).toBe(drawingFor("zodiac-virgo", none));
    expect(nodesDrawing([])()).toEqual([]);
  });
});
