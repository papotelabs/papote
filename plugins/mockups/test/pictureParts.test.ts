// @vitest-environment jsdom
// picture.ts: what is not copied as itself. Frames, media and images become named boxes; form
// controls, checkboxes, ranges and colours become look-alikes; `::before` and `::after` with text
// become spans; an inline SVG is cloned with its paint written on. The layout is a stand-in (test/pictureFake.ts).

import { describe, expect, it } from "vitest";
import { MAX_ELEMENTS } from "../frame/limits.ts";
import { draw, fake, styleAttr, theme, useFakeLayout } from "./pictureFake.ts";

useFakeLayout();

describe("stand-ins", () => {
  it("draws a frame as a named box of its size, dashed, in the theme's tones", async () => {
    const { body } = await draw('<iframe data-w="300" data-h="150"></iframe>');
    const box = body.firstElementChild;
    expect(box?.textContent).toBe("Embedded page");
    const style = styleAttr(box);
    expect(style).toContain("width:300px");
    expect(style).toContain("height:150px");
    expect(style).toContain(`background-color:${theme.surface2}`);
    expect(style).toContain(`border-top:1px dashed ${theme.border}`);
    expect(style).toContain(`color:${theme.muted}`);
    expect(style).toContain("display:inline-flex");
    expect(box?.localName).toBe("span");
  });

  it("names each kind: object, embed, video, audio, canvas, picture", async () => {
    const { body } = await draw("<object></object><embed><video></video><audio></audio><canvas></canvas><picture></picture>");
    expect([...body.children].map((el) => el.textContent)).toEqual(["Embedded object", "Embedded object", "Video", "Audio", "Canvas", "Image"]);
  });

  it("gives a box with no size of its own 160 by 100, and a block one a div", async () => {
    const { body } = await draw('<video style="display:block"></video>');
    const box = body.firstElementChild;
    expect(box?.localName).toBe("div");
    expect(styleAttr(box)).toContain("width:160px");
    expect(styleAttr(box)).toContain("height:100px");
    expect(styleAttr(box)).toContain("display:flex");
  });

  it("draws an image as a box named by its alt text, or just Image", async () => {
    const { body } = await draw('<img alt="Logo" data-w="50" data-h="20"><img alt=""><img>');
    expect([...body.children].map((el) => el.textContent)).toEqual(["Image: Logo", "Image", "Image"]);
    expect(styleAttr(body.firstElementChild)).toContain("width:50px");
  });
});

describe("check marks, ranges and colours", () => {
  it("draws a checked checkbox with a check, in the accent", async () => {
    const { body } = await draw('<input type="checkbox" checked data-w="40" data-h="40">');
    const outer = body.firstElementChild;
    expect(outer?.localName).toBe("span");
    expect(styleAttr(outer)).toContain("width:40px");
    expect(styleAttr(outer)).toContain("background-color:transparent");
    const mark = outer?.firstElementChild;
    expect(mark?.textContent).toBe("✓");
    expect(styleAttr(mark)).toContain(`background-color:${theme.accent}`);
    expect(styleAttr(mark)).toContain("border-radius:3px");
    expect(styleAttr(mark)).toContain("width:20px");
  });

  it("draws an unchecked checkbox empty and muted, 13 pixels when it has no box", async () => {
    const { body } = await draw('<input type="checkbox">');
    const mark = body.firstElementChild?.firstElementChild;
    expect(mark?.textContent).toBe("");
    expect(styleAttr(mark)).toContain(`border-top:1px solid ${theme.muted}`);
    expect(styleAttr(mark)).toContain(`background-color:${theme.surface}`);
    expect(styleAttr(mark)).toContain("width:13px");
    expect(styleAttr(body.firstElementChild)).toContain("width:12px");
  });

  it("draws a radio round, with a dot when checked", async () => {
    const { body } = await draw('<input type="radio" checked><input type="radio">');
    const [on, off] = [...body.children].map((el) => el.firstElementChild);
    expect(on?.textContent).toBe("●");
    expect(off?.textContent).toBe("");
    expect(styleAttr(on)).toContain("border-radius:50%");
    expect(styleAttr(on)).toContain(`color:${theme.accent}`);
    expect(styleAttr(on)).toContain(`background-color:${theme.surface}`);
  });

  it("draws a range as a bar filled up to its value", async () => {
    const { body } = await draw('<input type="range" min="0" max="100" value="25" data-w="100" data-h="10">');
    const style = styleAttr(body.firstElementChild);
    expect(style).toContain(`background-image:linear-gradient(to right, ${theme.accent} 0 25%, ${theme.border} 25% 100%)`);
    expect(style).toContain("background-size:100% 4px");
    expect(style).toContain("width:100px");
    expect(body.firstElementChild?.childNodes.length).toBe(0);
  });

  it("fills a range with no usable bounds up to the middle", async () => {
    const { body } = await draw('<input type="range" min="5" max="5">');
    expect(styleAttr(body.firstElementChild)).toContain("0 50%");
  });

  it("draws a colour input as a swatch of its value", async () => {
    const { body } = await draw('<input type="color" value="#ff0000">');
    const style = styleAttr(body.firstElementChild);
    expect(style).toContain("background-color:#ff0000");
    expect(style).toContain("border-radius:3px");
    expect(style).toContain(`border-top:1px solid ${theme.border}`);
  });

  it("leaves out a hidden input", async () => {
    const { body } = await draw('<div><input type="hidden" value="x"></div>');
    expect(body.firstElementChild?.childNodes.length).toBe(0);
  });
});

