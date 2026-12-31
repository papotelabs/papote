// What the conversation panels draw from an answer (wiki: Dashboard plugin › Conversation
// panels): the list of each, its empty state, the Spend panel's totals and top 5, and the words of
// an answer that could not be had. Each conversation's title is a link that opens it
// (`papote:?c=<id>`, which the shell makes `/w/<workspace>?c=<id>`), and so does Enter on its row
// or a double-click of it (the list's `activate`). Never a message of one: the core gives none.

import { el, navigate, workspaceLink, type ElementNode } from "@papote/plugin/view";
import { BY_TAG, NEEDS_YOU, SPEND, WORKING, type ConversationPanel } from "../shared/types.ts";
import type { Answer } from "./convFeed.ts";
import { rowsOf, spendOf, type ConvList, type ConvState, type Listed, type SpendBy, type SpendLine, type TurnNow } from "./convModel.ts";
import { notLoaded } from "./failures.ts";
import type { Key, Words } from "./strings.ts";

/** The link that opens conversation `id` in this workspace. */
export function conversationHref(id: string): string {
  return workspaceLink([], { c: id });
}

const titleOf = (w: Words, title: string): string => (title.trim() === "" ? w.t("untitled") : title);
const small = (text: string): ElementNode => el("ui-text", { size: "small", emphasis: "low" }, [text]);
const link = (w: Words, c: { id: string; title: string }): ElementNode => el("ui-link", { href: conversationHref(c.id) }, [titleOf(w, c.title)]);

const WAIT_WORDS: Record<string, { word: Key; icon: string }> = {
  approval: { word: "waitApproval", icon: "shield-check" },
  question: { word: "waitQuestion", icon: "circle-help" },
  cap: { word: "waitCap", icon: "gauge" },
  other: { word: "waitOther", icon: "circle-alert" },
};

/** Whether a conversation waits on a card: one a restart cut off waits for Resume or Stop. */
const waitsOnCard = (c: Listed): boolean => c.state === "needs-you" || c.state === "interrupted";

/** Why a conversation waits: its card's family, a restart that cut its turn off, or the person's turn to write. */
export function whyWaits(c: Listed): { word: Key; icon: string } {
  if (c.state === "interrupted") return { word: "stateInterrupted", icon: "circle-alert" };
  if (c.state === "your-turn") return { word: "waitYourTurn", icon: "message-square" };
  return WAIT_WORDS[c.waitingOn ?? "other"] ?? { word: "waitOther", icon: "circle-alert" };
}

const STATE_WORDS: Partial<Record<ConvState, Key>> = { "needs-you": "stateNeedsYou", interrupted: "stateInterrupted", "your-turn": "stateYourTurn", working: "stateWorking" };

/**
 * A list's `activate` (Enter on the focused row, or a double-click of it): opens the row's
 * conversation, as the link in the row does. `rows`: each row's key with its conversation's id; a
 * row without one (an agent's, in Spend) and a key the list does not hold open nothing.
 */
function opens(rows: Iterable<readonly [string, string | undefined]>): { activate: (p: { key: string }) => void } {
  const conversations = new Map(rows);
  return {
    activate: (p) => {
      const id = conversations.get(p.key);
      if (id !== undefined) navigate(conversationHref(id));
    },
  };
}

/** The list of conversations (a row's key is its conversation's id), with "3 more" under it when the panel shows only part. */
function listed(w: Words, label: string, rows: Listed[], items: ElementNode[], more: number): ElementNode {
  const list = el("ui-item-list", { label }, items, opens(rows.map((c) => [c.id, c.id])));
  return more > 0 ? el("ui-stack", { gap: 1 }, [list, small(w.plural("convMore", more))]) : list;
}

