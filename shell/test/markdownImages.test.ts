// The images of a document and of a reply (state/markdown.ts's `imagePolicy`, markdownLinks.ts's
// `imagePath`): a file of the workspace is kept with its path resolved, an `https:` address
// becomes an image loaded on a click, and nothing else is ever loaded. Then the cache of the
// workspace's images (state/workspaceImages.ts), without a socket.

import { describe, expect, it, vi } from "vitest";
import { MAX_IMAGES, documentMarkdown, messageMarkdown, renderableMarkdown, type MdBlock, type MdInline } from "../src/state/markdown";
import { parseJob } from "../src/state/markdownJob";
import { imagePath } from "../src/state/markdownLinks";

vi.mock("../src/state/client", () => ({ connection: { request: () => Promise.reject(new Error("no socket")), onReady: () => () => undefined } }));
const { FRESH_MS, createWorkspaceImages } = await import("../src/state/workspaceImages");

type Image = Extract<MdInline, { t: "picture" | "image" | "fileImage" | "webImage" }>;

/** Every image node of a tree, depth first, the ones inside links, lists and tables included. */
function imagesOf(blocks: MdBlock[]): Image[] {
  const out: Image[] = [];
  const walkInline = (n: MdInline) => {
    if (n.t === "picture" || n.t === "image" || n.t === "fileImage" || n.t === "webImage") out.push(n);
    else if (n.t === "strong" || n.t === "em" || n.t === "del" || n.t === "link") n.children.forEach(walkInline);
  };
  const walk = (b: MdBlock) => {
    if (b.t === "p" || b.t === "heading") b.children.forEach(walkInline);
    else if (b.t === "quote") b.children.forEach(walk);
    else if (b.t === "list") b.items.forEach((i) => { i.blocks.forEach(walk); });
    else if (b.t === "table") [b.head, ...b.rows].forEach((row) => { row.forEach((cell) => { cell.forEach(walkInline); }); });
  };
  blocks.forEach(walk);
  return out;
}
const inDocument = (md: string, path?: string) => imagesOf(documentMarkdown(md, 0, false, path));
const inReply = (md: string) => imagesOf(messageMarkdown(md));
const picture = (alt: string): Image => ({ t: "picture", alt });

describe("an image that is a file of the workspace", () => {
  it("resolves a relative path against the document's folder", () => {
    expect(inDocument("![shot](img/shot.png)", "docs/guide/README.md")).toEqual([{ t: "fileImage", path: "docs/guide/img/shot.png", alt: "shot" }]);
    expect(inDocument("![a](./a.png) ![b](../b.png)", ".papote/wiki/interface/page.md")).toEqual([
      { t: "fileImage", path: ".papote/wiki/interface/a.png", alt: "a" },
      { t: "fileImage", path: ".papote/wiki/b.png", alt: "b" },
    ]);
  });

  it("reads `/x` and a `file:` path from the workspace's root, wherever the document is", () => {
    expect(inDocument("![a](/assets/a.png) ![b](file:assets/b.png)", "docs/README.md")).toEqual([
      { t: "fileImage", path: "assets/a.png", alt: "a" },
      { t: "fileImage", path: "assets/b.png", alt: "b" },
    ]);
  });

  it("resolves from the workspace's root in a reply, and in a document without a path", () => {
    expect(inReply("![chart](out/chart.png)")).toEqual([{ t: "fileImage", path: "out/chart.png", alt: "chart" }]);
    expect(inReply("![chart](file:out/chart.png)")).toEqual([{ t: "fileImage", path: "out/chart.png", alt: "chart" }]);
    expect(inDocument("![chart](out/chart.png)")).toEqual([{ t: "fileImage", path: "out/chart.png", alt: "chart" }]);
  });

  it("decodes the path, drops a query and a fragment, and reads a reference's definition", () => {
    expect(inDocument("![a](my%20shots/a.png?raw=1#top)", "README.md")).toEqual([{ t: "fileImage", path: "my shots/a.png", alt: "a" }]);
    expect(inDocument("![a][r]\n\n[r]: img/a.png", "docs/README.md")).toEqual([{ t: "fileImage", path: "docs/img/a.png", alt: "a" }]);
  });

  it("refuses a path that climbs above the workspace, however it is written", () => {
    for (const url of ["../secret.png", "../../etc/passwd", "a/../../x.png", "%2e%2e/x.png", "a/%2e%2e/%2e%2e/x.png", "..%2fx.png", "file:../x.png", "/../x.png"]) {
      expect(inDocument(`![x](${url})`, "README.md"), url).toEqual([picture("x")]);
      expect(inReply(`![x](${url})`), url).toEqual([picture("x")]);
    }
    // One step up from a folder stays inside; two do not.
    expect(inDocument("![x](../x.png)", "docs/README.md")).toEqual([{ t: "fileImage", path: "x.png", alt: "x" }]);
    expect(inDocument("![x](../../x.png)", "docs/README.md")).toEqual([picture("x")]);
  });

  it("refuses an absolute path of the disk and a `file:` address of elsewhere", () => {
    for (const url of ["file:///etc/passwd", "file://host/share/x.png", "file:/etc/passwd", "file:C:/Users/x.png", "FILE:///C:/x.png", "C:/Users/x.png", "c:x.png", "%43%3A/x.png", "//host/x.png", "<a\\b.png>", "file:", "#top"]) {
      expect(inDocument(`![x](${url})`, "docs/README.md"), url).toEqual([picture("x")]);
    }
    expect(imagePath("a\u0000b.png", undefined)).toBeNull();
    expect(imagePath("x".repeat(5000), undefined)).toBeNull();
    expect(imagePath("", "README.md")).toBeNull();
  });
});

