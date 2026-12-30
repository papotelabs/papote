// Label in Name (WCAG 2.5.3; axe `label-content-name-mismatch`): a button that shows words and has
// a `label` (its accessible name, which here adds the panel's title) keeps those words in the label,
// so someone who says what they see ("click Edit text") reaches the button. Checked on the
// catalogue's pairs, and on every labelled button a dashboard of each built-in panel draws.

import { describe, expect, it, vi } from "vitest";
import type { DashboardData, PanelData } from "../shared/types.ts";
import { words, type Key } from "../views/strings.ts";
import { FakeBackend, hashOf } from "./fakeBackend.ts";
import { FakeShell } from "./fakeShell.ts";
import "./loadDashboard.ts";

const w = words("en");

/** Lower case, punctuation aside: what the comparison is made on. */
const plain = (s: string): string => s.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, " ").trim();
/** Whether `label` holds the words `shown`, whole. */
const holds = (label: string, shown: string): boolean => ` ${plain(label)} `.includes(` ${plain(shown)} `);

/** A button's visible words, and the label that names it with its panel's title. */
const PAIRS: [Key, Key][] = [
  ["tagChange", "tagChangeOf"],
];

describe("a button's label and the words it shows", () => {
  it("tells a label that holds the words from one that does not", () => {
    expect(holds("Edit text of Note", "Edit text")).toBe(true);
    expect(holds("Automate Note: have an agent write it", "Automate…")).toBe(true);
    expect(holds("Edit the text of Note", "Edit text")).toBe(false);
    expect(holds("Run Note now", "Run now")).toBe(false);
    expect(holds("Reedit text of Note", "Edit text")).toBe(false);
  });

  it.each(PAIRS)("%s is within %s, which starts with it and names the panel", (shown, label) => {
    const name = w.t(label, { title: "Markets" });
    expect(holds(name, w.t(shown))).toBe(true);
    expect(plain(name).startsWith(plain(w.t(shown)))).toBe(true);
    expect(name).toContain("Markets");
  });

  it("holds for every labelled button the built-in panels draw", async () => {
    const automation = { prompt: "Recap the news.", agent: "assistant", trigger: { kind: "manual" } };
    const at = (id: string, kind: string, title: string, row: number, config: Record<string, unknown>): PanelData => ({ id, plugin: "dashboard", panel: kind, title, width: 4, height: "fit", column: 1, row, config });
    const panels = [
      at("p_n", "note", "Plan", 1, { text: "Hi" }),
      at("p_a", "note", "Markets", 2, { automation }),
      at("p_t", "by-tag", "Reviews", 3, { tag: "pr-ready" }),
      at("p_s", "spend", "Spend", 4, {}),
      at("p_d", "todos", "Todos", 5, { items: [{ id: "t_1", text: "Ship it", done: true }] }),
    ];
    const b = new FakeBackend([{ id: "d_1", name: "Today", icon: "kanban", panels }] satisfies DashboardData[]);
    b.states.p_a = { key: "p_a", approved: true, hash: hashOf(automation) };
    const shell = new FakeShell({ ...b.handlers(), "conversations.list": () => ({ conversations: [], total: 0, caps: { maxStepsPerTurn: 40, maxCostPerTurn: 0 } }) });
    shell.install();
    vi.resetModules();
    await import("../views/dashboard.ts");
    shell.init(["d_1"]);
    await shell.settle();
    expect(shell.refused).toEqual([]);

    const labelled = shell
      .all("ui-button")
      .map((n) => ({ shown: shell.textOf(n), label: n.props.label }))
      .filter((x): x is { shown: string; label: string } => typeof x.label === "string" && x.shown !== "");
    // The ones this dashboard is known to draw, so the check below is of something.
    expect(labelled.map((x) => x.shown).sort((a, c) => a.localeCompare(c))).toEqual(["Change tag"]);
    expect(labelled.filter((x) => !holds(x.label, x.shown))).toEqual([]);
    expect(labelled.map((x) => x.label)).toEqual(["Change tag of Reviews"]);
    // A Note's head holds icons only: each is named by what it does, then its panel.
    expect(shell.all("ui-icon-button").map((n) => n.props.label)).toEqual(expect.arrayContaining(["Edit text of Plan", "Edit automation of Markets", "Run now: Markets", "Actions for Plan"]));
  });
});
