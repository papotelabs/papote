// @vitest-environment jsdom
// A Markdown code block's copy button, as drawn (MarkdownTree.tsx): one per block that stays code,
// named "Copy code", which puts the block's source on the clipboard as written; none on a block a
// plugin draws as a diagram. The clipboard is the caller's choice: a button only where it gives a
// write (`copyCode`: the shell's own `copyShownCode`, or a plugin's grant, remoteMarkdownCopy.test.ts),
// none where it gives none (a text that streams, a text a plugin wrote with no grant read).

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { documentMarkdown, messageMarkdown, type MdBlock } from "../src/state/markdown";
import { DOC_LOOK } from "../src/ui/lib/markdownLook";
import { MdBlocks, copyShownCode, type MdDraw } from "../src/ui/lib/MarkdownTree";
import { settle } from "./fakes";

const writeText = vi.fn<(text: string) => Promise<void>>();
let dispose: (() => void) | undefined;
let host: HTMLElement;

beforeEach(() => {
  writeText.mockReset();
  writeText.mockResolvedValue(undefined);
  Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  Reflect.deleteProperty(navigator, "clipboard");
});

/** Draws `blocks` with the shell's own write, unless `more` says otherwise. */
function draw(blocks: MdBlock[], more: Partial<MdDraw> = {}): void {
  host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(MdBlocks, { blocks, draw: { look: DOC_LOOK, image: () => null, local: () => undefined, copyCode: copyShownCode, ...more } }), host);
}

const buttons = () => [...host.querySelectorAll("button")];
const press = (button: HTMLButtonElement | undefined) => { button?.dispatchEvent(new MouseEvent("click", { bubbles: true })); };

