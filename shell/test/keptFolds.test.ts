// @vitest-environment jsdom
// Folds kept under `keep` (useKept.ts): a Markdown document's `<details>` by their place in it
// (markdownKept.ts), a findings list's folded groups, and, by the splitter's rule (keptProp.ts), a
// disclosure's fold and a callout's details: the owner's value is where they start, the person's
// wins when drawn again, a later value of the owner wins again. With no name nothing is kept.

import { createComponent, createSignal, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { documentMarkdown } from "../src/state/markdown";
import { Findings } from "../src/ui/lib/data/DataDisplay";
import { Callout, Disclosure } from "../src/ui/lib/feedback/Feedback";
import { Markdown } from "../src/ui/lib/Markdown";
import { keptPlaces, readOpen } from "../src/ui/lib/markdownKept";
import { keptKeys } from "./keptLayout";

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

/** Opens or closes `el` as the person does: the attribute, then its `toggle`. */
function toggle(el: HTMLDetailsElement, open: boolean): void {
  el.open = open;
  el.dispatchEvent(new Event("toggle"));
}

describe("the places of a document", () => {
  it("number its folds and its fenced blocks with a language, in document order, nested ones too", () => {
    const blocks = documentMarkdown("<details><summary>A</summary>\n\n```mermaid\nx\n```\n\n</details>\n\n> ```\n> plain\n> ```\n\n- ```salt\n  y\n  ```\n\n<details><summary>B</summary>\n\nb\n\n</details>");
    const places = keptPlaces(blocks);
    const found: string[] = [];
    const walk = (list: typeof blocks) => {
      for (const b of list) {
        const at = places.get(b);
        if (at !== undefined) found.push(at);
        if ("children" in b && Array.isArray(b.children) && b.t !== "p" && b.t !== "heading") walk(b.children);
        if (b.t === "list") for (const item of b.items) walk(item.blocks);
      }
    };
    walk(blocks);
    expect(found).toEqual(["fold0.", "pre0.", "pre1.", "fold1."]);
    expect([readOpen(true), readOpen(false), readOpen("yes")]).toEqual([true, false, undefined]);
  });
});

describe("a document's folds", () => {
  const text = "# Notes\n\n<details><summary>More</summary>\n\nHidden.\n\n</details>\n\n<details open><summary>Open</summary>\n\nShown.\n\n</details>";
  const details = async (host: HTMLElement) => {
    await vi.waitFor(() => { expect(host.querySelectorAll("details")).toHaveLength(2); });
    return [...host.querySelectorAll("details")];
  };

  it("are kept by their place and win over the document's own `open` when drawn again", async () => {
    let [first, second] = await details(draw(() => createComponent(Markdown, { text, keep: "notes" })));
    if (!first || !second) throw new Error("no folds");
    toggle(first, true);
    toggle(second, false);
    expect(keptKeys()).toEqual(["papote.ui.element:notes#fold0.open", "papote.ui.element:notes#fold1.open"]);
    [first, second] = await details(draw(() => createComponent(Markdown, { text, keep: "notes" })));
    expect([first?.open, second?.open]).toEqual([true, false]);
    // Back to what the document says: nothing is kept.
    if (first) toggle(first, false);
    expect(keptKeys()).toEqual(["papote.ui.element:notes#fold1.open"]);
  });

  it("are not kept with no name", async () => {
    const [first] = await details(draw(() => createComponent(Markdown, { text })));
    if (first) toggle(first, true);
    expect(first?.open).toBe(true);
    expect(keptKeys()).toEqual([]);
    const [again] = await details(draw(() => createComponent(Markdown, { text })));
    expect(again?.open).toBe(false);
  });
});

describe("a findings list", () => {
  const groups = [
    { key: "a.ts", label: "a.ts", items: [{ key: "1", severity: "error" as const, message: "Bad" }] },
    { key: "b.ts", label: "b.ts", items: [{ key: "2", severity: "warning" as const, message: "Odd" }] },
  ];
  const list = (keep?: string) => draw(() => createComponent(Findings, { label: "Problems", groups, keep, onOpen: () => undefined }));
  const group = (host: HTMLElement, key: string) => host.querySelector<HTMLDetailsElement>(`details[data-group="${key}"]`);

  it("keeps the groups the person folded, by key, and opens them again", () => {
    let host = list("problems");
    const a = group(host, "a.ts");
    if (!a) throw new Error("no group");
    toggle(a, false);
    expect(keptKeys()).toEqual(["papote.ui.element:problems#folded"]);
    host = list("problems");
    expect([group(host, "a.ts")?.open, group(host, "b.ts")?.open]).toEqual([false, true]);
    const again = group(host, "a.ts");
    if (again) toggle(again, true);
    expect(keptKeys()).toEqual([]);
  });

  it("keeps nothing with no name, and a fold lasts while it is drawn", () => {
    const host = list();
    const a = group(host, "a.ts");
    if (a) toggle(a, false);
    expect(group(host, "a.ts")?.open).toBe(false);
    expect(keptKeys()).toEqual([]);
    expect(group(list(), "a.ts")?.open).toBe(true);
  });
});

describe("a disclosure and a callout's details", () => {
  const head = (host: HTMLElement) => host.querySelector<HTMLButtonElement>("button[aria-expanded]");

  it("keep what the person set over the owner's value, until the owner sets another", () => {
    const [open, setOpen] = createSignal(false);
    const onToggle = vi.fn((next: boolean) => { setOpen(next); });
    const disclosure = () => draw(() => createComponent(Disclosure, { label: "More", get open() { return open(); }, keep: "more", onToggle, children: "Body" }));
    head(disclosure())?.click();
    expect(onToggle).toHaveBeenCalledWith(true);
    // Drawn again, the owner forgot (its `open` is false again): the person's fold wins.
    dispose?.();
    setOpen(false);
    let host = disclosure();
    expect(head(host)?.getAttribute("aria-expanded")).toBe("true");
    // The owner sets another value itself: it wins and replaces the kept one.
    setOpen(true);
    setOpen(false);
    expect(head(host)?.getAttribute("aria-expanded")).toBe("false");
    expect(keptKeys()).toEqual([]);
    host = disclosure();
    expect(head(host)?.getAttribute("aria-expanded")).toBe("false");
  });

  it("draw the owner's value alone with no name", () => {
    const onToggle = vi.fn();
    const host = draw(() => createComponent(Disclosure, { label: "More", open: false, onToggle, children: "Body" }));
    head(host)?.click();
    expect(onToggle).toHaveBeenCalledWith(true);
    expect(head(host)?.getAttribute("aria-expanded")).toBe("false");
    expect(keptKeys()).toEqual([]);
  });

  it("keep a callout's details shown", () => {
    const callout = () => draw(() => createComponent(Callout, { title: "Failed", details: "trace", detailsOpen: false, keep: "why", children: "It failed." }));
    head(callout())?.click();
    const host = callout();
    expect(head(host)?.getAttribute("aria-expanded")).toBe("true");
    expect(host.querySelector("pre")?.textContent).toBe("trace");
    expect(keptKeys()).toEqual(["papote.ui.element:why#details"]);
  });
});
