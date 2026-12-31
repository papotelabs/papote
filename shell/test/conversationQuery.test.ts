// The conversation list's search query (state/conversationQuery.ts): the pattern matcher (`*`, the
// whole text, nothing else special: a `?` is a question mark), the fields (`title:`, `tag:`,
// `agent:`, `status:`), and how they combine with the plain words.

import type { Conversation } from "@bindings/Conversation";
import { describe, expect, it } from "vitest";
import { searchGroups } from "../src/state/conversationFilter";
import { OUTSIDE_LABEL, type ConversationGroup } from "../src/state/conversationGroups";
import { fieldOf, globMatch, hasWildcard, parseQuery, queryEmpty, statesNamed } from "../src/state/conversationQuery";

describe("fieldOf", () => {
  it("splits lower-case letters, a colon and at least one character", () => {
    expect(fieldOf("tag:ui")).toEqual(["tag:ui", "tag", "ui"]);
    expect(fieldOf("title:a:b c\nd")).toEqual(["title:a:b c\nd", "title", "a:b c\nd"]);
    expect(fieldOf("a::")).toEqual(["a::", "a", ":"]);
  });

  it("refuses a name that is empty or not only lower-case letters, and an empty value", () => {
    for (const text of ["", ":x", "tag:", "tag", "Tag:x", "git-hub:x", "t1:x", "#tag:x", "1:x"]) expect(fieldOf(text), text).toBeNull();
  });

  it("reads a long run of letters without a colon in linear time", () => {
    expect(fieldOf("a".repeat(100_000))).toBeNull();
  });
});

function conv(id: string, over: Partial<Conversation> = {}): Conversation {
  return {
    id, workspace: null, title: id, state: "your-turn", agent: "assistant", provider: "anthropic", model: "claude-haiku",
    effort: null, costMicros: 0, createdAt: 0, updatedAt: 0, tags: [], approvalMode: "ask-large", messageCount: 0, modelChosen: false, effortChosen: false,
    ...over,
  };
}

const rows = [
  conv("a", { title: "Make the tags a small pill", tags: ["ui", "pill"], state: "working", agent: "ts-engineer" }),
  conv("b", { title: "Résumé of the week", tags: ["report"], state: "done", agent: "weekly-report" }),
  conv("c", { title: "Pill", tags: ["ui", "github-org:issue-12"], state: "needs-you" }),
  conv("d", { title: "What is 2+2? (a.b)*", tags: ["pillbox"], state: "ended" }),
  conv("e", { title: "", tags: [], state: "your-turn", model: "pill-model" }),
];
const groups: ConversationGroup[] = [{ slug: null, name: OUTSIDE_LABEL, rows }];
const label = (agent: string) => (agent === "assistant" ? "Assistant" : agent === "ts-engineer" ? "TypeScript engineer" : agent);
const found = (query: string) => searchGroups(groups, query, label).flatMap((g) => g.rows.map((c) => c.id));

describe("the pattern matcher", () => {
  it("matches the whole text: * is any run", () => {
    expect(globMatch("*pill*", "a small pill")).toBe(true);
    expect(globMatch("pill", "a small pill")).toBe(false);
    expect(globMatch("*pill", "a small pill")).toBe(true);
    expect(globMatch("pill*", "a small pill")).toBe(false);
    expect(globMatch("a*l", "a small pill")).toBe(true);
    expect(globMatch("*", "")).toBe(true);
    expect(globMatch("**", "x")).toBe(true);
    expect(globMatch("", "")).toBe(true);
    expect(globMatch("", "x")).toBe(false);
    expect(globMatch("a*b*c", "a-b-b-c")).toBe(true);
    expect(globMatch("a*b*c", "a-b-b")).toBe(false);
  });

  it("takes a ? as a question mark, never as any character", () => {
    expect(globMatch("p?ll", "pill")).toBe(false);
    expect(globMatch("p?ll", "p?ll")).toBe(true);
    expect(globMatch("?", "x")).toBe(false);
    expect(globMatch("?", "")).toBe(false);
    expect(globMatch("?", "?")).toBe(true);
    expect(globMatch("*what?*", "so what? ship it")).toBe(true);
    expect(globMatch("*what?*", "whatever works")).toBe(false);
    expect(globMatch("*?", "so what?")).toBe(true);
    expect(globMatch("*?", "so what")).toBe(false);
  });

  it("matches a character outside the basic plane", () => {
    expect(globMatch("a*b", "a💥b")).toBe(true);
    expect(globMatch("💥*", "💥 boom")).toBe(true);
    expect(globMatch("*💥", "boom 🎉")).toBe(false);
  });

  it("takes every other character as itself, a regular expression's too", () => {
    expect(globMatch("a.c", "abc")).toBe(false);
    expect(globMatch("a.c", "a.c")).toBe(true);
    expect(globMatch("(a+)+$", "(a+)+$")).toBe(true);
    expect(globMatch("(a+)+$", "aaa")).toBe(false);
    expect(globMatch("[a-z]*", "[a-z] and more")).toBe(true);
    expect(globMatch("[a-z]*", "abc")).toBe(false);
    expect(globMatch("^x$", "x")).toBe(false);
    expect(globMatch("a\\*", "a\\ then")).toBe(true);
    expect(globMatch("a|b", "a")).toBe(false);
    expect(globMatch("x{2}", "xx")).toBe(false);
    // A * of the text is a character like another, whatever the pattern's own does.
    expect(globMatch("*a", "**a")).toBe(true);
    expect(globMatch("x*a", "**a")).toBe(false);
  });

  it("stays quick on a pattern made to backtrack", () => {
    const started = performance.now();
    expect(globMatch(`${"*a".repeat(30)}*b`, "a".repeat(5000))).toBe(false);
    expect(performance.now() - started).toBeLessThan(2000);
  });

  it("knows a pattern by its *, and by nothing else", () => {
    expect([hasWildcard("a*"), hasWildcard("a?"), hasWildcard("a.+")]).toEqual([true, false, false]);
  });
});

