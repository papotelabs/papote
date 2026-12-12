// @vitest-environment jsdom
// The images of a Markdown text, as drawn (MarkdownTree.tsx, MarkdownImages.tsx,
// MarkdownFileImage.tsx): a web image is a button until the person clicks it, a file of the
// workspace is fetched through the Files plugin's handler, and a broken or refused image is a
// placeholder that keeps the alt text.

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

beforeEach(() => {
  workspaceImage.mockReset();
  workspaceImage.mockResolvedValue(PNG);
  forgetWebImages();
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

const flush = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); };

/** Draws `md` as a document at `path` of the workspace `workspace`; `loads`: whether it loads images at all (a settled text). */
function draw(md: string, options: { path?: string; workspace?: string | null; loads?: boolean } = {}): void {
  dispose?.();
  host = document.createElement("div");
  document.body.append(host);
  const loads = options.loads !== false;
  const workspace = options.workspace === undefined ? "w" : options.workspace;
  dispose = render(() => createComponent(FenceWorkspaceContext.Provider, {
    value: () => workspace,
    get children() {
      return createComponent(MdBlocks, {
        blocks: documentMarkdown(md, 0, false, options.path),
        draw: {
          look: DOC_LOOK,
          image: () => null,
          local: () => undefined,
          ...(loads ? { fileImage: (path: string, alt: string) => createComponent(MdFileImage, { class: DOC_LOOK.picture, path, alt }), webImages: true } : {}),
        },
      });
    },
  }), host);
}

const img = () => host.querySelector("img");
const button = () => host.querySelector("button");
const placeholder = () => host.querySelector<HTMLElement>("[data-md-picture]");

describe("a web image", () => {
  it("is not loaded: a button with its alt text and its host, named for what a click does", () => {
    draw("![The build](https://ci.example/badge.svg)");
    expect(img()).toBeNull();
    expect(button()?.textContent).toBe("The buildci.example");
    expect(button()?.getAttribute("aria-label")).toBe("Load the image “The build” from ci.example");
    expect(button()?.title).toContain("ci.example");
    expect(button()?.type).toBe("button");
  });

  it("names a button without alt text by its host", () => {
    draw("![](https://ci.example/badge.svg)");
    expect(button()?.textContent).toBe("Imageci.example");
    expect(button()?.getAttribute("aria-label")).toBe("Load an image from ci.example");
  });

  it("loads that image on a click, with its alt text and no referrer", () => {
    draw("![The build](https://ci.example/badge.svg) ![Other](https://other.example/a.png)");
    button()?.click();
    const shown = host.querySelectorAll("img");
    expect(shown).toHaveLength(1);
    expect(shown[0]?.getAttribute("src")).toBe("https://ci.example/badge.svg");
    expect(shown[0]?.alt).toBe("The build");
    expect(shown[0]?.getAttribute("referrerpolicy")).toBe("no-referrer");
    // The other image was not asked for.
    expect(host.querySelectorAll("button")).toHaveLength(1);
    expect(button()?.textContent).toContain("other.example");
  });

  it("stays loaded when the same text is drawn again, until forgotten", () => {
    draw("![a](https://ci.example/badge.svg)");
    button()?.click();
    draw("![a](https://ci.example/badge.svg)");
    expect(img()?.getAttribute("src")).toBe("https://ci.example/badge.svg");
    forgetWebImages();
    draw("![a](https://ci.example/badge.svg)");
    expect(img()).toBeNull();
  });

  it("falls back to the placeholder, with its alt text, when the image is broken", () => {
    draw("![The build](https://ci.example/badge.svg)");
    button()?.click();
    img()?.dispatchEvent(new Event("error"));
    expect(img()).toBeNull();
    expect(button()).toBeNull();
    expect(placeholder()?.dataset.mdPicture).toBe("failed");
    expect(placeholder()?.getAttribute("role")).toBe("img");
    expect(placeholder()?.getAttribute("aria-label")).toBe("The build");
  });

  it("is a plain placeholder where images are not loaded (a text still streaming)", () => {
    draw("![The build](https://ci.example/badge.svg) ![shot](a.png)", { loads: false });
    expect(img()).toBeNull();
    expect(button()).toBeNull();
    expect([...host.querySelectorAll("[data-md-picture]")].map((el) => el.textContent)).toEqual(["The build", "shot"]);
    expect(workspaceImage).not.toHaveBeenCalled();
  });
});

describe("an image that is a file of the workspace", () => {
  it("is fetched at once by its resolved path, in the workspace of the place, and drawn with its alt text", async () => {
    draw("![A shot](img/a.png)", { path: "docs/README.md" });
    expect(placeholder()?.dataset.mdPicture).toBe("loading");
    expect(placeholder()?.getAttribute("aria-busy")).toBe("true");
    await flush();
    expect(workspaceImage).toHaveBeenCalledExactlyOnceWith("w", "docs/img/a.png");
    expect(img()?.getAttribute("src")).toBe(PNG);
    expect(img()?.alt).toBe("A shot");
    expect(placeholder()).toBeNull();
  });

  it("stays a placeholder when the file cannot be read, is no image, or is broken", async () => {
    workspaceImage.mockRejectedValueOnce(new Error("no such file"));
    draw("![A shot](a.png)");
    await flush();
    expect(img()).toBeNull();
    expect(placeholder()?.dataset.mdPicture).toBe("failed");
    expect(placeholder()?.textContent).toBe("A shot");

    workspaceImage.mockResolvedValueOnce(null);
    draw("![A shot](a.png)");
    await flush();
    expect(placeholder()?.dataset.mdPicture).toBe("failed");

    draw("![A shot](a.png)");
    await flush();
    img()?.dispatchEvent(new Event("error"));
    expect(img()).toBeNull();
    expect(placeholder()?.dataset.mdPicture).toBe("failed");
  });

  it("asks nothing outside a workspace, nor for a path out of it or another scheme", async () => {
    draw("![a](a.png)", { workspace: null });
    await flush();
    expect(placeholder()?.dataset.mdPicture).toBe("failed");
    draw("![a](../../a.png) ![b](file:///etc/passwd) ![c](http://example.com/c.png) ![d](data:image/png;base64,AAAA)", { path: "docs/README.md" });
    await flush();
    expect(workspaceImage).not.toHaveBeenCalled();
    expect(img()).toBeNull();
    expect([...host.querySelectorAll<HTMLElement>("[data-md-picture]")].map((el) => el.dataset.mdPicture)).toEqual(["hidden", "hidden", "hidden", "hidden"]);
  });
});
