// Hostile data in the views' logic: Markdown built to slow a regex, page names and folders that
// are properties of every object, links, and answers that are not what the backend sends.

import { afterEach, describe, expect, it } from "vitest";
import { asListing, asRecord, asSearchResults, asSource, asSummary, type DocSummary } from "../shared/types.ts";
import { allFolders, countFolderItems, crumbs, findFolder, folderPath } from "@papote/plugin/view";
import { docTree, findDoc, headings, nameTaken, pagePath, routeOf, sourceHref, sourceName, sourceText } from "../views/model.ts";
import { headingSlug } from "../views/slug.ts";
import { words } from "../views/strings.ts";

/** Runs `f`, which fails the test when it takes longer than `ms`: the check for super-linear work. */
function within<T>(ms: number, f: () => T): T {
  const start = performance.now();
  const result = f();
  expect(performance.now() - start).toBeLessThan(ms);
  return result;
}

const summary = (more: Partial<DocSummary>): DocSummary => ({ id: "a", name: "A", description: "", dir: "", sources: [], page: "wiki/a.md", written: true, ...more });

afterEach(() => {
  expect(({} as Record<string, unknown>).polluted).toBeUndefined();
});

describe("headings of hostile Markdown", () => {
  it("read a heading line with a long run of spaces or # in linear time", () => {
    const lines = [
      `# ${" ".repeat(200_000)}x${" ".repeat(200_000)}`,
      `# ${"#".repeat(200_000)}x${"#".repeat(200_000)}`,
      `# x ${"# ".repeat(100_000)}`,
      `#${" ".repeat(200_000)}`,
      "#".repeat(200_000),
      `# a${" ".repeat(100_000)}b`,
      `   ${"#".repeat(6)}${"\t".repeat(100_000)}t${"\t".repeat(100_000)}`,
    ];
    const found = within(1500, () => lines.map((line) => headings(line)));
    expect(found[0]?.[0]?.text).toBe("x");
    expect(found[1]?.[0]?.text).toBe(`${"#".repeat(200_000)}x`);
    expect(found[4]).toEqual([]);
  });

  it("keep their meaning on the usual forms", () => {
    expect(headings("# One\n## Two ##\n###   Three   \n####### no\n#nospace\n    # code\n# \n#\n")).toEqual([
      { level: 1, text: "One", anchor: "one" },
      { level: 2, text: "Two", anchor: "two" },
      { level: 3, text: "Three", anchor: "three" },
      { level: 1, text: "", anchor: "" },
    ]);
  });

  it("skip fenced code however the fences are nested or unclosed", () => {
    expect(headings("```\n# in\n```\n# out")).toHaveLength(1);
    expect(headings("```\n# in\n~~~\n# in\n```\n# out")).toHaveLength(1);
    expect(headings("````\n```\n# in\n````\n# out")).toHaveLength(1);
    expect(headings("```\n# never closed\n")).toHaveLength(0);
    within(1500, () => headings("```\n".repeat(100_000) + "# x"));
  });

  it("read a document of a million lines in bounded time", () => {
    within(3000, () => headings("# heading\ntext\n".repeat(500_000)));
  });

  it("number repeated headings, including those named like prototype properties", () => {
    const text = "# __proto__\n# __proto__\n# constructor\n# constructor\n# toString";
    expect(headings(text).map((h) => h.anchor)).toEqual(["__proto__", "__proto__-1", "constructor", "constructor-1", "tostring"]);
  });

  it("slug a text of any length, markup and bidi marks", () => {
    expect(headingSlug("A \u202E<b>x</b> & ü  日本", new Map())).toBe("a-bxb--ü--日本");
    expect(within(500, () => headingSlug("é".repeat(1_000_000), new Map()))).toHaveLength(200);
  });
});

describe("names and folders that are properties of every object", () => {
  it("are pages, folders and routes like any other", () => {
    const names = ["__proto__", "constructor", "toString", "hasOwnProperty", "valueOf"];
    const docs = names.map((name, i) => summary({ id: `id${i}`, name, dir: names[(i + 1) % names.length] as string }));
    const tree = docTree(docs);
    expect(countFolderItems(tree)).toBe(5);
    expect(allFolders(tree)).toHaveLength(5);
    for (const name of names) {
      expect(findFolder(tree, name)?.name).toBe(name);
      expect(findDoc(docs, name)?.name).toBe(name);
      expect(findDoc(docs, name.toUpperCase())?.name).toBe(name);
      expect(nameTaken(docs, name)?.name).toBe(name);
      expect(routeOf(pagePath(name))).toEqual({ kind: "page", ref: name, heading: null });
      expect(routeOf(folderPath(name))).toEqual({ kind: "listing", folder: name });
    }
    expect(findDoc(docs, "nothing")).toBeUndefined();
    expect(findFolder(tree, "__proto__/__proto__")).toBeUndefined();
  });

  it("route any path without throwing", () => {
    for (const path of [[], [""], [" "], ["~folder"], ["~folder", "", "a"], ["a", "", "b"], ["\u0000"], ["%2e%2e", ".."], ["a".repeat(100_000)]]) {
      const route = routeOf(path);
      expect(route.kind === "listing" || route.kind === "page").toBe(true);
    }
  });
});