describe("a query with *", () => {
  it("is a pattern for the title alone, whatever the case and accents", () => {
    // "pill" is in a tag of d and the model of e, and a plain word finds them; the pattern does not.
    expect(found("pill")).toEqual(["a", "c", "d", "e"]);
    expect(found("*pill*")).toEqual(["a", "c"]);
    expect(found("*PILL")).toEqual(["a", "c"]);
    expect(found("pill*")).toEqual(["c"]);
    expect(found("r*sum*")).toEqual(["b"]);
    expect(found("RÉSUMÉ*")).toEqual(["b"]);
    expect(found("*")).toEqual(["a", "b", "c", "d", "e"]);
  });

  it("is one pattern, spaces and all, and keeps what a regular expression would read", () => {
    expect(found("*small pill")).toEqual(["a"]);
    expect(found("make   the*")).toEqual(["a"]);
    expect(found("*2+2? (a.b)*")).toEqual(["d"]);
    expect(found("*(a.b)\\*")).toEqual([]);
    expect(found("*(a.b)*")).toEqual(["d"]);
    expect(found(".*")).toEqual([]);
  });
});

describe("a ? in a query", () => {
  const asked = [
    conv("q", { title: "So what? Ship it", tags: ["why?"], agent: "who?" }),
    conv("w", { title: "Whatever works", tags: ["whys"], agent: "whom" }),
    conv("x", { title: "What", tags: [] }),
  ];
  const among = (query: string) =>
    searchGroups([{ slug: null, name: OUTSIDE_LABEL, rows: asked }], query, label).flatMap((g) => g.rows.map((c) => c.id));

  it("is a question mark in the plain words, which stay plain words", () => {
    expect(parseQuery("what?")).toEqual({ words: ["what?"], title: [], tags: [], agents: [], states: [] });
    expect(among("what")).toEqual(["q", "w", "x"]);
    expect(among("what?")).toEqual(["q"]);
    expect(among("WHAT? ship")).toEqual(["q"]);
    expect(among("wha?")).toEqual([]);
    expect(among("????")).toEqual([]);
    // The tag and the agent hold one too: a plain word looks in every field.
    expect(among("why?")).toEqual(["q"]);
    expect(among("who?")).toEqual(["q"]);
    // Rows of the other tests: "p?ll" no longer reads as "pill", and "2+2?" is found as written.
    expect(found("p?ll")).toEqual([]);
    expect(found("2+2?")).toEqual(["d"]);
  });

  it("is itself inside a * pattern", () => {
    expect(among("*what*")).toEqual(["q", "w", "x"]);
    expect(among("*what?*")).toEqual(["q"]);
    expect(among("so what?*")).toEqual(["q"]);
    expect(among("what?*")).toEqual([]);
    expect(among("*wha?*")).toEqual([]);
    expect(among("?*")).toEqual([]);
    expect(found("r?sum?*")).toEqual([]);
    expect(found("*2+2? (a.b)?")).toEqual([]);
  });

  it("is itself in title:, tag: and agent:", () => {
    expect(among("title:what?")).toEqual(["q"]);
    expect(among("title:wha?")).toEqual([]);
    expect(among("title:*what?*")).toEqual(["q"]);
    expect(among('title:"so what? *"')).toEqual(["q"]);
    expect(among("tag:why?")).toEqual(["q"]);
    expect(among("tag:why*")).toEqual(["q", "w"]);
    expect(among("tag:wh??")).toEqual([]);
    expect(among("tag:*y?")).toEqual(["q"]);
    expect(among("agent:who?")).toEqual(["q"]);
    expect(among("agent:who*")).toEqual(["q", "w"]);
    expect(among("agent:wh??")).toEqual([]);
    expect(among("agent:*o?")).toEqual(["q"]);
  });
});