describe("an image on the web", () => {
  it("is not loaded: an `https:` address becomes an image to load on a click, with its host", () => {
    expect(inDocument("![badge](https://img.shields.io/badge/x.svg?style=flat)")).toEqual([
      { t: "webImage", src: "https://img.shields.io/badge/x.svg?style=flat", host: "img.shields.io", alt: "badge" },
    ]);
    expect(inReply("![](HTTPS://Example.COM:8443/a.png)")).toEqual([{ t: "webImage", src: "https://example.com:8443/a.png", host: "example.com:8443", alt: "" }]);
    expect(inReply("![a][r]\n\n[r]: https://example.com/a.png")).toEqual([{ t: "webImage", src: "https://example.com/a.png", host: "example.com", alt: "a" }]);
  });

  it("shows the host the address really has, not the one it pretends", () => {
    expect(inReply("![x](https://papote.dev@evil.example/a.png)")).toEqual([picture("x")]);
    expect(inReply("![x](https://münchen.de/a.png)")).toMatchObject([{ t: "webImage", host: "xn--mnchen-3ya.de" }]);
  });

  it("stays a plain placeholder among a link's words, where a click follows the link", () => {
    expect(inDocument("[![CI](https://ci.example/badge.svg)](https://ci.example/runs)")).toEqual([picture("CI")]);
    // A file of the workspace has no click of its own: it loads there too.
    expect(inDocument("[![logo](logo.png)](https://papote.dev)", "README.md")).toEqual([{ t: "fileImage", path: "logo.png", alt: "logo" }]);
  });
});

describe("an image of any other address", () => {
  it("is a plain placeholder, never loaded: http:, data:, javascript:, blob: and the rest", () => {
    const urls = [
      "http://example.com/a.png",
      "data:image/png;base64,AAAA",
      "data:image/svg+xml;base64,PHN2Zz4=",
      "javascript:alert(1)",
      "&#106;avascript:alert(1)",
      "vbscript:x",
      "blob:https://example.com/1",
      "ftp://example.com/a.png",
      "papote:tab",
      "wiki:page",
      "mailto:x@y.z",
    ];
    for (const url of urls) {
      expect(inDocument(`![x](<${url}>)`, "README.md"), url).toEqual([picture("x")]);
      expect(inReply(`![x](<${url}>)`), url).toEqual([picture("x")]);
    }
  });

  it("is a placeholder for a reference without a definition's address", () => {
    expect(inDocument("![x][r]\n\n[r]: <>")).toEqual([picture("x")]);
  });

  it("puts a document's HTML <img> under the same check, and keeps a reply's and a store page's as text", () => {
    // Not loaded: a web image waits for a click, and any other address is a plain placeholder.
    expect(imagesOf(documentMarkdown('<img src="https://evil.example/p.png">'))).toEqual([{ t: "webImage", src: "https://evil.example/p.png", host: "evil.example", alt: "" }]);
    expect(imagesOf(documentMarkdown('<img src="data:image/png;base64,AAAA" alt="x"> <img src="http://evil.example/p.png" alt="y">'))).toEqual([picture("x"), picture("y")]);
    expect(JSON.stringify(messageMarkdown('<img src="a.png" onerror="alert(1)">'))).toContain("<img src=");
    expect(imagesOf(messageMarkdown('<img src="https://evil.example/p.png">'))).toEqual([]);
    expect(imagesOf(renderableMarkdown('<img src="shots/a.png">', ["shots/a.png"]))).toEqual([]);
  });
});

