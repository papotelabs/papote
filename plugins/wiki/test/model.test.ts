// The views' logic: the tab's addresses, the folder tree, a page found by id or name, the
// headings' anchors, the sources, and the checks of the backend's answers.

import { describe, expect, it } from "vitest";
import { asListing, asRecord, asSearchResults, type DocSummary } from "../shared/types.ts";
import { headingSlug } from "../views/slug.ts";
import { allFolders, countFolderItems, crumbs, findFolder, folderPath } from "@papote/plugin/view";
import { docTree, findDoc, headings, nameTaken, pagePath, routeOf, sourceHref, sourceName } from "../views/model.ts";

function doc(id: string, name: string, dir = ""): DocSummary {
  return { id, name, description: "", dir, sources: [], page: `.papote/wiki/${id}.md`, written: false };
}

describe("the tab's address", () => {
  it("names the top listing, a folder or a page and its heading", () => {
    expect(routeOf([])).toEqual({ kind: "listing", folder: "" });
    expect(routeOf(["~folder", "plugin", "specs"])).toEqual({ kind: "listing", folder: "plugin/specs" });
    expect(routeOf(["24162050"])).toEqual({ kind: "page", ref: "24162050", heading: null });
    expect(routeOf(["Runner", "restarts"])).toEqual({ kind: "page", ref: "Runner", heading: "restarts" });
    expect(folderPath("a/b")).toEqual(["~folder", "a", "b"]);
    expect(folderPath("")).toEqual([]);
    expect(pagePath("x", "h")).toEqual(["x", "h"]);
    expect(pagePath("x")).toEqual(["x"]);
  });

  it("finds a page by id first, then by name ignoring case and space", () => {
    const docs = [doc("Runner", "Other"), doc("a", "Runner"), doc("b", "Git tab")];
    expect(findDoc(docs, "Runner")?.id).toBe("Runner");
    expect(findDoc(docs, " git TAB ")?.id).toBe("b");
    expect(findDoc(docs, "nope")).toBeUndefined();
    expect(nameTaken(docs, "GIT tab")?.id).toBe("b");
    expect(nameTaken(docs, "Git tab", "b")).toBeUndefined();
  });
});

describe("the folder tree", () => {
  const docs = [doc("1", "Design"), doc("2", "Wiki plugin", "plugins/specs"), doc("3", "Files", "plugins"), doc("4", "Restarts", "runner"), doc("5", "Manifest", "plugins")];
  const tree = docTree(docs);

  it("files pages in folders by name, pages in listing order", () => {
    expect(tree.items.map((d) => d.name)).toEqual(["Design"]);
    expect(tree.folders.map((f) => f.name)).toEqual(["plugins", "runner"]);
    const plugins = findFolder(tree, "plugins");
    expect(plugins?.items.map((d) => d.name)).toEqual(["Files", "Manifest"]);
    expect(plugins && countFolderItems(plugins)).toBe(3);
    expect(findFolder(tree, "nope")).toBeUndefined();
    expect(allFolders(tree)).toEqual(["plugins", "plugins/specs", "runner"]);
  });

  it("makes a breadcrumb of a folder", () => {
    expect(crumbs("plugins/specs")).toEqual([
      { name: "plugins", path: "plugins" },
      { name: "specs", path: "plugins/specs" },
    ]);
  });
});

describe("a page's headings", () => {
  it("gives GitHub's anchors, outside code, counting repeats", () => {
    const text = "# Runner\n## The restart button!\n```\n# not a heading\n```\n## Setup\n## Setup\n";
    expect(headings(text).map((h) => h.anchor)).toEqual(["runner", "the-restart-button", "setup", "setup-1"]);
  });

  it("closes a code block only on a bare fence: one with an info string is its text", () => {
    const text = "```\n# one\n```rust\n# two\n```\n# three\n";
    expect(headings(text).map((h) => h.text)).toEqual(["three"]);
  });

  it("slugs as the shell does: accents kept, spaces one by one, cut at 200, repeats counted", () => {
    const seen = new Map<string, number>();
    expect(headingSlug("  Crème   brûlée & Co_op ", seen)).toBe("crème---brûlée--co_op");
    expect(headingSlug("A".repeat(250), new Map())).toBe("a".repeat(200));
    expect(headingSlug("Setup", seen)).toBe("setup");
    expect(headingSlug("Setup", seen)).toBe("setup-1");
    expect(headingSlug("the-restart-button", new Map())).toBe("the-restart-button");
    expect(headings("## Two words here").map((h) => h.anchor)).toEqual(["two-words-here"]);
  });
});

describe("sources", () => {
  it("are named and linked by kind", () => {
    expect(sourceName({ kind: "url", url: "https://x.dev", title: "Spec" })).toBe("Spec");
    expect(sourceName({ kind: "text", text: `${"a ".repeat(50)}` }, 10)).toBe("a a a a a …");
    expect(sourceHref({ kind: "file", path: "src/main.rs" })).toBe("file:src/main.rs");
    expect(sourceHref({ kind: "url", url: "http://x.dev" })).toBe("http://x.dev");
    expect(sourceHref({ kind: "url", url: "HTTPS://x.dev" })).toBe("HTTPS://x.dev");
    expect(sourceHref({ kind: "url", url: "javascript:alert(1)" })).toBeNull();
    expect(sourceHref({ kind: "text", text: "n" })).toBeNull();
  });
});

describe("the backend's answers", () => {
  it("are checked before they are drawn", () => {
    const summary = { id: "a", name: "A", description: "", dir: "", sources: [{ kind: "file", path: "x" }], page: "p", written: true };
    expect(asListing({ state: "ok", folder: "f", file: "f.json", docs: [summary], orphans: [] })?.state).toBe("ok");
    expect(asListing({ state: "ok", folder: "f", file: "f.json", docs: [], orphans: [] })).toMatchObject({ rewriteLinks: true });
    expect(asListing({ state: "ok", folder: "f", file: "f.json", docs: [], orphans: [], rewriteLinks: false })).toMatchObject({ rewriteLinks: false });
    expect(asListing({ state: "no-folder" })).toEqual({ state: "no-folder" });
    expect(asListing({ state: "ok", folder: "f", file: "f.json", docs: [{ ...summary, sources: [{ kind: "video" }] }], orphans: [] })).toBeNull();
    expect(asRecord({ ...summary, documentation: "# A" })?.documentation).toBe("# A");
    expect(asRecord(summary)).toBeNull();
    expect(asSearchResults({ query: "q", total: 1, hits: [{ id: "a", name: "A", dir: "", field: "name", excerpt: "" }] })?.total).toBe(1);
    expect(asSearchResults({ query: "q", total: 1, hits: [{ id: "a", name: "A", dir: "", field: "body", excerpt: "" }] })).toBeNull();
  });
});