describe("a field", () => {
  it("title: looks in the title alone, as a part of it or as a pattern", () => {
    expect(found("title:pill")).toEqual(["a", "c"]);
    expect(found("title:pill*")).toEqual(["c"]);
    expect(found("TITLE:Resume")).toEqual(["b"]);
    expect(found('title:"small pill"')).toEqual(["a"]);
    expect(found('title:"make * pill"')).toEqual(["a"]);
    expect(parseQuery('title:"  two   words "').title).toEqual(["two words"]);
  });

  it("tag: looks in the tags alone, and a # before the tag is dropped", () => {
    expect(found("tag:pill")).toEqual(["a", "d"]);
    expect(found("tag:pill?")).toEqual([]);
    expect(found("tag:pill*")).toEqual(["a", "d"]);
    expect(found("tag:#ui")).toEqual(["a", "c"]);
    expect(found("tag:UI tag:pill")).toEqual(["a"]);
    expect(found("tag:github-org:*")).toEqual(["c"]);
    expect(found("tag:week")).toEqual([]);
  });

  it("agent: looks in the agent's id and label", () => {
    expect(found("agent:typescript")).toEqual(["a"]);
    expect(found("agent:ts-*")).toEqual(["a"]);
    expect(found("agent:weekly")).toEqual(["b"]);
    expect(found("agent:assistant")).toEqual(["c", "d", "e"]);
    expect(found("agent:pill")).toEqual([]);
  });

  it("status: and state: keep a state by the start of its name, several with a comma", () => {
    expect(found("status:done")).toEqual(["b"]);
    expect(found("state:needs-you")).toEqual(["c"]);
    expect(found("status:needs")).toEqual(["c"]);
    expect(found("status:Your-Turn")).toEqual(["e"]);
    expect(found("status:done,ended")).toEqual(["b", "d"]);
    expect(found("status:done status:ended")).toEqual([]);
    expect(found("status:nothing")).toEqual([]);
    expect(statesNamed("work, END")).toEqual(["working", "ended"]);
    expect(statesNamed(",")).toEqual([]);
  });

  it("combines with the others and the plain words, every part needed", () => {
    expect(found("tag:ui status:working")).toEqual(["a"]);
    expect(found("tag:ui pill status:needs")).toEqual(["c"]);
    expect(found("tag:ui *small*")).toEqual(["a"]);
    expect(found("tag:ui title:pill agent:assistant")).toEqual(["c"]);
    expect(found("tag:report pill")).toEqual([]);
  });

  it("is a plain word when its name is no field, it says nothing, or a # comes first", () => {
    expect(parseQuery("github-org:issue-12 tag: status: #tag:ui model:x").words).toEqual(["github-org:issue-12", "tag:", "status:", "tag:ui", "model:x"]);
    expect(found("github-org:issue-12")).toEqual(["c"]);
    expect(parseQuery('foo:"two words"').words).toEqual(['foo:"two', 'words"']);
    expect(parseQuery("tag:#").words).toEqual(["tag:#"]);
    expect(parseQuery('title:""').words).toEqual(['title:""']);
  });

  it("reads a query into its parts, and an empty one as nothing asked", () => {
    expect(parseQuery("Diet #Shopping tag:Ui status:done")).toEqual({ words: ["diet", "shopping"], title: [], tags: ["ui"], agents: [], states: [["done"]] });
    expect(parseQuery("a* b").title).toEqual(["a* b"]);
    expect(queryEmpty(parseQuery("  # "))).toBe(true);
    expect(queryEmpty(parseQuery("status:x"))).toBe(false);
    expect(queryEmpty(parseQuery("*"))).toBe(false);
  });
});
