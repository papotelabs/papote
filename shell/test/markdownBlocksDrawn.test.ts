// @vitest-environment jsdom
// A Markdown table, a task list and a chip among words, as drawn (ui/lib/MarkdownTree.tsx): their
// elements, names and attributes. How they look is checked in the app, not here.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";
import { documentMarkdown, messageMarkdown, type MdBlock } from "../src/state/markdown";
import { DOC_LOOK } from "../src/ui/lib/markdownLook";
import { MdBlocks, type MdDraw } from "../src/ui/lib/MarkdownTree";

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

function draw(blocks: MdBlock[], more: Partial<MdDraw> = {}): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(MdBlocks, { blocks, draw: { look: DOC_LOOK, image: () => null, local: () => undefined, ...more } }), host);
  return host;
}

const least = (cells: Iterable<Element>) => [...cells].map((cell) => (cell as HTMLElement).style.getPropertyValue("min-inline-size"));

describe("a table", () => {
  const TABLE = "| Key | What it does |\n|---|---|\n| a | Opens the page the person asked for, in place |\n| b | |\n";

  it("scrolls in a box of its own, reached by the keyboard and named", () => {
    const host = draw(messageMarkdown(TABLE));
    const wrap = host.querySelector("table")?.parentElement;
    expect(wrap?.getAttribute("tabindex")).toBe("0");
    expect(wrap?.getAttribute("role")).toBe("region");
    expect(wrap?.getAttribute("aria-label")).toBe("Table");
    // The shades stand over the box, outside what scrolls, and are no part of the text.
    const shades = [...(wrap?.parentElement?.children ?? [])].filter((el) => el !== wrap);
    expect(shades.map((shade) => [shade.getAttribute("aria-hidden"), shade.hasAttribute("data-not-text")])).toEqual([["true", true], ["true", true]]);
  });

  it("gives each column the least width of its longest cell, on the row that sizes it", () => {
    const host = draw(messageMarkdown(TABLE));
    // "Key" is 3 characters, the long cell is cut at the most a column asks; 2 more for the padding.
    expect(least(host.querySelectorAll("th"))).toEqual(["5ch", "26ch"]);
    expect(least(host.querySelectorAll("td"))).toEqual(["", "", "", ""]);
  });

  it("sizes the columns on the first row of a table with no header", () => {
    const host = draw(documentMarkdown("<table><tr><td>left side</td><td></td></tr><tr><td>x</td><td>y</td></tr></table>"));
    expect(host.querySelector("thead")).toBeNull();
    expect(least(host.querySelectorAll("td"))).toEqual(["11ch", "3ch", "", ""]);
  });

  it("says which of its ends hide more of it, as it scrolls", () => {
    const host = draw(messageMarkdown(TABLE));
    const wrap = host.querySelector("table")?.parentElement;
    const box = wrap?.parentElement;
    if (!wrap || !box) throw new Error("no table box");
    expect(box.hasAttribute("data-more-start")).toBe(false);
    expect(box.hasAttribute("data-more-end")).toBe(false);
    const at = (scrollLeft: number) => {
      for (const [name, value] of Object.entries({ scrollWidth: 600, clientWidth: 200, scrollLeft })) Object.defineProperty(wrap, name, { value, configurable: true });
      wrap.dispatchEvent(new Event("scroll"));
      return [box.hasAttribute("data-more-start"), box.hasAttribute("data-more-end")];
    };
    expect(at(0)).toEqual([false, true]);
    expect(at(150)).toEqual([true, true]);
    expect(at(400)).toEqual([true, false]);
  });
});

describe("a task list", () => {
  it("draws each task as a list item, its mark named and before its text, nested ones too", () => {
    const host = draw(messageMarkdown("- [x] done\n- [ ] open\n  - [ ] inside\n- plain\n"));
    const tasks = [...host.querySelectorAll<HTMLElement>("li[data-checked]")];
    expect(tasks.map((li) => li.dataset.checked)).toEqual(["true", "false", "false"]);
    for (const li of tasks) {
      expect([...li.children].map((el) => el.tagName)).toEqual(["SPAN", "DIV"]);
      expect(li.firstElementChild?.getAttribute("role")).toBe("img");
    }
    expect(tasks.map((li) => li.firstElementChild?.getAttribute("aria-label"))).toEqual(["Done", "Not done", "Not done"]);
    expect(host.querySelectorAll("li:not([data-checked])")).toHaveLength(1);
  });
});

describe("a chip among a document's words", () => {
  const chip = (href: string, label: string | null) => Object.assign(document.createElement("a"), { textContent: label ?? href, className: "link-chip" });

  it("is drawn in one run with the punctuation written against it", () => {
    const host = draw(documentMarkdown("See ([[wiki:Plan]]), then [the notes](file:notes.md) and **[[wiki:Scope]].**", 0, true), { wiki: chip });
    const runs = [...host.querySelectorAll<HTMLElement>("[data-chip-glued]")];
    expect(runs.map((run) => run.textContent)).toEqual(["(wiki:Plan),", "wiki:Scope."]);
    expect(runs.map((run) => run.style.getPropertyValue("--chip-glue"))).toEqual(["3ch", "1ch"]);
    // A chip between spaces stands alone, and the text reads as written.
    expect(host.querySelectorAll(".link-chip")).toHaveLength(3);
    expect(host.querySelector("p")?.textContent).toBe("See (wiki:Plan), then the notes and wiki:Scope.");
  });
});
