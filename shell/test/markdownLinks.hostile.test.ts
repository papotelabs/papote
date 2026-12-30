// Markdown and the links in it as a hostile document writes them: schemes in every disguise, `?`
// and bracket floods the link regexes could backtrack on, deep nesting, bidi and control
// characters, Object.prototype names as heading texts and link labels. Each input is read in
// linear time into safe nodes; none becomes a link the shell would follow off this origin.

import { describe, expect, it } from "vitest";
import { callsOf, linearSteps, parserSteps, regexChars, searchedChars } from "./steps";
import { PARSE_BUDGET_MS, parseBudget, parseJob, parsesInline } from "../src/state/markdownJob";
import { linksOf, linkScheme, splitLinks, MAX_LINKS_PER_TEXT } from "../src/state/linkText";
import { MAX_INDENT, MAX_MARKDOWN, documentMarkdown, messageMarkdown, renderableMarkdown, tame, type MdBlock, type MdInline } from "../src/state/markdown";
import { MAX_STRAY_CLOSERS, limitStrayClosers } from "../src/state/markdownGuard";
import { followLocal, headingSlug, localHref, MAX_LOCAL_HREF, normalisedPath, resolveLocal } from "../src/state/markdownLinks";
import { wikiHrefs, wikiLinkOf } from "../src/state/wikiLinks";

const BIDI = "\u202E\u2066\u200F";

/**
 * How long `fn` takes, in ms: for splitLinks's floods alone, whose work is one regular
 * expression's search (TOKEN's matchAll), backtracking inside the engine where no hook can count
 * it (steps.ts's regexChars sees one pass over the text whatever the pattern does). Every other
 * test here counts work.
 */
function timed(fn: () => void): number {
  const start = performance.now();
  fn();
  return performance.now() - start;
}

/** Every inline of `blocks`, depth first, without recursion. */
function allInlines(blocks: readonly MdBlock[]): MdInline[] {
  const out: MdInline[] = [];
  const stack: (MdBlock | MdInline)[] = [...blocks];
  while (stack.length > 0) {
    const n = stack.pop();
    if (n === undefined) break;
    if (["p", "heading", "strong", "em", "del", "link", "quote"].includes(n.t) && "children" in n) stack.push(...(n.children as (MdBlock | MdInline)[]));
    else if (n.t === "list") for (const item of n.items) stack.push(...item.blocks);
    else if (n.t === "table") for (const row of [n.head, ...n.rows]) for (const cell of row) stack.push(...cell);
    if (!["p", "heading", "quote", "list", "table", "pre", "hr"].includes(n.t)) out.push(n as MdInline);
  }
  return out;
}

describe("localHref: what stays in the document", () => {
  it("refuses a scheme however it is dressed, a host, a backslash and a control or C1 character", () => {
    for (const href of [
      "javascript:alert(1)", "JaVaScRiPt:alert(1)", " javascript:alert(1)", "data:text/html,x", "vbscript:x", "file:///etc/passwd",
      "C:\\Windows", "c:/x", "http://evil.example", "mailto:a@b.c", "//evil.example", "///evil.example", "a\\b", "..\\a",
      "a\u0000b", "a\u001fb", "a\u007fb", "a\u0085b", "a\u009fb", "a\tb", "a\nb", "a\rb", "",
      "   ", "x".repeat(MAX_LOCAL_HREF + 1),
    ]) {
      expect(localHref(href), JSON.stringify(href.slice(0, 40))).toBeNull();
    }
  });

  it("keeps a relative path, an anchor, and text with bidi controls as text (they are only drawn escaped)", () => {
    expect(localHref("docs/setup.md#x")).toBe("docs/setup.md#x");
    expect(localHref("  #install  ")).toBe("#install");
    expect(localHref(`a${BIDI}b.md`)).toBe(`a${BIDI}b.md`);
    expect(localHref("%6Aavascript:alert(1)")).toBe("%6Aavascript:alert(1)");
    expect(localHref("x".repeat(MAX_LOCAL_HREF))).toHaveLength(MAX_LOCAL_HREF);
  });
});

