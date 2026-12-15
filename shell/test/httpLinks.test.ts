// @vitest-environment jsdom
// `ui-markdown`'s `httpLinks` (wiki: Automated notes, "Links in a note"): off, an `http:` link is
// its words, as everywhere else; on, it is a link whose tooltip says "not encrypted" and which
// opens through the one path for external links, told that `http:` is allowed for it. An `http:`
// image never loads either way, and an address with a user or a password stays text.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const openUrl = vi.hoisted(() => vi.fn<(url: string) => Promise<void>>());
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl }));

const { externalTitle, onExternalClick, openExternal } = await import("../src/state/external");
const { openLogUrl } = await import("../src/log/open");
const { documentMarkdown, messageMarkdown, renderableMarkdown } = await import("../src/state/markdown");
const { parseJob } = await import("../src/state/markdownJob");
const { safeHttpsUrl, safeWebUrl } = await import("../src/state/storePage");
const { Markdown } = await import("../src/ui/lib/Markdown");

type Blocks = ReturnType<typeof documentMarkdown>;

/** Every inline node of `blocks`' paragraphs, links' words included, as `kind:what`. */
function flat(blocks: Blocks): string[] {
  const out: string[] = [];
  const walk = (nodes: Extract<Blocks[number], { t: "p" }>["children"]) => {
    for (const n of nodes) {
      if (n.t === "link") { out.push(`link:${n.href}`); walk(n.children); }
      else if (n.t === "text") out.push(`text:${n.value}`);
      else if (n.t === "picture") out.push(`picture:${n.alt}`);
      else out.push(n.t);
    }
  };
  for (const b of blocks) if (b.t === "p") walk(b.children);
  return out;
}

const links = (blocks: Blocks) => flat(blocks).filter((n) => n.startsWith("link:"));

beforeEach(() => {
  openUrl.mockReset();
  openUrl.mockResolvedValue(undefined);
});
afterEach(() => { vi.unstubAllGlobals(); });

describe("safeWebUrl", () => {
  it("takes http: and https: addresses, parsed", () => {
    expect(safeWebUrl("http://Intranet.example/a b")).toBe("http://intranet.example/a%20b");
    expect(safeWebUrl("https://papote.dev/")).toBe("https://papote.dev/");
    // The https check is unchanged.
    expect(safeHttpsUrl("http://intranet.example/")).toBeNull();
  });

  it("refuses a user or a password, any other scheme, and an over-long address", () => {
    for (const url of [
      "http://user:pw@example.com/", "http://user@example.com/", "https://user:pw@example.com/", "ftp://example.com/",
      "javascript:alert(1)", "data:text/html,x", "file:///etc/passwd", "http://", "", `http://example.com/${"x".repeat(3000)}`,
    ]) expect(safeWebUrl(url), url).toBeNull();
  });
});

describe("an http: link in a document", () => {
  const TEXT = "See [the board](http://intranet.example/board) or http://intranet.example/wiki now.";

  it("stays its words without httpLinks", () => {
    expect(links(documentMarkdown(TEXT))).toEqual([]);
    expect(flat(documentMarkdown(TEXT)).join("")).toBe("text:See the board or http://intranet.example/wiki now.");
  });

  it("is a link with httpLinks, written with words or bare", () => {
    expect(links(documentMarkdown(TEXT, 0, false, undefined, true))).toEqual(["link:http://intranet.example/board", "link:http://intranet.example/wiki"]);
    // An https: link is one either way.
    expect(links(documentMarkdown("[docs](https://papote.dev/docs)", 0, false, undefined, true))).toEqual(["link:https://papote.dev/docs"]);
  });

  it("goes with the job to the worker, off unless asked", () => {
    expect(links(parseJob({ kind: "document", text: TEXT, headingOffset: 0, wikiLinks: false, httpLinks: true }))).toHaveLength(2);
    expect(links(parseJob({ kind: "document", text: TEXT, headingOffset: 0, wikiLinks: false }))).toHaveLength(0);
  });

  it("stays text when the address carries a user or a password, with httpLinks too", () => {
    const blocks = documentMarkdown("[in](http://admin:hunter2@intranet.example/) and http://admin:hunter2@intranet.example/x and [s](https://me@papote.dev/)", 0, false, undefined, true);
    expect(links(blocks)).toEqual([]);
    expect(flat(blocks).join("")).toContain("http://admin:hunter2@intranet.example/x");
  });

  it("never loads an http: image, with or without httpLinks", () => {
    for (const on of [false, true]) {
      const blocks = documentMarkdown("![chart](http://intranet.example/chart.png) [![badge](http://intranet.example/b.svg)](http://intranet.example/)", 0, false, undefined, on);
      expect(flat(blocks).filter((n) => !n.startsWith("link:") && !n.startsWith("text:")), String(on)).toEqual(["picture:chart", "picture:badge"]);
    }
  });

  it("is not opened by a reply or a store page, which have no such prop", () => {
    expect(links(messageMarkdown(TEXT))).toEqual([]);
    expect(links(renderableMarkdown(TEXT))).toEqual([]);
  });
});

