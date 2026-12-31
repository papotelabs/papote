// @vitest-environment jsdom
// picture.ts: an HTML page drawn as an SVG picture. The page is parsed inert (`inertPage`), laid out
// in a shadow root and copied out as `div`s and `span`s with their styles written on. jsdom has no
// layout, so a stand-in reads the styles (test/pictureFake.ts); the browser's own is checked in the app.

import { describe, expect, it, vi } from "vitest";
import { htmlPicture, inertPage } from "../frame/picture.ts";
import { MAX_ELEMENTS } from "../frame/limits.ts";
import { draw, fake, parsed, styleAttr, theme, useFakeLayout } from "./pictureFake.ts";

useFakeLayout();

describe("inertPage", () => {
  const page = (html: string) => inertPage(html);

  it("turns a link into one pointing nowhere and keeps a fragment link", () => {
    const doc = page('<a id="x" href="https://example.org/a">l</a><a id="y" href=" #top">f</a><map><area id="z" href="//e/p"></map>');
    expect(doc.getElementById("x")?.getAttribute("href")).toBe("#");
    expect(doc.getElementById("y")?.getAttribute("href")).toBe(" #top");
    expect(doc.getElementById("z")?.getAttribute("href")).toBe("#");
  });

  it("removes every handler, whatever its case, and every attribute that loads", () => {
    const doc = page(
      '<div id="d" onclick="x()" ONMOUSEOVER="y()" background="b" ping="p" data-keep="1">' +
      '<form action="/a"><button formaction="/b">b</button></form><video poster="p" src="v"></video><object data="d"></object></div>',
    );
    const d = doc.getElementById("d");
    expect([...(d?.attributes ?? [])].map((a) => a.name)).toEqual(["id", "data-keep"]);
    expect(doc.querySelector("form")?.hasAttribute("action")).toBe(false);
    expect(doc.querySelector("button")?.hasAttribute("formaction")).toBe(false);
    expect(doc.querySelector("video")?.hasAttribute("poster")).toBe(false);
    expect(doc.querySelector("video")?.hasAttribute("src")).toBe(false);
    expect(doc.querySelector("object")?.hasAttribute("data")).toBe(false);
  });

  it("keeps an SVG's `use` of a fragment and drops one that names an address", () => {
    const doc = page('<svg><use id="a" href="#sym"/><use id="b" href="http://evil.example/x.svg#s"/></svg>');
    expect(doc.getElementById("a")?.getAttribute("href")).toBe("#sym");
    expect(doc.getElementById("b")?.hasAttribute("href")).toBe(false);
  });

  it("gives an image a blank picture to be laid out by, and no source of its own", () => {
    const img = page('<img src="https://e/x.png" srcset="y 2x" alt="a">').querySelector("img");
    expect(img?.getAttribute("src")).toMatch(/^data:image\/svg\+xml,/);
    expect(img?.hasAttribute("srcset")).toBe(false);
    expect(img?.getAttribute("alt")).toBe("a");
  });

  it("empties the elements drawn as named boxes, and keeps them", () => {
    const doc = page("<iframe>fallback</iframe><object><p>no</p></object><video><source></video><canvas>t</canvas><picture><source><img></picture>");
    for (const tag of ["iframe", "object", "video", "canvas", "picture"]) {
      const el = doc.querySelector(tag);
      expect(el, tag).not.toBeNull();
      expect(el?.childNodes.length, tag).toBe(0);
    }
    expect(doc.querySelector("p")).toBeNull();
  });

  it("removes animations and the loading functions of a style attribute", () => {
    const doc = page('<svg><set attributeName="href" to="javascript:x"/><animate/></svg><div id="d" style="background:url(http://e/x) red"></div>');
    expect(doc.querySelector("set, animate")).toBeNull();
    expect(doc.getElementById("d")?.getAttribute("style")).toBe("background:none red");
  });

  it("runs nothing: a script's text stays text in a document that is not shown", () => {
    const doc = page("<script>window.__ran = true</script><p>x</p>");
    expect("__ran" in window).toBe(false);
    expect(doc.querySelector("p")?.textContent).toBe("x");
  });
});

