// Home's list search and filters (state/conversationFilter.ts): what the search matches, what the
// state chips and the tags picked keep, the counts, and each place's own filter and its reset. The query's own
// reading (patterns, fields) is in conversationQuery.test.ts.

import type { Conversation } from "@bindings/Conversation";
import { describe, expect, it } from "vitest";
import {
  CONVERSATION_STATES,
  MAX_TAG_OPTIONS,
  filterByStates,
  filterByTags,
  foldText,
  listFilterOf,
  matchesStates,
  matchesTags,
  queryWords,
  searchGroups,
  stateCounts,
  tagOptions,
  toggledState,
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
  it("keep the states picked, any number of them, or all", () => {
    expect(ids(filterByStates(groups, []))).toEqual(["a", "b", "c"]);
    expect(ids(filterByStates(groups, ["needs-you"]))).toEqual(["a"]);
    expect(ids(filterByStates(groups, ["ended"]))).toEqual(["c"]);
    expect(ids(filterByStates(groups, ["needs-you", "ended"]))).toEqual(["a", "c"]);
    expect(ids(filterByStates(groups, ["your-turn", "working"]))).toEqual(["b"]);
    expect(ids(filterByStates(groups, ["working"]))).toEqual([]);
    expect(filterByStates(groups, ["needs-you", "ended"]).map((g) => g.slug)).toEqual([null, "diet"]);
    const withDone: ConversationGroup[] = groups.map((g) => ({ ...g, rows: [...g.rows, conv("d", { state: "done" })] })).slice(0, 1);
    expect(ids(filterByStates(withDone, ["done"]))).toEqual(["d"]);
    expect(matchesStates(conv("x", { state: "working" }), [])).toBe(true);
    expect(matchesStates(conv("x", { state: "working" }), ["done", "working"])).toBe(true);
    expect(matchesStates(conv("x", { state: "working" }), ["done"])).toBe(false);
  });

  it("are every state a conversation has, and a press adds or takes out one, in their order", () => {
    expect([...CONVERSATION_STATES].sort()).toEqual(["done", "ended", "needs-you", "working", "your-turn"]);
    expect(toggledState([], "done")).toEqual(["done"]);
    expect(toggledState(["done"], "needs-you")).toEqual(["needs-you", "done"]);
    expect(toggledState(["needs-you", "done"], "done")).toEqual(["needs-you"]);
    expect(toggledState(["done"], "done")).toEqual([]);
  });

  it("say the footer with each count apart, zeros left out", () => {
    expect(listFootText(3, 2, 1)).toBe("3 open · 2 done · 1 ended");
    expect(listFootText(3, 0, 1)).toBe("3 open · 1 ended");
    expect(listFootText(3, 2, 0)).toBe("3 open · 2 done");
    expect(listFootText(0, 0, 0)).toBe("0 open");
  });

  it("count the rows each would show", () => {
    expect(stateCounts(groups.flatMap((g) => g.rows))).toEqual({ all: 3, "needs-you": 1, "your-turn": 1, working: 0, done: 0, ended: 1 });
    expect(stateCounts([])).toEqual({ all: 0, "needs-you": 0, "your-turn": 0, working: 0, done: 0, ended: 0 });
    expect(stateCounts([conv("d", { state: "done" }), conv("w", { state: "working" }), conv("v", { state: "working" })])).toMatchObject({ all: 3, done: 1, working: 2 });
  });

  it("say how many rows are shown", () => {
    expect(resultText(1, 3)).toBe("1 conversation shown of 3");
    expect(resultText(2, 3)).toBe("2 conversations shown of 3");
  });
});