describe("resolveLocal and followLocal", () => {
  it("climbs only to the root, and gives no path for a link that climbs past it", () => {
    expect(resolveLocal("../../x.md", "docs/a/README.md")).toEqual({ path: "x.md" });
    expect(resolveLocal("../../../x.md", "docs/a/README.md")).toEqual({});
    expect(resolveLocal("../x.md", undefined)).toEqual({});
    expect(resolveLocal("/../x.md", "a/b.md")).toEqual({});
    expect(resolveLocal("./././x.md", "a/b.md")).toEqual({ path: "a/x.md" });
  });

  it("reads an encoded dot as a dot, bounded by the root, and never hands the view a `..`", () => {
    expect(resolveLocal("%2e%2e/x.md", "a/b.md")).toEqual({ path: "x.md" });
    expect(resolveLocal("%2e%2e/%2e%2e/secret", "a/b.md")).toEqual({});
    expect(resolveLocal("%2E./.%2e/%2e%2E/secret", "a/b/c/d.md")).toEqual({ path: "secret" });
    expect(resolveLocal("%2e/x.md", "a/b.md")).toEqual({ path: "a/x.md" });
    // Decoded once: `%252e%252e` is the name `%2e%2e`, not a step.
    expect(resolveLocal("%252e%252e/x.md", "a/b.md")).toEqual({ path: "a/%2e%2e/x.md" });
  });

  it("gives no path for a segment that decodes to a slash or a backslash", () => {
    expect(resolveLocal("a%2Fb.md", "z.md")).toEqual({});
    expect(resolveLocal("..%2F..%2Fsecret", "a/b.md")).toEqual({});
    expect(resolveLocal("%2e%2e%5C%2e%2e%5Csecret#h", "a/b.md")).toEqual({ anchor: "h" });
  });

  it("keeps a name that is not valid percent-encoding as written", () => {
    expect(resolveLocal("%E0%A4%A.md", "z.md")).toEqual({ path: "%E0%A4%A.md" });
    expect(resolveLocal("x.md#%E0%A4%A", "z.md")).toEqual({ path: "x.md", anchor: "%E0%A4%A" });
  });

  it("drops the query at the first ? and keeps the anchor, with __proto__ names as plain text", () => {
    expect(resolveLocal("x.md?a=b#h", "z.md")).toEqual({ path: "x.md", anchor: "h" });
    expect(resolveLocal("?a=b", "z.md")).toEqual({});
    expect(resolveLocal("__proto__/constructor.md#__proto__", "z.md")).toEqual({ path: "__proto__/constructor.md", anchor: "__proto__" });
    expect(({} as Record<string, unknown>).anchor).toBeUndefined();
  });

  it("takes a million question marks, and a query before a line break, in linear time", () => {
    // Work counted, not timed (steps.ts). The query is cut where a search finds its `?`, never by a
    // pattern: a `.` stops at a line break, so a pattern would try again from each `?`, in one call
    // no count sees into; the first regex call throws before it runs. And the characters searched
    // grow as the text does: an eighth of each flood, then the whole.
    const k = 8;
    const searched = (read: () => void, limit = Infinity): number => {
      let chars = 0;
      callsOf(RegExp.prototype, "exec", () => { chars = searchedChars(read, limit); }, 0);
      return chars;
    };
    for (const [of, size] of [[(n: number) => `x.md${"?".repeat(n)}\u2028y`, 1_000_000], [(n: number) => "?\u2028".repeat(n), 500_000]] as const) {
      const small = searched(() => { followLocal(of(size / k), "z.md"); });
      expect(small).toBeGreaterThan(0);
      const flood = of(size);
      expect(searched(() => { resolveLocal(flood, "z.md"); }, small * linearSteps(k))).toBeLessThanOrEqual(small * linearSteps(k));
      expect(searched(() => { followLocal(flood, "z.md"); }, small * linearSteps(k))).toBeLessThanOrEqual(small * linearSteps(k));
    }
    expect(resolveLocal(`x.md${"?".repeat(1_000_000)}\u2028y`, "z.md")).toEqual({ path: "x.md" });
  });

  it("says a link is here only for the document itself", () => {
    expect(followLocal("#a", "docs/x.md").here).toBe(true);
    expect(followLocal("x.md#a", "docs/x.md").here).toBe(true);
    expect(followLocal("../x.md#a", "docs/x.md").here).toBe(false);
    expect(followLocal("docs/x.md", "docs/x.md").here).toBe(false);
    expect(followLocal("./x.md?q=1#a", "x.md").here).toBe(true);
    expect(followLocal("y.md", "x.md").here).toBe(false);
    expect(followLocal("y.md", undefined).here).toBe(false);
    expect(normalisedPath("./a//./b/")).toBe("a/b");
  });
});