describe("the images of one text", () => {
  it("loads at most MAX_IMAGES, files and web images together: the rest are placeholders", () => {
    const md = Array.from({ length: MAX_IMAGES + 3 }, (_, i) => (i % 2 === 0 ? `![f${i}](a${i}.png)` : `![w${i}](https://example.com/${i}.png)`)).join("\n\n");
    const kinds = inDocument(md).map((n) => n.t);
    expect(kinds.filter((t) => t !== "picture")).toHaveLength(MAX_IMAGES);
    expect(kinds.slice(MAX_IMAGES)).toEqual(["picture", "picture", "picture"]);
    // Each text counts its own.
    expect(inDocument("![a](a.png)")).toEqual([{ t: "fileImage", path: "a.png", alt: "a" }]);
  });

  it("gives a parse job's document its path, and plain data a worker can post back", () => {
    const text = "![a](a.png) ![b](https://example.com/b.png) ![c](data:x)";
    const blocks = parseJob({ kind: "document", text, headingOffset: 0, wikiLinks: false, path: "docs/README.md" });
    expect(imagesOf(blocks)[0]).toEqual({ t: "fileImage", path: "docs/a.png", alt: "a" });
    expect(structuredClone(blocks)).toEqual(blocks);
  });

  it("leaves a store page as it was: only the manifest's listed images, no web image", () => {
    const tree = renderableMarkdown("![a](shots/a.png) ![b](other.png) ![c](https://example.com/c.png)", ["shots/a.png"]);
    expect(imagesOf(tree)).toEqual([{ t: "image", path: "shots/a.png", alt: "a" }]);
  });
});

describe("the workspace's images", () => {
  const png = { mime: "image/png", data: "AAAA" };

  it("asks the handler once for one file, and again once the answer is no longer fresh", async () => {
    const call = vi.fn(() => Promise.resolve<unknown>(png));
    const timers: { fn: () => void; ms: number }[] = [];
    const images = createWorkspaceImages(call, { later: (fn, ms) => timers.push({ fn, ms }) });
    expect(await images.get("w", "a.png")).toBe("data:image/png;base64,AAAA");
    expect(await images.get("w", "a.png")).toBe("data:image/png;base64,AAAA");
    expect(call).toHaveBeenCalledTimes(1);
    expect(call).toHaveBeenCalledWith("w", "a.png");
    // Another workspace's file of the same path is another file.
    await images.get("other", "a.png");
    expect(call).toHaveBeenCalledTimes(2);
    expect(timers.map((t) => t.ms)).toEqual([FRESH_MS, FRESH_MS]);
    timers[0]?.fn();
    await images.get("w", "a.png");
    expect(call).toHaveBeenCalledTimes(3);
  });

  it("answers null for what is no image to show, and does not keep it", async () => {
    const answers: unknown[] = [{ mime: "text/html", data: "AAAA" }, { mime: "image/png", data: "not base64!" }, null, png];
    const call = vi.fn(() => Promise.resolve(answers.shift()));
    const images = createWorkspaceImages(call, { later: () => undefined });
    expect(await images.get("w", "a.png")).toBeNull();
    expect(await images.get("w", "a.png")).toBeNull();
    expect(await images.get("w", "a.png")).toBeNull();
    expect(await images.get("w", "a.png")).toBe("data:image/png;base64,AAAA");
    expect(call).toHaveBeenCalledTimes(4);
  });

  it("rejects when the call fails, tries again at the next ask, and forgets all on a reconnection", async () => {
    let fail = true;
    const call = vi.fn(() => (fail ? Promise.reject(new Error("no such file")) : Promise.resolve<unknown>(png)));
    let reconnected: (() => void) | undefined;
    const images = createWorkspaceImages(call, { later: () => undefined, forgetOn: (clear) => { reconnected = clear; } });
    await expect(images.get("w", "a.png")).rejects.toThrow("no such file");
    fail = false;
    expect(await images.get("w", "a.png")).toBe("data:image/png;base64,AAAA");
    expect(call).toHaveBeenCalledTimes(2);
    reconnected?.();
    await images.get("w", "a.png");
    expect(call).toHaveBeenCalledTimes(3);
  });
});