describe("the tags picked", () => {
  const tagged: ConversationGroup[] = [
    { slug: null, name: OUTSIDE_LABEL, rows: [conv("p", { tags: ["bug", "ui"] }), conv("q", { tags: ["ui"], state: "done" })] },
    { slug: "diet", name: "Diet plan", rows: [conv("r", { tags: ["Bug", "ui", "urgent"] }), conv("s")] },
  ];
  const rows = tagged.flatMap((g) => g.rows);

  it("keep the conversations that carry every one, as written", () => {
    expect(ids(filterByTags(tagged, []))).toEqual(["p", "q", "r", "s"]);
    expect(ids(filterByTags(tagged, ["ui"]))).toEqual(["p", "q", "r"]);
    expect(ids(filterByTags(tagged, ["ui", "bug"]))).toEqual(["p"]);
    expect(ids(filterByTags(tagged, ["ui", "urgent"]))).toEqual(["r"]);
    expect(ids(filterByTags(tagged, ["bug", "urgent"]))).toEqual([]);
    expect(filterByTags(tagged, ["urgent"]).map((g) => g.slug)).toEqual(["diet"]);
    expect(matchesTags(conv("x", { tags: ["a", "b"] }), ["b", "a"])).toBe(true);
    expect(matchesTags(conv("x", { tags: ["a"] }), ["a", "b"])).toBe(false);
    expect(matchesTags(conv("x"), [])).toBe(true);
  });

  it("are offered by name, each with how many of the rows shown carry it", () => {
    expect(tagOptions(rows, rows, [])).toEqual([{ tag: "Bug", count: 1 }, { tag: "bug", count: 1 }, { tag: "ui", count: 3 }, { tag: "urgent", count: 1 }]);
    // With ui picked the rows shown are p, q and r: a count says what picking that tag too leaves.
    const shown = rows.filter((c) => matchesTags(c, ["ui"]));
    expect(tagOptions(rows, shown, ["ui"]).find((o) => o.tag === "bug")).toEqual({ tag: "bug", count: 1 });
    expect(tagOptions(rows, [], ["ui"]).map((o) => o.count)).toEqual([0, 0, 0, 0]);
    expect(tagOptions([], [], [])).toEqual([]);
  });

  it("keep a picked tag no conversation carries any more, and count a tag written twice once", () => {
    expect(tagOptions(rows, rows, ["gone"]).map((o) => o.tag)).toEqual(["Bug", "bug", "gone", "ui", "urgent"]);
    expect(tagOptions([conv("x", { tags: ["a", "a"] })], [conv("x", { tags: ["a", "a"] })], [])).toEqual([{ tag: "a", count: 1 }]);
  });

  it("are cut to the picked ones and the most carried when there are too many, and take a tag named like Object's properties", () => {
    const many = Array.from({ length: MAX_TAG_OPTIONS + 50 }, (_, i) => conv(`m${String(i)}`, { tags: [`t${String(i).padStart(4, "0")}`] }));
    const twice = [conv("y", { tags: ["common", "__proto__"] }), conv("z", { tags: ["common", "constructor"] })];
    const options = tagOptions([...many, ...twice], twice, ["t0249"]);
    expect(options).toHaveLength(MAX_TAG_OPTIONS);
    expect(options.find((o) => o.tag === "common")).toEqual({ tag: "common", count: 2 });
    expect(options.some((o) => o.tag === "t0249")).toBe(true);
    expect(tagOptions(twice, twice, []).map((o) => o.tag)).toEqual(["__proto__", "common", "constructor"]);
  });
});

describe("each place's filter", () => {
  it("is filtered by an applied query, a chip or a tag, and Clear resets them all", () => {
    const {
      query: listQuery, setQuery: setListQuery, appliedQuery: listAppliedQuery, applyQuery: applyListQuery, states: listStates,
      tags: listTags, toggleState: toggleListState, clearStates: clearListStates, setTags: setListTags, addTag: addListTag,
      filtered: listFiltered, clear: clearListFilters,
    } = listFilterOf("filter-test");
    clearListFilters();
    expect(listFiltered()).toBe(false);
    setListQuery("diet");
    expect(listFiltered()).toBe(false);
    applyListQuery("diet");
    expect(listFiltered()).toBe(true);
    applyListQuery("  # ");
    expect(listFiltered()).toBe(false);
    for (const query of ["*pill*", "tag:ui", "status:done", "title:x", "agent:x"]) {
      applyListQuery(query);
      expect(listFiltered()).toBe(true);
    }
    applyListQuery("");
    toggleListState("ended");
    toggleListState("needs-you");
    expect(listStates()).toEqual(["needs-you", "ended"]);
    expect(listFiltered()).toBe(true);
    toggleListState("ended");
    expect(listStates()).toEqual(["needs-you"]);
    clearListStates();
    expect([listStates(), listFiltered()]).toEqual([[], false]);
    setListTags(["ui", "bug", "ui"]);
    expect(listTags()).toEqual(["ui", "bug"]);
    expect(listFiltered()).toBe(true);
    addListTag("bug");
    addListTag("urgent");
    expect(listTags()).toEqual(["ui", "bug", "urgent"]);
    setListQuery("diet");
    applyListQuery("diet");
    toggleListState("done");
    clearListFilters();
    expect([listQuery(), listAppliedQuery(), listStates(), listTags(), listFiltered()]).toEqual(["", "", [], [], false]);
  });

  it("is one a place: a workspace's query never filters another workspace or Home, and a place keeps its own", () => {
    const one = listFilterOf("one");
    one.applyQuery("diet");
    expect(listFilterOf("one")).toBe(one);
    expect([listFilterOf("two").filtered(), listFilterOf(null).filtered()]).toEqual([false, false]);
    expect(listFilterOf(null)).toBe(listFilterOf(null));
    one.clear();
  });
});