describe("a code block's copy button", () => {
  it("is in the block's box, after its code, named for what it does", () => {
    draw(messageMarkdown("Run:\n\n```sh\npnpm install\n```"));
    const box = host.querySelector("[data-md-code]");
    expect([...(box?.children ?? [])].map((el) => el.tagName)).toEqual(["SPAN", "PRE", "SPAN"]);
    expect(box?.querySelector("pre")?.dataset.lang).toBe("sh");
    expect(box?.querySelector("pre")?.textContent).toBe("pnpm install");
    expect(buttons()).toHaveLength(1);
    expect(box?.lastElementChild?.contains(buttons()[0] ?? null)).toBe(true);
    expect(buttons()[0]?.getAttribute("aria-label")).toBe("Copy code");
    expect(buttons()[0]?.type).toBe("button");
    // The button and the language add no text to the block: a selection or the message's Copy text reads the code alone.
    expect([...(box?.children ?? [])].filter((el) => !el.hasAttribute("data-not-text")).map((el) => el.textContent)).toEqual(["pnpm install"]);
  });

  it("shows the block's language before its code, and none where no language is written", () => {
    draw(messageMarkdown("```TypeScript\nlet a = 1;\n```\n\n```\nplain\n```\n\n    indented\n"));
    const [named, plain, indented] = [...host.querySelectorAll("[data-md-code]")];
    const lang = named?.querySelector<HTMLElement>("[data-md-lang]");
    // As written, before the code for a screen reader, never copied with it; it fades out while the button shows.
    expect(lang?.textContent).toBe("TypeScript");
    expect(lang?.hasAttribute("data-not-text")).toBe(true);
    expect(lang?.nextElementSibling?.tagName).toBe("PRE");
    expect(lang?.className).toContain("group-hover/code:opacity-0");
    for (const box of [plain, indented]) expect(box?.querySelector("[data-md-lang]")).toBeNull();
  });

  it("copies the source as written: its indentation and blank lines, no newline added", async () => {
    const source = "fn main() {\n\n    println!(\"hi\");\t// <b>&amp;</b>\n}";
    draw(documentMarkdown(`\`\`\`rust\n${source}\n\`\`\``, 0, false, undefined));
    press(buttons()[0]);
    expect(writeText.mock.calls).toEqual([[source]]);
    await settle();
    expect(buttons()[0]?.getAttribute("aria-label")).toBe("Copied");
    expect(host.querySelector("output")?.textContent).toBe("Copied");
  });

  it("copies each block's own text, an indented block's too", () => {
    draw(messageMarkdown("```\none\n```\n\n- item\n\n  ```js\n  two();\n  ```\n\ntext\n\n    three\n"));
    expect(buttons()).toHaveLength(3);
    buttons().forEach(press);
    expect(writeText.mock.calls).toEqual([["one"], ["two();"], ["three"]]);
  });

  it("copies a line the parser's safeguards shortened as it was written", () => {
    // 25 underscores in a row are read as 24 (state/markdown.ts's tame): drawn so, copied whole.
    const source = `${"_".repeat(25)}\nname = "${"*".repeat(80)}"`;
    draw(messageMarkdown(`\`\`\`\n${source}\n\`\`\``));
    expect(host.querySelector("pre")?.textContent).toBe(`${"_".repeat(24)}\nname = "${"*".repeat(24)}"`);
    press(buttons()[0]);
    expect(writeText.mock.calls).toEqual([[source]]);
  });

  it("writes through the caller's own write where it gives one, not the shell's", async () => {
    const own = vi.fn<(text: string) => Promise<{ code: "no-permission"; message: string } | null>>(() => Promise.resolve({ code: "no-permission", message: "This plugin may not use the clipboard." }));
    draw(messageMarkdown("```\nx\n```"), { copyCode: own });
    expect(buttons()).toHaveLength(1);
    press(buttons()[0]);
    await settle();
    expect(own.mock.calls).toEqual([["x"]]);
    expect(writeText).not.toHaveBeenCalled();
    expect(buttons()[0]?.title).toBe("This plugin may not use the clipboard.");
  });

  it("says a refusal of the clipboard on the button", async () => {
    writeText.mockRejectedValue(new Error("denied"));
    draw(messageMarkdown("```\nx\n```"));
    press(buttons()[0]);
    await settle();
    expect(buttons()[0]?.getAttribute("aria-label")).toBe("Copy code");
    expect(buttons()[0]?.title).toBe("Could not copy: the clipboard refused it.");
  });

  it("is not drawn on a block a plugin draws as a diagram", () => {
    const drawn = vi.fn<(lang: string, source: string) => HTMLElement>((lang) => Object.assign(document.createElement("figure"), { textContent: lang }));
    draw(messageMarkdown("```mermaid\ngraph TD; a-->b\n```\n\n```ts\nlet a = 1;\n```"), { diagram: { langs: new Set(["mermaid"]), draw: drawn } });
    expect(drawn.mock.calls).toEqual([["mermaid", "graph TD; a-->b"]]);
    expect(host.querySelectorAll("[data-md-code]")).toHaveLength(1);
    expect(buttons()).toHaveLength(1);
    press(buttons()[0]);
    expect(writeText.mock.calls).toEqual([["let a = 1;"]]);
  });

  it("is not drawn where the renderer is given no write, the block's box kept", () => {
    // No `copyCode` at all: what a text that streams, or a plugin's text with no grant read, is drawn with.
    host = document.createElement("div");
    document.body.append(host);
    const blocks = messageMarkdown("```ts\nlet a = 1;\n```\n\n- item\n\n  ```\n  two\n  ```\n\ntext\n\n    three\n");
    dispose = render(() => createComponent(MdBlocks, { blocks, draw: { look: DOC_LOOK, image: () => null, local: () => undefined } }), host);
    expect(host.querySelectorAll("[data-md-code] > pre")).toHaveLength(3);
    expect(host.querySelector("[data-md-code] > pre")?.textContent).toBe("let a = 1;");
    expect(buttons()).toHaveLength(0);
    // Nothing but the first block's language, which has no button to fade for.
    const apart = [...host.querySelectorAll("[data-not-text]")];
    expect(apart.map((el) => el.textContent)).toEqual(["ts"]);
    expect(apart[0]?.className).not.toContain("opacity-0");
    expect(writeText).not.toHaveBeenCalled();
  });

  it("is left out where the write is given as none, and drawn once one is given", () => {
    const [copy, setCopy] = createSignal<MdDraw["copyCode"]>(undefined);
    host = document.createElement("div");
    document.body.append(host);
    const blocks = messageMarkdown("```\nx\n```");
    dispose = render(() => createComponent(MdBlocks, { blocks, draw: { look: DOC_LOOK, image: () => null, local: () => undefined, get copyCode() { return copy(); } } }), host);
    expect(buttons()).toHaveLength(0);
    setCopy(() => copyShownCode);
    expect(buttons()).toHaveLength(1);
    setCopy(undefined);
    expect(buttons()).toHaveLength(0);
  });
});