describe("form controls", () => {
  it("shows an input's value, in a box that centres it and keeps its spaces", async () => {
    const { body } = await draw('<input value="abc">');
    const control = body.firstElementChild;
    expect(control?.textContent).toBe("abc");
    const style = styleAttr(control);
    for (const part of ["display:inline-flex", "align-items:center", "justify-content:flex-start", "overflow:hidden", "white-space:pre"]) expect(style).toContain(part);
    expect(control?.firstElementChild?.getAttribute("style")).toBeNull();
  });

  it("shows a placeholder in the placeholder's colour, or the muted tone", async () => {
    fake.pseudos["p1::placeholder"] = { color: "rgb(1, 2, 3)" };
    const { body } = await draw('<input id="p1" placeholder="Name"><input placeholder="Mail">');
    const [named, mail] = [...body.children];
    expect(named?.textContent).toBe("Name");
    expect(styleAttr(named?.firstElementChild)).toBe("color:rgb(1, 2, 3)");
    expect(styleAttr(mail?.firstElementChild)).toBe(`color:${theme.muted}`);
  });

  it("shows a password as bullets, no more than 40", async () => {
    const { body } = await draw(`<input type="password" value="secret"><input type="password" value="${"x".repeat(60)}">`);
    const [short, long] = [...body.children];
    expect(short?.textContent).toBe("••••••");
    expect(long?.textContent).toBe("•".repeat(40));
  });

  it("labels buttons: their value, else Submit or Reset", async () => {
    const { body } = await draw('<input type="submit"><input type="reset"><input type="button" value="Go"><input type="submit" value="Send">');
    expect([...body.children].map((el) => el.textContent)).toEqual(["Submit", "Reset", "Go", "Send"]);
    expect(styleAttr(body.firstElementChild)).toContain("justify-content:center");
  });

  it("shows a file input as the browser does", async () => {
    const { body } = await draw('<input type="file">');
    expect(body.firstElementChild?.textContent).toBe("Choose file   No file chosen");
  });

  it("shows a textarea's text from the top, or its placeholder", async () => {
    const { body } = await draw('<textarea>Line one</textarea><textarea placeholder="Say"></textarea>');
    const [filled, empty] = [...body.children];
    expect(filled?.textContent).toBe("Line one");
    expect(styleAttr(filled)).toContain("align-items:flex-start");
    expect(empty?.textContent).toBe("Say");
    expect(empty?.firstElementChild?.getAttribute("style")).toContain("color:");
  });

  it("shows a select's chosen option with a caret, and nothing for a select with none", async () => {
    const { body } = await draw("<select><option>One</option><option selected>Two</option></select><select></select>");
    const [chosen, none] = [...body.children];
    expect(chosen?.children[0]?.textContent).toBe("Two");
    expect(chosen?.children[1]?.textContent).toBe("▾");
    expect(styleAttr(chosen?.children[1])).toContain("margin-left:auto");
    expect(none?.children[0]?.textContent).toBe("");
  });

  it("lists the options of a multiple select, the chosen ones highlighted", async () => {
    const { body } = await draw('<select multiple><option>A</option><option selected>B</option></select><select size="2"><option>C</option><option>D</option></select>');
    const [multiple, sized] = [...body.children];
    expect([...(multiple?.children ?? [])].map((el) => el.textContent)).toEqual(["A", "B"]);
    expect(multiple?.children[0]?.getAttribute("style")).toBeNull();
    expect(styleAttr(multiple?.children[1])).toBe(`background-color:${theme.accentSoft}`);
    expect(styleAttr(multiple)).toContain("flex-direction:column;align-items:stretch");
    expect(sized?.children.length).toBe(2);
    expect(multiple?.querySelector("span")).toBeNull();
  });

  it("lists no more than 50 options", async () => {
    const options = Array.from({ length: 60 }, (_, i) => `<option>${i}</option>`).join("");
    const { body } = await draw(`<select multiple>${options}</select>`);
    expect(body.firstElementChild?.children.length).toBe(50);
  });

  it("copies a button's content as itself, centred, and a block control as a flex div", async () => {
    const { body } = await draw('<button>Save <i>now</i></button><input type="submit" style="display:block" value="Go">');
    const [button, block] = [...body.children];
    expect(button?.localName).toBe("span");
    expect(button?.textContent).toBe("Save now");
    expect(button?.querySelector("span")?.textContent).toBe("now");
    expect(styleAttr(button)).toContain("justify-content:center");
    expect(block?.localName).toBe("div");
    expect(styleAttr(block)).toContain("display:flex");
  });

  it("keeps a control's own flex display", async () => {
    const { body } = await draw('<input value="a" style="display:flex">');
    const style = styleAttr(body.firstElementChild);
    expect(style).toContain("display:flex");
    expect(style).not.toContain("align-items");
    expect(style).toContain("overflow:hidden");
  });
});

