// @vitest-environment jsdom
// The text a message's "Copy text" takes (ui/lib/shownText.ts): what is drawn, less the controls
// drawn among it. A code block's copy button says "Copied" (or why it failed) in a status only a
// screen reader gets; that status stays in the page and stays out of the copied text.
// jsdom has no `innerText`: the one given here reads what is drawn, as a browser's does, so an
// element taken out of the drawing (`display: none`) has no text.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { messageMarkdown } from "../src/state/markdown";
import { DOC_LOOK } from "../src/ui/lib/markdownLook";
import { MdBlocks, copyShownCode } from "../src/ui/lib/MarkdownTree";
import { NOT_TEXT, shownText } from "../src/ui/lib/shownText";
import { settle } from "./fakes";

function drawnText(node: Node): string {
  if (node.nodeType === Node.TEXT_NODE) return node.textContent ?? "";
  if (!(node instanceof HTMLElement) || node.style.display === "none") return "";
  return Array.from(node.childNodes, drawnText).join("");
}

const writeText = vi.fn<(text: string) => Promise<void>>();
let dispose: (() => void) | undefined;
let wrapper: HTMLElement;

beforeAll(() => {
  Object.defineProperty(HTMLElement.prototype, "innerText", { configurable: true, get(this: HTMLElement) { return drawnText(this); } });
});
afterAll(() => { Reflect.deleteProperty(HTMLElement.prototype, "innerText"); });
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

/** A reply's text as MessageMarkdown wraps it: the element Copy text reads. */
function draw(text: string): void {
  wrapper = document.createElement("div");
  wrapper.dataset.messageText = "";
  document.body.append(wrapper);
  dispose = render(() => createComponent(MdBlocks, { blocks: messageMarkdown(text), draw: { look: DOC_LOOK, image: () => null, local: () => undefined, copyCode: copyShownCode } }), wrapper);
}
/** A code block's corner: the marked element that holds its copy button (its language is marked too). */
const corner = () => Array.from(wrapper.querySelectorAll<HTMLElement>(`[${NOT_TEXT}]`)).find((el) => el.querySelector("button") !== null) ?? null;
const press = () => { wrapper.querySelector("button")?.dispatchEvent(new MouseEvent("click", { bubbles: true })); };

describe("the text of a message as shown", () => {
  it("is the element's own text where no control is drawn in it", () => {
    draw("One *two*.");
    expect(corner()).toBeNull();
    expect(shownText(wrapper)).toBe("One two.");
  });

  it("leaves out a code block's \"Copied\", which the screen reader's status keeps", async () => {
    draw("Run:\n\n```sh\npnpm install\n```");
    expect(corner()?.querySelector("button")).not.toBeNull();
    press();
    await settle();
    // What the element's own text reads: the block's language and the status among the text.
    expect(wrapper.innerText).toBe("Run:shpnpm installCopied");
    expect(shownText(wrapper)).toBe("Run:pnpm install");
    // The status is still there for a screen reader, and the corner and the language are drawn again as they were.
    expect(wrapper.querySelector("output")?.textContent).toBe("Copied");
    expect(corner()?.hasAttribute("style")).toBe(false);
    expect(wrapper.querySelector("[data-md-lang]")?.hasAttribute("style")).toBe(false);
    expect(wrapper.innerText).toBe("Run:shpnpm installCopied");
  });

  it("leaves out why a copy failed", async () => {
    writeText.mockRejectedValue(new Error("denied"));
    draw("```\nx\n```\n\nafter");
    press();
    await settle();
    expect(wrapper.querySelector("output")?.textContent).toBe("Could not copy: the clipboard refused it.");
    expect(shownText(wrapper)).toBe("xafter");
  });

  it("puts back a marked element's own style, and one that was hidden stays hidden", () => {
    draw("a\n\n```\nb\n```\n\n```\nc\n```");
    const [first, second] = Array.from(wrapper.querySelectorAll<HTMLElement>(`[${NOT_TEXT}]`));
    first?.style.setProperty("display", "inline-flex");
    first?.style.setProperty("color", "red");
    second?.style.setProperty("display", "none", "important");
    expect(shownText(wrapper)).toBe("abc");
    expect(first?.style.display).toBe("inline-flex");
    expect(first?.style.color).toBe("red");
    expect(second?.style.display).toBe("none");
    expect(second?.style.getPropertyPriority("display")).toBe("important");
  });
});