describe("headingSlug: anchors from hostile headings", () => {
  it("counts equal headings without touching Object.prototype names", () => {
    const seen = new Map<string, number>();
    expect(headingSlug("__proto__", seen)).toBe("__proto__");
    expect(headingSlug("__proto__", seen)).toBe("__proto__-1");
    expect(headingSlug("constructor", seen)).toBe("constructor");
    expect(headingSlug("Constructor", seen)).toBe("constructor-1");
    expect(headingSlug("toString", seen)).toBe("tostring");
    expect(({} as Record<string, unknown>).constructor).toBe(Object);
  });

  it("drops punctuation, bidi and control characters, and cuts a huge heading to 200", () => {
    expect(headingSlug(`a${BIDI}b\u0007 c<script>`, new Map())).toBe("ab-cscript");
    expect(headingSlug("x".repeat(1_000_000), new Map())).toHaveLength(200);
    expect(headingSlug(" ".repeat(1000), new Map())).toBe("");
  });
});

describe("documentMarkdown and messageMarkdown: hostile links", () => {
  const links = (blocks: MdBlock[]) => allInlines(blocks).filter((n): n is Extract<MdInline, { t: "link" }> => n.t === "link");

  it("opens only https and local links, whatever the scheme looks like", () => {
    const text = [
      "[a](javascript:alert(1))", "[b](JAVASCRIPT:x)", "[c](java&#x73;cript:x)", "[d](data:text/html;base64,AAAA)", "[e](vbscript:x)",
      "[f](http://plain.example)", "[g](https://ok.example/p)", "[h](docs/a.md)", "[i](#frag)", "[j](//evil.example/x)", "[k](\\\\evil\\share)",
      "<javascript:alert(1)>", "<https://auto.example>", "[l](<javascript:alert(1)>)", "[m](%6Aavascript:alert(1))", "[n](  javascript:alert(1))",
    ].join("\n\n");
    const found = links(documentMarkdown(text));
    for (const l of found) {
      expect(l.kind === "external" ? /^https:\/\//.test(l.href) : !/^[a-z][a-z0-9+.-]*:/i.test(l.href) && !l.href.startsWith("//") && !l.href.includes("\\")).toBe(true);
    }
    expect(found.map((l) => l.href)).toEqual(expect.arrayContaining(["https://ok.example/p", "docs/a.md", "#frag", "https://auto.example/"]));
    expect(found.some((l) => /javascript|data:|vbscript|http:\/\//i.test(l.href))).toBe(false);
  });

  it("draws no chip for a scheme a browser runs or reads inline in a document with wikiLinks, however it is dressed", () => {
    // `wikiLinks` makes `[words](scheme:x)` a chip for a plugin's scheme only (state/linkText.ts's chipLink).
    const hostile = [
      "[a](javascript:alert(1))", "[b](JAVASCRIPT:x)", "[c](java&#x73;cript:x)", "[d](data:text/html;base64,AAAA)", "[e](vbscript:x)",
      "[f](blob:https://evil.example/1)", "[g](  javascript:alert(1))", "[h](<javascript:alert(1)>)", "[i](java&#9;script:x)", "[j](&#106;avascript:x)",
      "<javascript:alert(1)>", "<data:text/html,x>", "[k][ref]", "[l](http://plain.example)", "[m](mailto:a@b.c)", "[n](papote:files)",
      `[o](file:${"a".repeat(3000)})`, "[[javascript:alert(1)]]", "[[data:x|label]]",
    ].join("\n\n");
    const blocks = documentMarkdown(`${hostile}\n\n[ref]: javascript:alert(1)`, 0, true);
    expect(wikiHrefs(blocks)).toEqual([]);
    expect(links(blocks)).toEqual([]);
    // A control character written as an entity never reaches a chip's link: the parser replaced it before.
    const tamed = wikiHrefs(documentMarkdown("[p](file:a&#7;b) [q](file:a&#0;b)", 0, true));
    expect(tamed.join("").length).toBeGreaterThan(0);
    expect(tamed.join("")).not.toMatch(/\p{Cc}/u);
    // The link a chip would resolve is refused again where it is drawn (Markdown.tsx's wikiLinkOf).
    for (const href of ["javascript:alert(1)", "JavaScript:x", "data:text/html,x", "vbscript:x", "blob:x", "http://x.example", "mailto:a@b.c"]) {
      expect(wikiLinkOf(href, "wiki"), href).toBeNull();
    }
    // A plugin's scheme beside them is still a chip, and only it.
    const mixed = documentMarkdown("[a](javascript:alert(1)) [ok](file:src/a.rs) [b](data:x)", 0, true);
    expect(wikiHrefs(mixed)).toEqual(["file:src/a.rs"]);
    expect(links(mixed)).toEqual([]);
  });

  it("makes a reply's relative and plain-http links text, and a plugin's link a chip", () => {
    const blocks = messageMarkdown("[a](docs/x.md) [b](http://x.example) [c](file:src/main.rs) [[file:src/a.rs]]");
    expect(links(blocks)).toHaveLength(0);
    const wiki = allInlines(blocks).filter((n) => n.t === "wiki");
    expect(wiki.length).toBeGreaterThanOrEqual(1);
  });

  it("reads closing brackets, stray or before a parenthesis, in linear time", () => {
    // The parser looks back over the whole paragraph for each `]` with no `[`: untamed, that is quadratic.
    // Eight times the text must take about eight times the parser's steps, not sixty-four: 1,000 to
    // 8,000 characters, under a store page's MAX_MARKDOWN and twenty times MAX_STRAY_CLOSERS and
    // more. Steps, not time (steps.ts): untamed, a flood in one paragraph takes about 64 times the
    // steps. The large read is counted alone (compare: false): checked twice, the count took 4 s
    // for the 1.9 s of parsing at twice these sizes.
    const k = 8;
    for (const unit of ["]", "](", "]]", "]\n", "](\n\n"]) {
      const of = (n: number) => unit.repeat(Math.ceil(n / unit.length));
      for (const [name, read] of [["document", (text: string) => documentMarkdown(text, 0, true)], ["store", renderableMarkdown]] as const) {
        const small = parserSteps(() => read(of(1000)));
        const large = parserSteps(() => read(of(1000 * k).slice(0, MAX_MARKDOWN)), { compare: false });
        expect(small, `${name} ${JSON.stringify(unit)}`).toBeGreaterThan(0);
        expect(large, `${name} ${JSON.stringify(unit)}`).toBeLessThanOrEqual(small * linearSteps(k));
      }
    }
  }, 60_000);

  it("reads long runs of unbalanced openers, ticks and tags in linear time", () => {
    // Steps, not time (steps.ts): a cap of 2.5 s on 60,000 characters failed under load with
    // coverage (5.1 s). 1,000 to 8,000 characters take 8 times the steps, or the same once tamed.
    const k = 8;
    for (const unit of ["[", "[[", "`", "[[a|", "![", "<", "> - ", "- ", "# "]) {
      const of = (n: number) => unit.repeat(Math.ceil(n / unit.length));
      const small = parserSteps(() => documentMarkdown(of(1000), 0, true));
      const large = parserSteps(() => documentMarkdown(of(1000 * k), 0, true), { compare: false });
      expect(small, JSON.stringify(unit)).toBeGreaterThan(0);
      expect(large, JSON.stringify(unit)).toBeLessThanOrEqual(small * linearSteps(k));
    }
  }, 30_000);

  it("sends the constructs the parser is mildly quadratic on to a worker with a budget, and still reads them", () => {
    // How long they take is not the claim (it depends on the machine, and micromark is quadratic here);
    // that the page does not parse them itself is, and that the budget stays finite. The pool's
    // termination past the budget is covered in markdownPool.test.ts. The read is of a quarter of
    // the page, itself a worker's: the whole page's five took 5.4 s here and 19 to 53 s under load
    // with coverage, against a quarter's 0.6 s.
    for (const unit of ["[a](", "*_", "[a][", "[^a", "[a](<"]) {
      const text = unit.repeat(Math.ceil(MAX_MARKDOWN / unit.length));
      const job = { kind: "store" as const, text, aboutImages: [] };
      expect(parsesInline(text), JSON.stringify(unit)).toBe(false);
      expect(parseBudget(job), JSON.stringify(unit)).toBeLessThanOrEqual(PARSE_BUDGET_MS + 4 * 20);
      const quarter = text.slice(0, MAX_MARKDOWN / 4);
      expect(parsesInline(quarter), JSON.stringify(unit)).toBe(false);
      expect(parseJob({ ...job, text: quarter }).length, JSON.stringify(unit)).toBeGreaterThan(0);
    }
  }, 60_000);

  it("escapes a stray ] only past the budget, and only where no [ is open", () => {
    expect(limitStrayClosers("[a](b) [c] ]")).toBe("[a](b) [c] ]");
    expect(limitStrayClosers("]".repeat(MAX_STRAY_CLOSERS))).toBe("]".repeat(MAX_STRAY_CLOSERS));
    expect(limitStrayClosers("]".repeat(MAX_STRAY_CLOSERS + 2))).toBe("]".repeat(MAX_STRAY_CLOSERS) + "\\]\\]");
    // A blank line is a new paragraph; an escaped bracket is no bracket; balanced pairs cost nothing.
    const paragraphs = Array.from({ length: 200 }, () => "]".repeat(MAX_STRAY_CLOSERS)).join("\n\n");
    expect(limitStrayClosers(paragraphs)).toBe(paragraphs);
    expect(limitStrayClosers("\\]".repeat(1000))).toBe("\\]".repeat(1000));
    const balanced = "[a](b) ".repeat(50_000);
    expect(limitStrayClosers(balanced)).toBe(balanced);
    expect(limitStrayClosers("[".repeat(MAX_STRAY_CLOSERS + 5) + "]".repeat(MAX_STRAY_CLOSERS + 5))).toContain("[");
  });

  it("keeps a table of a million cells to its column cap, and a document of deep quotes and lists to its depth", () => {
    const wide = `${"|a".repeat(5000)}|\n${"|-".repeat(5000)}|\n${"|b".repeat(5000)}|`;
    const table = documentMarkdown(wide).find((b) => b.t === "table");
    expect(table?.t === "table" ? table.head.length : 0).toBeLessThanOrEqual(64);
    // The parser's steps, not time (steps.ts): an eighth of the nesting, then the whole. Untamed,
    // eight times the nesting takes about 50 times the token reads; the large read stops at its budget.
    const deep = (n: number) => `${"> ".repeat(n)}x\n\n${"- ".repeat(n)}y`;
    const k = 8;
    const steps = parserSteps(() => documentMarkdown(deep(5000 / k))) * linearSteps(k);
    expect(steps).toBeGreaterThan(0);
    expect(parserSteps(() => documentMarkdown(deep(5000)), { compare: false, limit: steps })).toBeLessThanOrEqual(steps);
  });

  it("shows raw HTML, bidi and control characters as text, never as elements", () => {
    const blocks = renderableMarkdown(`<img src=x onerror=alert(1)> ${BIDI} \u0007 <!-- c -->`);
    const nodes = allInlines(blocks);
    expect(nodes.every((n) => ["text", "code", "break"].includes(n.t))).toBe(true);
    expect(nodes.map((n) => (n.t === "text" ? n.value : "")).join("")).toContain("<img src=x onerror=alert(1)>");
  });

  it("tames a line that is nothing but markers, and leaves ordinary text as it is", () => {
    expect(tame("> ".repeat(100_000)).length).toBeLessThan(200);
    expect(tame("*".repeat(100_000))).toHaveLength(24);
    expect(tame("a *b* - c\n> d")).toBe("a *b* - c\n> d");
    // Characters regexes read (steps.ts), not time. The text is cut at MAX_MARKDOWN before anything
    // reads it, and its indentation is read in one pass: at most twice what is kept, where a text
    // read whole reads 25 times that and a pass started again from each tab some 10,000 times. The
    // read stops at its budget.
    let tamed = "";
    expect(regexChars(() => { tamed = tame(`${"\t".repeat(500_000)}x`); }, 2 * MAX_MARKDOWN)).toBeLessThanOrEqual(2 * MAX_MARKDOWN);
    expect(tamed).toBe(" ".repeat(MAX_INDENT));
  });
});

describe("splitLinks and linksOf: floods", () => {
  it("makes at most MAX_LINKS_PER_TEXT links of a text of a hundred thousand", () => {
    const text = "[[file:a]] ".repeat(100_000);
    const out = splitLinks(text);
    expect(out.filter((s) => s.t === "link")).toHaveLength(MAX_LINKS_PER_TEXT);
    expect(out.map((s) => (s.t === "text" ? s.value : "[[]]")).join("").length).toBeGreaterThan(0);
  });

  it("scans a text of open brackets, targets without their end, and tick runs in linear time", () => {
    const floods = ["[[".repeat(200_000), "[[a".repeat(100_000), "[a](".repeat(100_000), `[[${"a".repeat(1_000_000)}`, "`".repeat(500_000), "`a".repeat(200_000), "``a`".repeat(100_000), `[x](${"y".repeat(1_000_000)}`];
    for (const flood of floods) expect(timed(() => splitLinks(flood)), flood.slice(0, 8)).toBeLessThan(1500);
  });

  it("refuses a link past 2048, with a control character, with a scheme the web owns, or in code", () => {
    expect(splitLinks(`[[file:${"a".repeat(2050)}]]`).every((s) => s.t === "text")).toBe(true);
    expect(splitLinks("[[file:a\u0007b]]").every((s) => s.t === "text")).toBe(true);
    // A scheme no plugin owns is still a candidate: the server answers "no owner" and the shell shows that, it never follows the text.
    expect(linksOf(["[[https://x.example]]", "`[[file:a]]`", "[[file:a]]", "[[mailto:a@b.c]]"])).toEqual(["file:a"]);
  });

  it("names a scheme only for a plugin to own, in lowercase, never an Object.prototype name's property", () => {
    expect(linkScheme("File:src/a.rs")).toBe("file");
    expect(linkScheme("constructor:x")).toBe("constructor");
    expect(linkScheme("a:")).toBeNull();
    expect(linkScheme("1a:x")).toBeNull();
    expect(linkScheme(`${"a".repeat(33)}:x`)).toBeNull();
    expect(linkScheme("http:x")).toBeNull();
    expect(linkScheme("papote:x")).toBeNull();
  });
});

describe("wikiHrefs and wikiLinkOf", () => {
  it("collects hrefs of a hundred-thousand-deep nest without a stack overflow", () => {
    const nest = { t: "p", children: [] as MdInline[] } as MdBlock & { children: MdInline[] };
    let node: MdInline = { t: "wiki", href: "file:deep", label: null };
    for (let i = 0; i < 100_000; i++) node = { t: "em", children: [node] };
    nest.children.push(node);
    let quote: MdBlock = nest;
    for (let i = 0; i < 100_000; i++) quote = { t: "quote", children: [quote] };
    expect(wikiHrefs([quote])).toEqual(["file:deep"]);
  });

  it("lists each href once, in reading order, over tables, lists and the same link repeated", () => {
    const wiki = (href: string): MdInline => ({ t: "wiki", href, label: null });
    const blocks: MdBlock[] = [
      { t: "p", children: [wiki("a:1"), wiki("a:2"), wiki("a:1")] },
      { t: "list", ordered: false, start: null, items: [{ checked: null, blocks: [{ t: "p", children: [wiki("a:3")] }] }, { checked: null, blocks: [{ t: "p", children: [wiki("a:2")] }] }] },
      { t: "table", align: [null], head: [[wiki("a:4")]], rows: [[[wiki("a:5")]]] },
      { t: "quote", children: [{ t: "heading", level: 2, slug: "", children: [wiki("a:6")] }] },
    ];
    expect(wikiHrefs(blocks)).toEqual(["a:1", "a:2", "a:3", "a:4", "a:5", "a:6"]);
    expect(wikiHrefs([])).toEqual([]);
  });

  it("resolves a scheme-less href through the plugin's scheme only when it holds no scheme of its own", () => {
    expect(wikiLinkOf("src/a.rs", "file")).toBe("file:src/a.rs");
    expect(wikiLinkOf("src/a.rs", null)).toBeNull();
    // A browser's own scheme is no plugin's (linkText.ts), nor put under the plugin's.
    expect(wikiLinkOf("javascript:alert(1)", "file")).toBeNull();
    expect(wikiLinkOf("a b", "file")).toBe("file:a b");
    expect(wikiLinkOf("file:a", null)).toBe("file:a");
    expect(wikiLinkOf("x".repeat(3000), "file")).toBeNull();
  });
});
