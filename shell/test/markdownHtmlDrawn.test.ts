// @vitest-environment jsdom
// A document's HTML and GitHub's alerts, as drawn (MarkdownTree.tsx): each allowed element is an
// element Solid made, with only the attributes the tree carries; a tag that is not allowed is
// text in the page, never an element; an image keeps the size its `<img>` asked for.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { documentMarkdown } from "../src/state/markdown";

const workspaceImage = vi.fn<(workspace: string, path: string) => Promise<string | null>>();
vi.mock("../src/state/workspaceImages", () => ({ workspaceImage: (workspace: string, path: string) => workspaceImage(workspace, path) }));

const { FenceWorkspaceContext } = await import("../src/ui/lib/diagrams/fenceWorkspace");
const { MdFileImage } = await import("../src/ui/lib/MarkdownFileImage");
const { forgetWebImages } = await import("../src/ui/lib/MarkdownImages");
const { DOC_LOOK } = await import("../src/ui/lib/markdownLook");
const { MdBlocks } = await import("../src/ui/lib/MarkdownTree");

const PNG = "data:image/png;base64,AAAA";
let dispose: (() => void) | undefined;
let host: HTMLElement;
const followed: string[] = [];

beforeEach(() => {
  workspaceImage.mockReset();
  workspaceImage.mockResolvedValue(PNG);
  forgetWebImages();
  followed.length = 0;
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

const flush = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); };

/** Draws `md` as the document `README.md` of the workspace `w`, as `ui-markdown` does. */
function draw(md: string): void {
  dispose?.();
  host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(FenceWorkspaceContext.Provider, {
    value: () => "w",
    get children() {
      return createComponent(MdBlocks, {
        blocks: documentMarkdown(md, 0, false, "README.md"),
        draw: {
          look: DOC_LOOK,
          headingId: (slug: string) => `md-${slug}`,
          image: () => null,
          local: (href: string) => { followed.push(href); },
          fileImage: (path: string, alt: string, size?: { width?: number; height?: number }) =>
            createComponent(MdFileImage, { class: DOC_LOOK.picture, path, alt, width: size?.width, height: size?.height }),
          webImages: true,
        },
      });
    },
  }), host);
}

const q = (selector: string) => host.querySelector<HTMLElement>(selector);
/** Every attribute name in what was drawn. */
const attributeNames = () => new Set([...host.querySelectorAll("*")].flatMap((el) => el.getAttributeNames()));

describe("a README's HTML header, drawn", () => {
  const HEADER = `<div align="center">
  <img src="icons/icon.png" alt="Papote logo" width="120" height="120">

  <h1>Papote</h1>

  <p><strong>Ask for the tool you need.</strong></p>

  <p>
    <a href="#-features"><img src="https://img.shields.io/badge/Features-blue" alt="Features"></a>
    <a href="https://papotelabs.com/download/">Download</a>
  </p>
</div>

## \u2728 Features
`;

  it("centres its box, draws the heading with its anchor, the bold line and the links, and leaves no tag as text", async () => {
    draw(HEADER);
    await flush();
    const box = q("div.text-center");
    expect(box).not.toBeNull();
    expect(box?.querySelector("h1")?.textContent).toBe("Papote");
    expect(box?.querySelector("h1")?.id).toBe("md-papote");
    expect(box?.querySelector("p > strong")?.textContent).toBe("Ask for the tool you need.");
    expect(q("h2")?.id).toBe("md--features");
    expect(host.textContent).not.toContain("<");
    // The workspace's image, fetched and drawn at the size asked.
    expect(workspaceImage).toHaveBeenCalledExactlyOnceWith("w", "icons/icon.png");
    const logo = host.querySelector("img");
    expect([logo?.getAttribute("src"), logo?.alt, logo?.getAttribute("width"), logo?.getAttribute("height")]).toEqual([PNG, "Papote logo", "120", "120"]);
    expect(logo?.style.blockSize ?? "").toBe("");
  });

  it("keeps a badge inside a link a placeholder that loads nothing, and follows the local link without navigating", () => {
    draw(HEADER);
    const local = q("a[data-local-link]");
    expect(local?.getAttribute("href")).toBe("#-features");
    expect(local?.querySelector("[data-md-picture]")?.textContent).toBe("Features");
    expect(host.querySelector("button")).toBeNull();
    local?.click();
    expect(followed).toEqual(["#-features"]);
    const external = q('a[target="_blank"]');
    expect([external?.getAttribute("href"), external?.getAttribute("rel")]).toEqual(["https://papotelabs.com/download/", "noopener noreferrer"]);
  });
});

describe("images with a size", () => {
  it("draws a web image at its size once the person loads it, and a height alone as a style", async () => {
    draw('<img src="https://ci.example/badge.svg" alt="CI" width="90">\n\n<img src="tall.png" alt="Tall" height="40">');
    expect(q("img")).toBeNull();
    host.querySelector("button")?.click();
    await flush();
    const [web, file] = [...host.querySelectorAll("img")];
    expect([web?.getAttribute("src"), web?.getAttribute("width"), web?.getAttribute("height")]).toEqual(["https://ci.example/badge.svg", "90", null]);
    expect([file?.getAttribute("height"), file?.style.blockSize]).toEqual(["40", "40px"]);
  });
});