describe("an http: link, drawn by ui-markdown", () => {
  let dispose: (() => void) | undefined;
  let host: HTMLElement;
  afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

  function draw(text: string, httpLinks: boolean | undefined): HTMLAnchorElement[] {
    host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(Markdown, { text, httpLinks }), host);
    return [...host.querySelectorAll("a")];
  }
  const click = (a: HTMLAnchorElement | undefined) => a?.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, button: 0 })) ?? true;

  it("has the real address then `· not encrypted` as tooltip, after the author's title", () => {
    const [board, wiki, docs] = draw('[the board](http://intranet.example/board "https://papote.dev/") http://intranet.example/wiki [docs](https://papote.dev/docs)', true);
    expect(board?.getAttribute("href")).toBe("http://intranet.example/board");
    expect(board?.title).toBe("https://papote.dev/ · http://intranet.example/board · not encrypted");
    expect(board?.target).toBe("_blank");
    expect(board?.rel).toBe("noopener noreferrer");
    expect(wiki?.title).toBe("http://intranet.example/wiki · not encrypted");
    expect(docs?.title).toBe("https://papote.dev/docs");
  });

  it("draws no link without the prop", () => {
    expect(draw("[the board](http://intranet.example/board) http://intranet.example/wiki", undefined)).toHaveLength(0);
    expect(host.textContent).toContain("the board http://intranet.example/wiki");
  });

  it("opens through the system's browser in the desktop app", async () => {
    vi.stubGlobal("isTauri", true);
    const [board] = draw("[the board](http://intranet.example/board)", true);
    expect(click(board)).toBe(false);
    await vi.waitFor(() => { expect(openUrl).toHaveBeenCalledWith("http://intranet.example/board"); });
  });

  it("draws an http: image as a placeholder that loads nothing", () => {
    draw("![chart](http://intranet.example/chart.png)", true);
    expect(host.querySelector("img")).toBeNull();
    expect(host.querySelector("button")).toBeNull();
    expect(host.querySelector("[data-md-picture]")?.textContent).toContain("chart");
  });
});

describe("openExternal and http:", () => {
  it("refuses http: unless told it is allowed for this link", async () => {
    vi.stubGlobal("isTauri", true);
    expect(await openExternal("http://intranet.example/")).toBe("refused");
    expect(await openExternal("http://intranet.example/", {})).toBe("refused");
    expect(openUrl).not.toHaveBeenCalled();
    expect(await openExternal("http://intranet.example/", { http: true })).toBe("tauri");
    expect(openUrl).toHaveBeenCalledWith("http://intranet.example/");
  });

  it("still refuses a user or a password and other schemes when http: is allowed", async () => {
    vi.stubGlobal("isTauri", true);
    for (const url of ["http://user:pw@intranet.example/", "ftp://intranet.example/", "javascript:alert(1)", "file:///etc/passwd"]) {
      expect(await openExternal(url, { http: true }), url).toBe("refused");
    }
    expect(openUrl).not.toHaveBeenCalled();
  });

  it("stops a click on an http: link nothing allowed, in a browser and in the desktop app", () => {
    for (const tauri of [false, true]) {
      if (tauri) vi.stubGlobal("isTauri", true);
      let prevented = 0;
      const event = { button: 0, preventDefault: () => { prevented += 1; } } as unknown as MouseEvent;
      onExternalClick(event, "http://intranet.example/");
      expect(prevented, String(tauri)).toBe(1);
      // Allowed, a browser lets the link act by itself.
      onExternalClick(event, "http://intranet.example/", { http: true });
      expect(prevented, String(tauri)).toBe(tauri ? 2 : 1);
    }
  });

  it("says an http: address is not encrypted in its tooltip", () => {
    expect(externalTitle("http://intranet.example/")).toBe("http://intranet.example/ · not encrypted");
    expect(externalTitle("http://intranet.example/", "The board")).toBe("The board · http://intranet.example/ · not encrypted");
    expect(externalTitle("https://papote.dev/", "Docs")).toBe("Docs · https://papote.dev/");
  });
});

describe("a log's link", () => {
  it("opens http: on a loopback host only, though the opener now allows any host", async () => {
    vi.stubGlobal("isTauri", true);
    expect(await openLogUrl("http://localhost:5173/")).toBe("tauri");
    expect(await openLogUrl("https://papote.dev/")).toBe("tauri");
    expect(openUrl.mock.calls.map((c) => c[0])).toEqual(["http://localhost:5173/", "https://papote.dev/"]);
    openUrl.mockClear();
    for (const url of ["http://intranet.example/", "http://user:pw@localhost:5173/", "ftp://localhost/"]) {
      expect(await openLogUrl(url), url).toBe("refused");
    }
    expect(openUrl).not.toHaveBeenCalled();
  });
});
