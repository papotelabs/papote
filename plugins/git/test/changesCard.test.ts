// The card `git.show_changes` leaves in the conversation (views/changesCard.ts,
// changesCardModel.ts): its data checked before anything is drawn, what it says, and See diff,
// which alone opens the Review screen, on the address rebuilt from the data's route.

import { afterEach, describe, expect, it, vi } from "vitest";
import { FakeShell, type Node } from "./fakeShell.ts";
import { asChangesCard, readRoute, whatText, whereText, type ChangesCard } from "../views/changesCardModel.ts";
import { words } from "../views/strings.ts";

const w = words("en");
const A = "a".repeat(40);
const B = "b".repeat(40);

/** The card's data as `show_tool.rs` writes it for a worktree's branch, opened on one file. */
function data(more: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    v: 1,
    route: { tab: "git", path: ["src", "a.rs"], query: { view: "review", kind: "branches", base: "main", head: "papote/fix", uncommitted: "1", folder: "fix" }, pane: "review" },
    folder: { slug: "fix", title: "Fix the login" },
    show: "branch",
    base: "main",
    head: "papote/fix",
    uncommitted: true,
    subject: null,
    files: 3,
    added: 12,
    removed: 4,
    cut: false,
    uncounted: 0,
    path: "src/a.rs",
    ...more,
  };
}

function card(more: Record<string, unknown> = {}): ChangesCard {
  const read = asChangesCard(data(more));
  if (read === null) throw new Error("not a card");
  return read;
}

/** A `papote:` link's path and query. */
function parsed(href: string): { path: string[]; query: Record<string, string> } {
  const [path = "", search = ""] = href.replace(/^papote:/, "").split("?");
  return { path: path.split("/").map(decodeURIComponent), query: Object.fromEntries(new URLSearchParams(search)) };
}

describe("what the card reads", () => {
  it("reads the data the backend writes, and builds the Review screen's address from its route", () => {
    const c = card();
    expect(c).toMatchObject({ slug: "fix", title: "Fix the login", show: "branch", base: "main", head: "papote/fix", uncommitted: true, subject: null, files: 3, added: 12, removed: 4, path: "src/a.rs" });
    expect(c.href.startsWith("papote:git/")).toBe(true);
    expect(parsed(c.href)).toEqual({ path: ["git", "src", "a.rs"], query: { view: "review", kind: "branches", base: "main", head: "papote/fix", uncommitted: "1", folder: "fix", pane: "git:review" } });
    // The file it opens on is the route's, whatever the data's own `path` says.
    expect(card({ path: "other.rs" }).path).toBe("src/a.rs");
    const list = card({ route: { tab: "git", path: [], query: { view: "review", kind: "folder", base: "HEAD" }, pane: "review" }, folder: { slug: null, title: null } });
    expect([list.path, list.slug, list.title, parsed(list.href).path]).toEqual([null, null, null, ["git"]]);
  });

  it("is not a card when the data is another version's or does not hold up", () => {
    const route = data().route as Record<string, unknown>;
    const query = route.query as Record<string, unknown>;
    const not = [
      null,
      "card",
      [],
      data({ v: 2 }),
      data({ v: undefined }),
      data({ route: null }),
      data({ route: { ...route, tab: "files" } }),
      data({ route: { ...route, query: { ...query, view: "compare" } } }),
      data({ route: { ...route, query: { ...query, kind: "everything" } } }),
      data({ route: { ...route, query: { view: "review", kind: "pr", number: "0" } } }),
      data({ route: { ...route, path: "src/a.rs" } }),
      data({ route: { ...route, path: ["src", 3] } }),
      data({ route: { ...route, path: ["..", "a.rs"] } }),
      data({ route: { ...route, path: ["src/a.rs"] } }),
      data({ route: { ...route, path: ["src", ""] } }),
      data({ show: "all" }),
      data({ folder: "fix" }),
      data({ base: null }),
      data({ head: 7 }),
      data({ files: -1 }),
      data({ files: 1.5 }),
      data({ added: "12" }),
      data({ removed: Number.NaN }),
    ];
    expect(not.map(asChangesCard)).toEqual(not.map(() => null));
    expect([readRoute(undefined), readRoute({ tab: "git", path: [], query: null })]).toEqual([null, null]);
    // A file name the shell's router refuses (a control character): the button would lead nowhere.
    for (const name of ["a\tb.rs", "a\u0000b.rs", "a\u007fb.rs", "a\nb.rs"]) expect(asChangesCard(data({ route: { ...route, path: ["src", name] } })), JSON.stringify(name)).toBeNull();
  });

  it("reads whether the counts are whole, and takes a card written before that was said as whole", () => {
    expect([card().cut, card().uncounted]).toEqual([false, 0]);
    expect([card({ cut: true }).cut, card({ uncounted: 2 }).uncounted]).toEqual([true, 2]);
    const older = data();
    delete older.cut;
    expect(asChangesCard(older)).toMatchObject({ cut: false, uncounted: 0, files: 3 });
    // A count this view cannot read is no count, never a reason to draw no card.
    expect([-1, 1.5, "2", null].map((uncounted) => card({ uncounted, cut: "yes" })).map((c) => [c.cut, c.uncounted])).toEqual([[false, 0], [false, 0], [false, 0], [false, 0]]);
  });

  it("says what is compared and where, a commit by its short hash", () => {
    expect(whatText(w, card())).toBe("papote/fix with its uncommitted changes, compared with main");
    expect(whatText(w, card({ uncommitted: false, head: "feature/x" }))).toBe("feature/x compared with main");
    expect(whatText(w, card({ uncommitted: false, base: A, head: B }))).toBe("bbbbbbb compared with aaaaaaa");
    expect(whatText(w, card({ show: "uncommitted", base: "HEAD" }))).toBe("Uncommitted changes");
    expect(whatText(w, card({ show: "commit", base: A, head: B, subject: " Add b " }))).toBe("Commit bbbbbbb: Add b");
    expect(whatText(w, card({ show: "commit", base: A, head: B, subject: "  " }))).toBe("Commit bbbbbbb");
    expect(whereText(w, card())).toBe("Worktree of the conversation “Fix the login”");
    expect(whereText(w, card({ folder: { slug: "fix", title: null } }))).toBe("Worktree fix");
    expect(whereText(w, card({ folder: { slug: null, title: null } }))).toBe("Main checkout");
  });
});