describe("the other elements, drawn", () => {
  it("draws sub, sup, kbd, del and br as those elements", () => {
    draw("H<sub>2</sub>O x<sup>2</sup> <kbd>Ctrl</kbd> <s>old</s><br>next");
    expect([q("sub")?.textContent, q("sup")?.textContent, q("kbd")?.textContent, q("del")?.textContent]).toEqual(["2", "2", "Ctrl", "old"]);
    expect(q("p")?.querySelector("br")).not.toBeNull();
  });

  it("draws details as the browser's own disclosure, folded unless `open`, with the shell's word when it has no summary", () => {
    draw("<details open>\n<summary>More <b>info</b></summary>\n\n- item\n\n</details>\n\n<details>hidden</details>");
    const [first, second] = [...host.querySelectorAll("details")];
    expect(first?.open).toBe(true);
    expect(first?.querySelector("summary")?.textContent).toBe("More info");
    expect(first?.querySelector("summary > strong")?.textContent).toBe("info");
    expect(first?.querySelector("ul > li")?.textContent).toBe("item");
    expect(second?.open).toBe(false);
    expect(second?.querySelector("summary")?.textContent).toBe("Details");
    expect(second?.querySelector("div > p")?.textContent).toBe("hidden");
  });

  it("draws an aligned paragraph and heading, and a table without a header row without a thead", () => {
    draw('<p align="right">a</p>\n\n<h3 align="center">b</h3>\n\n<table><tr><td>x</td><td>y</td></tr></table>\n\n| h |\n|---|\n| c |');
    expect(q("p")?.className).toContain("text-end");
    expect(q("h3")?.className).toContain("text-center");
    const [plain, headed] = [...host.querySelectorAll("table")];
    expect(plain?.querySelector("thead")).toBeNull();
    expect([...(plain?.querySelectorAll("td") ?? [])].map((td) => td.textContent)).toEqual(["x", "y"]);
    expect(headed?.querySelector("thead th")?.textContent).toBe("h");
  });

  it("draws a GitHub alert as a labelled note in its kind's tone", () => {
    draw("> [!TIP]\n> **Add tools to your AI.**\n\n> [!CAUTION]\n> Careful.\n\n> [!NOTE]\n> n\n\n> [!IMPORTANT]\n> i\n\n> [!WARNING]\n> w\n\n> plain quote");
    const alerts = [...host.querySelectorAll<HTMLElement>("[data-md-alert]")];
    expect(alerts.map((el) => [el.dataset.mdAlert, el.dataset.tone, el.getAttribute("role"), el.querySelector("p")?.textContent])).toEqual([
      ["tip", "success", "note", "Tip"],
      ["caution", "danger", "note", "Caution"],
      ["note", "primary", "note", "Note"],
      ["important", "primary", "note", "Important"],
      ["warning", "warning", "note", "Warning"],
    ]);
    expect(alerts[0]?.querySelector("p + p > strong")?.textContent).toBe("Add tools to your AI.");
    expect(alerts[0]?.querySelector("svg")).not.toBeNull();
    expect(alerts[0]?.textContent).not.toContain("[!TIP]");
    expect(host.querySelectorAll("blockquote")).toHaveLength(1);
  });
});

describe("a hostile document, drawn", () => {
  it("makes no script, frame, style or form element and no handler, style, class or id of the document's", () => {
    draw([
      "<script>window.pwned = 1</script>",
      '<iframe src="https://evil.example"></iframe> <style>body{display:none}</style> <form action="https://evil.example"><input name="x"></form>',
      '<div align="center" style="position:fixed" id="own" class="own" onclick="window.pwned = 2"><img src="x.png" onerror="window.pwned = 3" alt="X"></div>',
      '<a href="javascript:window.pwned = 4" onclick="window.pwned = 5">click</a> <a href="&#106;avascript:window.pwned = 6">click too</a>',
      '<svg onload="window.pwned = 7"><a href="x"></a></svg> <object data="x"></object>',
    ].join("\n\n"));
    expect(host.querySelector("script, iframe, style, form, input, svg[onload], object, embed")).toBeNull();
    expect(host.textContent).toContain("<script>window.pwned = 1</script>");
    expect(host.textContent).toContain('<iframe src="https://evil.example"></iframe>');
    const names = attributeNames();
    for (const name of ["onclick", "onerror", "onload", "style", "id", "srcset", "action"]) expect(names.has(name), name).toBe(false);
    expect([...host.querySelectorAll("[class]")].some((el) => el.classList.contains("own"))).toBe(false);
    // The refused links are their words; nothing is left to click but text.
    expect(host.querySelectorAll("a")).toHaveLength(0);
    expect(host.textContent).toContain("click click too");
    for (const el of host.querySelectorAll("*")) {
      el.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
      el.dispatchEvent(new Event("error"));
    }
    expect((window as unknown as { pwned?: number }).pwned).toBeUndefined();
  });
});
