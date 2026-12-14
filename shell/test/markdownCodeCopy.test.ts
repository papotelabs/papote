// @vitest-environment jsdom
// A Markdown code block's copy button, as drawn (MarkdownTree.tsx): one per block that stays code,
// named "Copy code", which puts the block's source on the clipboard as written; none on a block a
// plugin draws as a diagram, none where the text still streams (`copyCode: false`).

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { documentMarkdown, messageMarkdown, type MdBlock } from "../src/state/markdown";
import { DOC_LOOK } from "../src/ui/lib/markdownLook";
import { MdBlocks, type MdDraw } from "../src/ui/lib/MarkdownTree";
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

function draw(blocks: MdBlock[], more: Partial<MdDraw> = {}): void {
  host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(MdBlocks, { blocks, draw: { look: DOC_LOOK, image: () => null, local: () => undefined, ...more } }), host);
}

const buttons = () => [...host.querySelectorAll("button")];
const press = (button: HTMLButtonElement | undefined) => { button?.dispatchEvent(new MouseEvent("click", { bubbles: true })); };

describe("a code block's copy button", () => {
  it("is in the block's box, after its code, named for what it does", () => {
    draw(messageMarkdown("Run:\n\n```sh\npnpm install\n```"));
    const box = host.querySelector("[data-md-code]");
    expect(box?.firstElementChild?.tagName).toBe("PRE");
    expect(box?.querySelector("pre")?.dataset.lang).toBe("sh");
    expect(box?.querySelector("pre")?.textContent).toBe("pnpm install");
    expect(buttons()).toHaveLength(1);
    expect(box?.contains(buttons()[0] ?? null)).toBe(true);
    expect(buttons()[0]?.getAttribute("aria-label")).toBe("Copy code");
    expect(buttons()[0]?.type).toBe("button");
    // The button adds no text to the block: a selection or the message's Copy text reads the code alone.
    expect(box?.textContent).toBe("pnpm install");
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

  it("is left out where the text still streams, the block's box kept", () => {
    draw(messageMarkdown("```ts\nlet a = 1;\n```"), { copyCode: false });
    expect(host.querySelector("[data-md-code] > pre")?.textContent).toBe("let a = 1;");
    expect(buttons()).toHaveLength(0);
  });
});