class CardShell extends FakeShell {
  card(content: unknown, locale = "en"): void {
    this.initView("conversation.card", { id: "k_1", kind: "changes", data: content }, "regular", locale);
  }
}

let shell: CardShell;

async function show(content: unknown): Promise<void> {
  shell = new CardShell();
  shell.install();
  vi.resetModules();
  await import("../views/changesCard.ts");
  shell.card(content);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const texts = (): string[] => shell.all("ui-text").map((n) => shell.textOf(n));
const button = (): Node => shell.byText("ui-button", "See diff");

describe("the card in the conversation", () => {
  afterEach(() => {
    expect(shell.refused).toEqual([]);
  });

  it("says what changed and where, and opens nothing until See diff is pressed", async () => {
    await show(data());
    expect(texts()).toEqual(["papote/fix with its uncommitted changes, compared with main", "Worktree of the conversation “Fix the login”", "3 files changed", "+12", "−4", "Opens on src/a.rs"]);
    expect(shell.one("ui-text", { tone: "success" })).toBeDefined();
    expect(shell.sent("navigate")).toEqual([]);
    shell.event(button(), "press", null);
    await shell.settle();
    const sent = shell.sent("navigate") as unknown as { route?: string }[];
    expect(sent).toHaveLength(1);
    expect(parsed(String(sent[0]?.route))).toEqual({ path: ["git", "src", "a.rs"], query: { view: "review", kind: "branches", base: "main", head: "papote/fix", uncommitted: "1", folder: "fix", pane: "git:review" } });
  });

  it("leaves out the lines and the file it has none of, and counts one file as one", async () => {
    await show(data({ files: 1, added: 0, removed: 0, show: "uncommitted", folder: { slug: null, title: null }, route: { tab: "git", path: [], query: { view: "review", kind: "folder", base: "HEAD" }, pane: "review" } }));
    expect(texts()).toEqual(["Uncommitted changes", "Main checkout", "1 file changed"]);
    expect(button().props).toMatchObject({ tone: "primary" });
  });

  it("says that the counts are a minimum when not every file or line was counted", async () => {
    const one = "These counts are a minimum: the lines of 1 untracked file were not counted (too large, or unreadable).";
    await show(data({ uncounted: 1 }));
    expect(texts()).toEqual(["papote/fix with its uncommitted changes, compared with main", "Worktree of the conversation “Fix the login”", "3 files changed", "+12", "−4", one, "Opens on src/a.rs"]);
    expect(shell.all("ui-text", { tone: "warning" }).map((n) => shell.textOf(n))).toEqual([one]);
    await show(data({ uncounted: 3, cut: true }));
    expect(shell.all("ui-text", { tone: "warning" }).map((n) => shell.textOf(n))).toEqual([
      "These counts are a minimum: Git could not list every changed file.",
      "These counts are a minimum: the lines of 3 untracked files were not counted (too large, or unreadable).",
    ]);
    expect(shell.all("ui-button")).toHaveLength(1);
    await show(data());
    expect(shell.all("ui-text", { tone: "warning" })).toEqual([]);
  });

  it("says a card it cannot read, with no button, and draws again in another locale", async () => {
    await show({ v: 9, route: "https://example.com" });
    expect(texts()).toEqual(["This card could not be read: ask for the changes to be shown again."]);
    expect(shell.all("ui-button")).toEqual([]);
    await show(data());
    shell.card(data(), "fr");
    await shell.settle();
    expect(shell.all("ui-button")).toHaveLength(1);
  });
});