function needsYou(w: Words, list: ConvList): ElementNode {
  const { rows, more } = rowsOf(list, (c) => waitsOnCard(c) || c.state === "your-turn");
  if (rows.length === 0) return el("ui-empty", { title: w.t("needsYouEmptyTitle"), text: w.t("needsYouEmptyText"), icon: "circle-check" });
  const items = rows.map((c) => {
    const why = whyWaits(c);
    return el("ui-list-item", { key: c.id, icon: why.icon }, [link(w, c), el("ui-badge", { tone: waitsOnCard(c) ? "warning" : "neutral" }, [w.t(why.word)])]);
  });
  return listed(w, w.t("needsYouLabel"), rows, items, more);
}

/**
 * An agent by its display label, as the shell names one it has no label for (`agentLabel` in the
 * shell's state/pame.ts): the built-in `assistant` is "Assistant", any other its own name.
 */
export function agentWord(w: Words, agent: string): string {
  if (agent === "") return w.t("noAgent");
  return agent === "assistant" ? w.t("agentAssistant") : agent;
}

/** A turn in one quiet line, "Assistant · 2 steps · $0.00"; with an allowance, against it: "2 of 40 steps", "$0.42 of $2.00". */
export function turnWords(w: Words, c: Listed): string {
  const t: Omit<TurnNow, "running"> = c.turn ?? { steps: 0, stepAllowance: 0, costMicros: 0, costAllowanceMicros: 0 };
  const steps = t.stepAllowance > 0 ? w.t("workingStepsOf", { steps: w.count(t.steps), allowance: w.count(t.stepAllowance) }) : w.plural("workingSteps", t.steps);
  // On a plan the turn's cost and allowance are both percent of the 5-hour window.
  const money = t.planMicros === undefined ? w.usd : w.plan;
  const spent = t.planMicros ?? t.costMicros;
  const cost = t.costAllowanceMicros > 0 ? w.t("workingCost", { cost: money(spent), allowance: money(t.costAllowanceMicros) }) : money(spent);
  return w.t("workingLine", { agent: agentWord(w, c.agent), steps, cost });
}

function working(w: Words, list: ConvList): ElementNode {
  // A turn that waits on a card makes its conversation need the person: it is not working.
  const { rows, more } = rowsOf(list, (c) => c.state === "working" && c.turn?.running !== false);
  if (rows.length === 0) return el("ui-empty", { title: w.t("workingEmptyTitle"), text: w.t("workingEmptyText"), icon: "moon" });
  const items = rows.map((c) => el("ui-list-item", { key: c.id, icon: "bot" }, [link(w, c), small(turnWords(w, c))]));
  return listed(w, w.t("workingLabel"), rows, items, more);
}

function spendLine(w: Words, line: SpendLine): ElementNode {
  const name = line.conversation === undefined ? el("ui-text", {}, [agentWord(w, line.label)]) : link(w, { id: line.conversation, title: line.label });
  return el("ui-list-item", { key: line.key, icon: line.conversation === undefined ? "bot" : "message-square" }, [name, small(w.t("spendLine", { week: spentText(w, line.weekMicros, line.weekPlanMicros), today: spentText(w, line.todayMicros, line.todayPlanMicros) }))]);
}

/** Dollars and percent of the plan, side by side and never added: `$1.25`, `5 %`, `$1.25 · 5 %`; `$0.00` for none. */
export function spentText(w: Words, usd: number, plan: number): string {
  if (plan <= 0) return w.usd(usd);
  return usd > 0 ? w.t("spendBoth", { usd: w.usd(usd), plan: w.plan(plan) }) : w.plan(plan);
}

/**
 * Spend in a panel one row tall: the two totals as two short lines, label then sum, that fit a
 * panel one column wide without scrolling (the tiles, the toggle and the top 5 need more rows).
 */
