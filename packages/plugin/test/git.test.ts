// The Git family (packages/plugin/src/git.ts): the entries of `ui-commit-list`, `ui-blame` and
// `ui-conflict` in COMPONENTS, the types a view's nodes take, the whitespace option of `ui-diff` and
// the gutter's card action.

import { describe, expect, expectTypeOf, it } from "vitest";
import { COMPONENTS, type ComponentEvents, type ComponentProps } from "../src/components";
import { DIFF_WHITESPACE, type DiffWhitespace } from "../src/diff";
import type { EditorAction, GutterItem } from "../src/editorExtensions";
import { GIT_MAX_BLAME_LINES, GIT_MAX_COMMITS, GIT_MAX_CONFLICTS, GIT_MAX_REFS, type CommitSelectVia } from "../src/git";
import { createView, type Port } from "../src/view/view";

const port: Port = { postMessage: () => undefined, addEventListener: () => undefined };

describe("the Git components", () => {
  it("are leaves with their props and events", () => {
    expect(COMPONENTS["ui-commit-list"]).toEqual({ props: ["label", "commits", "graph", "selected", "empty"], events: ["select", "activate"], children: false });
    expect(COMPONENTS["ui-blame"]).toEqual({ props: ["label", "text", "rows", "selected"], events: ["select"], children: false });
    expect(COMPONENTS["ui-conflict"]).toEqual({ props: ["label", "path", "text", "oursLabel", "theirsLabel", "useLabels"], events: ["change"], children: false });
  });

  it("build typed nodes", () => {
    const v = createView(port);
    const nodes = [
      v.el("ui-commit-list", { label: "History", graph: true, commits: [{ hash: "a".repeat(40), parents: ["b".repeat(40)], subject: "Fix it", at: 0, refs: [{ name: "main", kind: "head" }] }] }),
      v.el("ui-blame", { label: "Blame", text: "one\ntwo\n", rows: [{ from: 1, to: 2, hash: "abc1234", author: "Ann" }] }),
      v.el("ui-conflict", { label: "Conflicts", text: "<<<<<<< a\n=======\n>>>>>>> b\n", useLabels: ["Mine", "Theirs", "Both"] }),
    ];
    expect(nodes.map((n) => n.tag)).toEqual(["ui-commit-list", "ui-blame", "ui-conflict"]);
    expectTypeOf<ComponentEvents["ui-commit-list"]["select"]>().toEqualTypeOf<{ hash: string; via: CommitSelectVia }>();
    expectTypeOf<CommitSelectVia>().toEqualTypeOf<"click" | "key">();
    expectTypeOf<ComponentEvents["ui-commit-list"]["activate"]>().toEqualTypeOf<{ hash: string }>();
    expectTypeOf<ComponentEvents["ui-blame"]["select"]>().toEqualTypeOf<{ hash: string; line: number }>();
    expectTypeOf<ComponentEvents["ui-conflict"]["change"]>().toEqualTypeOf<{ text: string; resolved: number; total: number; restored?: true }>();
    expectTypeOf<ComponentProps["ui-commit-list"]["commits"][number]["hash"]>().toEqualTypeOf<string>();
  });

  it("keep the limits", () => {
    expect([GIT_MAX_COMMITS, GIT_MAX_REFS, GIT_MAX_BLAME_LINES, GIT_MAX_CONFLICTS]).toEqual([2000, 8, 20000, 500]);
  });
});

describe("ui-diff's whitespace option", () => {
  it("is a prop with the four git options", () => {
    expect(COMPONENTS["ui-diff"].props).toContain("whitespace");
    expect(DIFF_WHITESPACE).toEqual(["all", "ignore-change", "ignore-all", "ignore-cr-at-eol"]);
    expectTypeOf<NonNullable<ComponentProps["ui-diff"]["whitespace"]>>().toEqualTypeOf<DiffWhitespace>();
  });
});

describe("the gutter's actions", () => {
  it("take a card, a handler or a link, and the editor tells the view of a handler", () => {
    const actions: EditorAction[] = [
      { link: "/w/x" },
      { handler: "open", args: { hash: "abc" } },
      { card: { title: "abc1234", text: "Fix it", items: [{ label: "Open the commit", link: "papote:git" }, { label: "Why?", handler: "why" }] } },
    ];
    const item: GutterItem = { line: 1, icon: "circle", title: "abc", action: actions[2] };
    expect(item.action).toBe(actions[2]);
    expect(COMPONENTS["ui-code-editor"].events).toContain("action");
    expectTypeOf<ComponentEvents["ui-code-editor"]["action"]["handler"]>().toEqualTypeOf<string>();
  });
});
