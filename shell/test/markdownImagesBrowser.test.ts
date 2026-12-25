// @vitest-environment jsdom
// A web image in a browser tab (MarkdownTree.tsx, MarkdownImages.tsx `MdWebImageLink`): the server's
// page policy blocks `https:` images there, so it is drawn as a link with a note, under the rules of
// any link. In the app it stays the button of markdownImagesDrawn.test.ts.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { documentMarkdown } from "../src/state/markdown";

const browser = vi.hoisted(() => ({ value: true }));
vi.mock("../src/api/launch", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/api/launch")>();
  return { ...real, isBrowserMode: () => browser.value };
});
const remote = vi.hoisted(() => ({ value: false }));
vi.mock("../src/state/remoteServer", () => ({ serverIsRemote: () => remote.value }));

const { DOC_LOOK } = await import("../src/ui/lib/markdownLook");
const { MdBlocks } = await import("../src/ui/lib/MarkdownTree");
const { mdt } = await import("../src/ui/lib/markdownStrings");
const { toasts } = await import("../src/state/toasts");

let dispose: (() => void) | undefined;
let host: HTMLElement;

beforeEach(() => {
  browser.value = true;
  remote.value = false;
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  for (const t of [...toasts.list]) toasts.dismiss(t.id);
});

function draw(md: string, webImages = true): void {
  host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(MdBlocks, {
    blocks: documentMarkdown(md, 0, false, undefined),
    draw: { look: DOC_LOOK, image: () => null, local: () => undefined, ...(webImages ? { webImages: true } : {}) },
  }), host);
}

const link = () => host.querySelector<HTMLAnchorElement>("a[data-md-picture=web-link]");

describe("a web image in a browser tab", () => {
  it("is a link with its alt text and a note that web images are not loaded, never an image or a button", () => {
    draw("![The build](https://ci.example/badge.svg)");
    expect(host.querySelector("img")).toBeNull();
    expect(host.querySelector("button")).toBeNull();
    expect(link()?.textContent).toContain("The build");
    expect(link()?.getAttribute("href")).toBe("https://ci.example/badge.svg");
    expect(link()?.target).toBe("_blank");
    expect(link()?.rel).toBe("noopener noreferrer");
    expect(host.textContent).toContain(mdt("picture.notInBrowser"));
  });

  it("shows the address when there is no alt text, and the same tooltip as other links", () => {
    draw("![](https://ci.example/badge.svg)");
    expect(link()?.textContent).toContain("https://ci.example/badge.svg");
    expect(link()?.title).toBe("https://ci.example/badge.svg");
  });

  it("follows the link rules: a remote server's link to this computer is stopped with a toast", () => {
    remote.value = true;
    draw("![intranet](https://nas/logo.png)");
    const event = new MouseEvent("click", { bubbles: true, cancelable: true });
    link()?.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(true);
    expect(toasts.list.length).toBeGreaterThan(0);
  });

  it("lets a public link click through", () => {
    draw("![logo](https://ci.example/logo.png)");
    const event = new MouseEvent("click", { bubbles: true, cancelable: true });
    link()?.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(false);
  });

  it("is unchanged in the app: the button that loads it on a click", () => {
    browser.value = false;
    draw("![The build](https://ci.example/badge.svg)");
    expect(link()).toBeNull();
    expect(host.querySelector("button")?.textContent).toBe("The buildci.example");
  });

  it("is a plain placeholder where web images are off, in a browser tab too", () => {
    draw("![The build](https://ci.example/badge.svg)", false);
    expect(link()).toBeNull();
    expect(host.querySelector("[data-md-picture=hidden]")).not.toBeNull();
  });
});