function spendCompact(w: Words, list: ConvList, now: number): ElementNode {
  const s = spendOf(list, "conversation", now);
  const line = (label: string, usd: number, plan: number) => el("ui-row", { gap: 2, justify: "between", align: "center" }, [small(label), el("ui-text", { size: "small" }, [spentText(w, usd, plan)])]);
  // Past the read's limit the sums are of the latest conversations only: each label says so, as the full form's sentence does.
  const [today, week] = s.partial ? (["spendTodayPartial", "spendWeekPartial"] as const) : (["spendToday", "spendWeek"] as const);
  return el("ui-stack", { gap: 0 }, [line(w.t(today), s.todayMicros, s.todayPlanMicros), line(w.t(week), s.weekMicros, s.weekPlanMicros)]);
}

function spend(w: Words, list: ConvList, by: SpendBy, now: number): ElementNode {
  const s = spendOf(list, by, now);
  const parts: ElementNode[] = [
    el("ui-row", { gap: 4, wrap: true }, [el("ui-stat", { label: w.t("spendToday"), value: spentText(w, s.todayMicros, s.todayPlanMicros) }), el("ui-stat", { label: w.t("spendWeek"), value: spentText(w, s.weekMicros, s.weekPlanMicros) })]),
  ];
  if (s.top.length === 0) parts.push(el("ui-text", { emphasis: "low" }, [w.t("spendEmpty")]));
  else {
    const label = w.t(by === "agent" ? "spendTopAgent" : "spendTopConversation");
    parts.push(el("ui-item-list", { label }, s.top.map((l) => spendLine(w, l)), opens(s.top.map((l) => [l.key, l.conversation]))));
  }
  const cap = list.caps.maxCostPerTurn;
  parts.push(small(cap > 0 ? w.t("spendCap", { usd: w.usd(Math.round(cap * 1_000_000)), plan: w.plan(Math.round(cap * 1_000_000)) }) : w.t("spendNoCap")));
  if (s.partial) parts.push(small(w.t("spendPartial", { count: w.count(list.conversations.length) })));
  return el("ui-stack", { gap: 2 }, parts);
}

function byTag(w: Words, list: ConvList, tag: string): ElementNode {
  const { rows, more } = rowsOf(list, (c) => c.state !== "done" && c.state !== "ended");
  if (rows.length === 0) return el("ui-empty", { title: w.t("byTagEmptyTitle", { tag }), text: w.t("byTagEmptyText"), icon: "tag" });
  const items = rows.map((c) => {
    const word = STATE_WORDS[c.state];
    return el("ui-list-item", { key: c.id, icon: "message-square" }, [link(w, c), ...(word ? [el("ui-badge", { tone: waitsOnCard(c) ? "warning" : "neutral" }, [w.t(word)])] : [])]);
  });
  return listed(w, w.t("byTagLabel", { tag }), rows, items, more);
}

/** A panel's settings as its content is drawn; `compact`: a Spend panel one row tall. */
export interface ContentSettings {
  by: SpendBy;
  tag: string;
  now: number;
  compact: boolean;
}

/**
 * What a panel shows of its query's answer. One that failed is the feed's toast: here, what is
 * missing, with `retry`. The grant missing is the panel's state: said, with the way to grant it.
 */
export function contentOf(w: Words, panel: ConversationPanel, answer: Answer | null, settings: ContentSettings, retry: () => void): ElementNode {
  if (answer === null) return el("ui-empty", { title: w.t("convLoading") }, [el("ui-spinner", { label: w.t("convLoading") })]);
  if (!answer.ok && answer.denied) {
    const grant = el("ui-link", { href: workspaceLink(["settings", "plugins", "dashboard"]) }, [w.t("linkGrant")]);
    return el("ui-empty", { title: w.t("convDeniedWord"), text: w.t("convDenied"), icon: "lock" }, [grant]);
  }
  if (!answer.ok) return notLoaded(w, "missingConversations", retry);
  switch (panel) {
    case NEEDS_YOU:
      return needsYou(w, answer.list);
    case WORKING:
      return working(w, answer.list);
    case SPEND:
      return settings.compact ? spendCompact(w, answer.list, settings.now) : spend(w, answer.list, settings.by, settings.now);
    case BY_TAG:
      return byTag(w, answer.list, settings.tag);
  }
}