describe("htmlPicture: the page", () => {
  it("answers an SVG of the width and height asked, with the page in one foreignObject", async () => {
    const { doc, root } = await draw("<p>hi</p>");
    const svg = doc.documentElement;
    expect(svg.localName).toBe("svg");
    expect([svg.getAttribute("width"), svg.getAttribute("height"), svg.getAttribute("viewBox")]).toEqual(["400", "100", "0 0 400 100"]);
    const object = doc.querySelector("foreignObject");
    expect([object?.getAttribute("width"), object?.getAttribute("height")]).toEqual(["400", "100"]);
    expect(styleAttr(root)).toBe("box-sizing:border-box;position:relative;overflow:hidden;width:400px;height:100px;margin:0");
  });

  it("grows to the page's own size, at least 40 high", async () => {
    fake.scroll = { width: 650.2, height: 900 };
    const big = await draw("<p>hi</p>");
    expect([big.doc.documentElement.getAttribute("width"), big.doc.documentElement.getAttribute("height")]).toEqual(["651", "900"]);
    fake.scroll = { width: 0, height: 0 };
    const small = await draw("<p>hi</p>", { minHeight: 0 });
    expect(small.doc.documentElement.getAttribute("height")).toBe("40");
  });

  it("copies elements as divs and spans with only the styles that differ from what they would get anyway", async () => {
    const { body } = await draw('<div style="color:red;margin-top:4px"><p>Hello <b style="font-weight:700">world</b></p></div>');
    const div = body.firstElementChild;
    expect(div?.localName).toBe("div");
    expect(styleAttr(div)).toBe("color:red;margin-top:4px;box-sizing:border-box");
    const p = div?.firstElementChild;
    expect(styleAttr(p)).toBe("box-sizing:border-box");
    expect(p?.firstChild?.textContent).toBe("Hello ");
    const b = p?.lastElementChild;
    expect(b?.localName).toBe("span");
    expect(styleAttr(b)).toBe("font-weight:700;box-sizing:border-box");
    expect(b?.textContent).toBe("world");
  });

  it("copies text, drops comments, and draws a line break as one", async () => {
    const { body } = await draw("<!-- gone -->a<br>b");
    expect(body.textContent).toBe("ab");
    expect(body.querySelector("br")).not.toBeNull();
    expect(body.innerHTML).not.toContain("gone");
  });

  it("leaves out what is not displayed, and elements that load or stand for the head", async () => {
    const { body, text } = await draw(
      '<head><title>T</title><meta charset="utf-8"><link rel="stylesheet" href="x.css"><base href="/"></head>' +
      '<p style="display:none">hidden</p><p>kept</p><template><p>t</p></template><noscript>n</noscript>' +
      "<datalist><option>d</option></datalist><table><colgroup><col></colgroup></table><style>p{color:red}</style><script>1</script>",
    );
    expect(body.textContent).toBe("kept");
    expect(text).not.toMatch(/>hidden<|<title|<meta|<link|<base|<template|<script|<style|<col/i);
  });

  it("leaves out an element of another namespace, such as MathML", async () => {
    const { body } = await draw("<p>a</p><math><mi>x</mi></math>");
    expect(body.textContent).toBe("a");
    expect(body.querySelector("mi")).toBeNull();
  });

  it("draws a fixed box as absolute and a sticky one as relative", async () => {
    const { body } = await draw('<div style="position:fixed"></div><div style="position:sticky"></div><div style="position:relative"></div>');
    expect([...body.children].map((el) => /position:(\w+)/.exec(styleAttr(el))?.[1])).toEqual(["absolute", "relative", "relative"]);
  });

  it("writes the page's root and body styles on the picture's root and body", async () => {
    const { root, body } = await draw('<html style="color:blue"><body id="b" class="page" style="margin-top:5px"><p>x</p></body></html>');
    expect(styleAttr(root).startsWith("color:blue;")).toBe(true);
    expect(styleAttr(body)).toBe("margin-top:5px;box-sizing:border-box");
  });

  it("reads the page's style sheets without drawing the style element", async () => {
    const { text, body } = await draw("<style>@import url(http://e/x.css); @media (max-width: 300px) { p { color: red } } p { color: blue }</style><p>x</p>");
    expect(body.textContent).toBe("x");
    expect(text).not.toContain("<style");
  });

  it("draws nothing inside a root that is not displayed", async () => {
    const text = await htmlPicture('<html style="display:none"><body>x</body></html>', { width: 400, minHeight: 100, theme });
    const root = parsed(text).querySelector("foreignObject > div");
    expect(root?.childNodes.length).toBe(0);
    expect(styleAttr(root)).toBe(";position:relative;overflow:hidden;width:400px;height:100px;margin:0");
  });

  it("cuts a page of more than MAX_ELEMENTS elements, and says so", async () => {
    const { text, body } = await draw("<span></span>".repeat(MAX_ELEMENTS + 100));
    expect(body.querySelectorAll("span").length).toBeLessThan(MAX_ELEMENTS);
    expect(text).toContain(`Cut: more than ${MAX_ELEMENTS} elements.`);
    expect(text).toContain(`fill="${theme.danger}"`);
  }, 60_000);

  it("does not say it cut a page that fits", async () => {
    expect((await draw("<span></span>".repeat(50))).text).not.toContain("Cut:");
  });
});

describe("htmlPicture: scratch nodes and images", () => {
  it("leaves nothing in the document after a drawing", async () => {
    await draw("<p>x</p>");
    expect(document.body.childNodes.length).toBe(0);
  });

  it("leaves nothing in the document when the layout throws, and rejects with the error", async () => {
    fake.throwOn = "boom";
    await expect(draw('<p id="boom">x</p>')).rejects.toThrow("layout failed");
    expect(document.body.childNodes.length).toBe(0);
  });

  it("does not wait for a page with no image", async () => {
    vi.useFakeTimers();
    const decode = vi.fn(() => Promise.resolve());
    fake.decode = decode;
    await draw("<p>x</p>");
    expect(decode).not.toHaveBeenCalled();
    expect(vi.getTimerCount()).toBe(0);
  });

  it("goes on when an image fails to decode", async () => {
    fake.decode = () => Promise.reject(new Error("bad image"));
    const { body } = await draw('<img alt="a"><p>x</p>');
    expect(body.textContent).toContain("Image: a");
  });

  it("waits for the images to decode before measuring", async () => {
    const order: string[] = [];
    fake.decode = () => new Promise((done) => { setTimeout(() => { order.push("decoded"); done(); }, 0); });
    const text = await htmlPicture("<img><img>", { width: 400, minHeight: 100, theme }).then((t) => { order.push("drawn"); return t; });
    expect(order).toEqual(["decoded", "decoded", "drawn"]);
    expect(text).toContain("<svg");
  });

  it("stops waiting for an image after 1.5 seconds", async () => {
    vi.useFakeTimers();
    fake.decode = () => new Promise(() => undefined);
    let done = false;
    const drawn = htmlPicture('<img alt="slow">', { width: 400, minHeight: 100, theme }).then((t) => { done = true; return t; });
    await vi.advanceTimersByTimeAsync(1499);
    expect(done).toBe(false);
    await vi.advanceTimersByTimeAsync(1);
    expect(await drawn).toContain("Image: slow");
  });
});