describe("::before and ::after", () => {
  it("writes their text as spans, first and last in the element", async () => {
    fake.pseudos["q::before"] = { content: '"→ "' };
    fake.pseudos["q::after"] = { content: '"\\2192 end"', display: "block" };
    const { body } = await draw('<p id="q">mid</p>');
    const p = body.firstElementChild;
    expect(p?.firstElementChild?.localName).toBe("span");
    expect(p?.firstElementChild?.textContent).toBe("→ ");
    expect(p?.lastElementChild?.localName).toBe("div");
    expect(p?.lastElementChild?.textContent).toBe("→end");
    expect(p?.textContent).toBe("→ mid→end");
  });

  it("reads escaped quotes and a hex escape's closing space", async () => {
    fake.pseudos["q::before"] = { content: '"say \\"hi\\"\\41 b"' };
    const { body } = await draw('<p id="q">x</p>');
    expect(body.firstElementChild?.firstElementChild?.textContent).toBe('say "hi"Ab');
  });

  it.each([["none"], ["normal"], [""], ["counter(n)"], ["attr(title)"], ['"unclosed']])("draws nothing for content %j", async (content) => {
    fake.pseudos["q::before"] = { content };
    const { body } = await draw('<p id="q">x</p>');
    expect(body.firstElementChild?.children.length).toBe(0);
  });

  it("draws nothing for one that is not displayed", async () => {
    fake.pseudos["q::after"] = { content: '"x"', display: "none" };
    const { body } = await draw('<p id="q">y</p>');
    expect(body.firstElementChild?.textContent).toBe("y");
  });
});

describe("an inline SVG", () => {
  const icon =
    '<svg id="s" class="icon" width="20" height="20" data-w="20" data-h="20"><circle class="c" fill="red" stroke="blue" stroke-width="2" r="5"/>' +
    '<g><rect fill="url(#x)" opacity="0.5"/></g></svg>';

  it("is kept as SVG with its paint on each shape and its classes gone", async () => {
    const { body } = await draw(icon);
    const svg = body.firstElementChild;
    expect(svg?.localName).toBe("svg");
    expect(svg?.hasAttribute("class")).toBe(false);
    expect([svg?.getAttribute("width"), svg?.getAttribute("height")]).toEqual(["20", "20"]);
    expect(styleAttr(svg).startsWith("box-sizing:border-box;")).toBe(true);
    const circle = svg?.querySelector("circle");
    expect(styleAttr(circle)).toBe("fill:red;stroke:blue;stroke-width:2");
    expect(circle?.hasAttribute("class")).toBe(false);
  });

  it("leaves out a paint that would load something", async () => {
    const { body } = await draw(icon);
    expect(styleAttr(body.querySelector("rect"))).toBe("opacity:0.5");
  });

  it("is a named box once its shapes pass the cap", async () => {
    const { body, text } = await draw(`<svg data-w="30" data-h="30">${"<rect/>".repeat(MAX_ELEMENTS + 1)}</svg>`);
    expect(body.firstElementChild?.textContent).toBe("Picture");
    expect(body.querySelector("rect")).toBeNull();
    expect(text).toContain("Cut: more than");
  }, 30_000);
});