describe("a deep or wide tree of folders", () => {
  it("builds, counts and lists a folder as deep as the backend allows (a folder is at most 500 characters)", () => {
    const dir = Array.from({ length: 250 }, () => "d").join("/");
    const tree = within(3000, () => docTree([summary({ dir })]));
    expect(countFolderItems(tree)).toBe(1);
    expect(within(3000, () => allFolders(tree))).toHaveLength(250);
    expect(findFolder(tree, dir)?.items).toHaveLength(1);
  });

  it("builds a tree of five thousand folders at one level", () => {
    const docs = Array.from({ length: 5000 }, (_, i) => summary({ id: `i${i}`, name: `n${i}`, dir: `f${i}` }));
    const tree = within(3000, () => docTree(docs));
    expect(tree.folders).toHaveLength(5000);
  });

  it("names the crumbs of a long path in bounded time", () => {
    const path = Array.from({ length: 5000 }, (_, i) => `d${i}`).join("/");
    expect(within(3000, () => crumbs(path))).toHaveLength(5000);
  });
});

describe("sources", () => {
  it("open only a file in Files and an http(s) address", () => {
    for (const url of ["javascript:alert(1)", "JAVASCRIPT:x", "data:text/html,x", "file:///etc/passwd", "ftp://x", "//x", "http//x", " https://x", "\u0000https://x", "httpss://x"]) {
      expect(sourceHref({ kind: "url", url })).toBeNull();
    }
    expect(sourceHref({ kind: "url", url: "HTTPS://example.test" })).toBe("HTTPS://example.test");
    expect(sourceHref({ kind: "text", text: "http://x" })).toBeNull();
  });

  it("name a huge text, a title of spaces and a path of marks", () => {
    expect(within(500, () => sourceName({ kind: "text", text: `${" ".repeat(500_000)}x${" ".repeat(500_000)}` }))).toBe("x");
    expect(sourceName({ kind: "url", url: "https://x", title: "   " })).toBe("   ");
    expect(sourceName({ kind: "file", path: "\u202E.rs" })).toBe("\u202E.rs");
    expect(sourceText({ kind: "text", text: "__proto__" })).toBe("__proto__");
  });
});

describe("the checks on the answers of the backend", () => {
  const hostile: unknown[] = [
    undefined,
    null,
    0,
    Number.NaN,
    "",
    "__proto__",
    [],
    [[]],
    {},
    { state: "ok" },
    { state: "ok", folder: 1, file: 2, docs: {}, orphans: 5 },
    { state: "ok", folder: "f", file: "g", docs: [null], orphans: [] },
    { state: "ok", folder: "f", file: "g", docs: [], orphans: [{ page: 1 }] },
    { kind: "url", url: 5 },
    { kind: "__proto__" },
    { kind: "file", path: { toString: 1 } },
    JSON.parse('{"__proto__":{"polluted":true},"id":"a","name":"n","description":"","dir":"","page":"p","written":true,"sources":[{"__proto__":{"polluted":true},"kind":"text","text":"t"}],"documentation":"d"}'),
    JSON.parse('{"query":"q","total":1,"hits":[{"__proto__":{"polluted":true},"id":"a","name":"n","dir":"","field":"__proto__","excerpt":"e"}]}'),
  ];

  it("never throw, and give an object or null, for any shape", () => {
    for (const v of hostile) {
      for (const check of [asSource, asSummary, asRecord, asListing, asSearchResults]) {
        const result = check(v);
        expect(result === null || typeof result === "object").toBe(true);
      }
    }
  });

  it("refuse a search hit whose field is a property of every object", () => {
    const hit = { id: "a", name: "n", dir: "", excerpt: "e" };
    for (const field of ["__proto__", "constructor", "toString", "name "]) {
      expect(asSearchResults({ query: "q", total: 1, hits: [{ ...hit, field }] })).toBeNull();
    }
    expect(asSearchResults({ query: "q", total: 1, hits: [{ ...hit, field: "name" }] })?.hits).toHaveLength(1);
  });

  it("read a list of a hundred thousand pages in bounded time", () => {
    const docs = Array.from({ length: 100_000 }, (_, i) => ({ id: `i${i}`, name: `n${i}`, description: "", dir: "", sources: [], page: `wiki/${i}.md`, written: true }));
    within(3000, () => asListing({ state: "ok", folder: "f", file: "g", docs, orphans: [] }));
  });
});

describe("words", () => {
  const w = words("en");

  it("do not read a placeholder from the prototype, nor expand one inside a value", () => {
    const filled = w.t("paneFooter", { counts: "{folder}{constructor}{toString}", folder: "{counts}" });
    expect(filled).toContain("{folder}{constructor}{toString}");
    expect(filled).not.toContain("function");
  });

  it("fill huge values in linear time", () => {
    within(2000, () => w.t("paneFooter", { counts: "{folder}".repeat(100_000), folder: "x" }));
  });
});
