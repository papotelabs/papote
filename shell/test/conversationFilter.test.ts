// Home's list search and filter chips (state/conversationFilter.ts): what the search matches,
// what each chip keeps, the counts, and the shared state's reset.

import type { Conversation } from "@bindings/Conversation";
import { describe, expect, it } from "vitest";
import {
  clearListFilters,
  filterCounts,
  filterGroups,
  foldText,
  listAppliedQuery,
  listFilter,
  listFiltered,
  listQuery,
  queryWords,
  searchGroups,
  setListFilter,
  setListQuery,
  applyListQuery,
} from "../src/state/conversationFilter";
import { OUTSIDE_LABEL, type ConversationGroup } from "../src/state/conversationGroups";
import { listFootText, resultText } from "../src/state/conversationListStrings";

function conv(id: string, over: Partial<Conversation> = {}): Conversation {
  return {
    id, workspace: null, title: id, state: "your-turn", agent: "assistant", provider: "anthropic", model: "claude-haiku",
    effort: null, costMicros: 0, createdAt: 0, updatedAt: 0, tags: [], approvalMode: "ask-large", messageCount: 0, modelChosen: false, effortChosen: false,
    ...over,
  };
}

const groups: ConversationGroup[] = [
  { slug: null, name: OUTSIDE_LABEL, rows: [conv("a", { title: "Calories per day", state: "needs-you" })] },
  {
    slug: "diet",
    name: "Diet plan",
    rows: [
      conv("b", { workspace: "diet", title: "Shopping helper", tags: ["groceries"], model: "llama3.3" }),
      conv("c", { workspace: "diet", title: "Résumé of the week", state: "ended", agent: "weekly-report" }),
    ],
  },
];
const label = (agent: string) => (agent === "assistant" ? "Assistant" : agent);
const ids = (gs: readonly ConversationGroup[]) => gs.flatMap((g) => g.rows.map((c) => c.id));

describe("the search", () => {
  it("folds case and accents, and drops a tag's #", () => {
    expect(foldText("Résumé")).toBe("resume");
    expect(queryWords("  #Groceries  DIET ")).toEqual(["groceries", "diet"]);
  });

  it("matches titles, tags, agents, models and workspaces", () => {
    expect(ids(searchGroups(groups, "calories", label))).toEqual(["a"]);
    expect(ids(searchGroups(groups, "#groceries", label))).toEqual(["b"]);
    expect(ids(searchGroups(groups, "weekly", label))).toEqual(["c"]);
    expect(ids(searchGroups(groups, "llama", label))).toEqual(["b"]);
    expect(ids(searchGroups(groups, "diet plan", label))).toEqual(["b", "c"]);
    expect(ids(searchGroups(groups, "outside", label))).toEqual(["a"]);
    expect(ids(searchGroups(groups, "resume", label))).toEqual(["c"]);
  });

  it("needs every word, and keeps every row and group when empty", () => {
    expect(ids(searchGroups(groups, "diet shopping", label))).toEqual(["b"]);
    expect(ids(searchGroups(groups, "diet calories", label))).toEqual([]);
    expect(searchGroups(groups, "   ", label)).toEqual(groups);
  });

  it("finds a plugin's tag, stored as `<plugin>:<tag>`, whole or by either part", () => {
    const tagged: ConversationGroup[] = [
      {
        slug: null,
        name: OUTSIDE_LABEL,
        rows: [
          conv("p", { tags: ["github-org:issue-123"] }),
          conv("q", { tags: ["github-org:issue-7", "diet"] }),
          conv("r", { tags: ["jira:issue-123"] }),
        ],
      },
    ];
    expect(queryWords("#github-org:issue-123")).toEqual(["github-org:issue-123"]);
    expect(ids(searchGroups(tagged, "#github-org:issue-123", label))).toEqual(["p"]);
    expect(ids(searchGroups(tagged, "github-org:issue-123", label))).toEqual(["p"]);
    expect(ids(searchGroups(tagged, "#GitHub-Org:Issue-123", label))).toEqual(["p"]);
    expect(ids(searchGroups(tagged, "github-org:", label))).toEqual(["p", "q"]);
    expect(ids(searchGroups(tagged, "issue-123", label))).toEqual(["p", "r"]);
    expect(ids(searchGroups(tagged, "#jira:issue-123", label))).toEqual(["r"]);
    expect(ids(searchGroups(tagged, "github-org: diet", label))).toEqual(["q"]);
  });

  it("drops a group left empty and keeps the groups' order", () => {
    const found = searchGroups(groups, "a", label);
    expect(found.map((g) => g.slug)).toEqual([null, "diet"]);
    expect(searchGroups(groups, "shopping", label).map((g) => g.slug)).toEqual(["diet"]);
  });
});

describe("the chips", () => {
  it("keep one state, or all", () => {
    expect(ids(filterGroups(groups, "all"))).toEqual(["a", "b", "c"]);
    expect(ids(filterGroups(groups, "needs-you"))).toEqual(["a"]);
    expect(ids(filterGroups(groups, "ended"))).toEqual(["c"]);
    const withDone: ConversationGroup[] = groups.map((g) => ({ ...g, rows: [...g.rows, conv("d", { state: "done" })] })).slice(0, 1);
    expect(ids(filterGroups(withDone, "done"))).toEqual(["d"]);
  });

  it("say the footer with each count apart, zeros left out", () => {
    expect(listFootText(3, 2, 1)).toBe("3 open · 2 done · 1 ended");
    expect(listFootText(3, 0, 1)).toBe("3 open · 1 ended");
    expect(listFootText(3, 2, 0)).toBe("3 open · 2 done");
    expect(listFootText(0, 0, 0)).toBe("0 open");
  });

  it("count the rows they would show", () => {
    expect(filterCounts(groups.flatMap((g) => g.rows))).toEqual({ all: 3, "needs-you": 1, done: 0, ended: 1 });
    expect(filterCounts([])).toEqual({ all: 0, "needs-you": 0, done: 0, ended: 0 });
    expect(filterCounts([conv("d", { state: "done" })]).done).toBe(1);
  });

  it("say how many rows are shown", () => {
    expect(resultText(1, 3)).toBe("1 conversation shown of 3");
    expect(resultText(2, 3)).toBe("2 conversations shown of 3");
  });
});

describe("the shared state", () => {
  it("is filtered by an applied query or a chip, and Show all clears both", () => {
    clearListFilters();
    expect(listFiltered()).toBe(false);
    setListQuery("diet");
    expect(listFiltered()).toBe(false);
    applyListQuery("diet");
    expect(listFiltered()).toBe(true);
    setListFilter("ended");
    clearListFilters();
    expect([listQuery(), listAppliedQuery(), listFilter(), listFiltered()]).toEqual(["", "", "all", false]);
  });
});
