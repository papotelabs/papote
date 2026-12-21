// The card `git.finish` leaves in the conversation (`conversation.card`, kind `finish`; backend
// `finish_tool.rs`): what the worktree holds (Markdown from git) and one button per end action,
// which opens the shell's end dialog for the conversation (the shell key `end=<action>`). The
// dialog then ends it through `conversation.end` and Git's `worktree.end`, as the End menu does.
// The card waits for nothing and is never answered: the agent's tool has already returned, so
// ignoring the card is how the person declines it. `context.data` is fixed once shown.

import { ROOT_ID, call, el, insert, navigate, onEnvironmentChange, onInit, remove, send } from "@papote/plugin/view";
import { asBranches } from "../shared/branches.ts";
import { asWorktrees } from "../shared/worktrees.ts";
import { branchReviewHref } from "./reviewEntry.ts";

/** One end action of the card, as the manifest's `end` list names it. */
interface Action {
  id: string;
  title: string;
  icon: string;
  danger: boolean;
}

interface CardData {
  conversation: string;
  branch: string;
  details: string;
  actions: Action[];
}

/** An end action's id, as the shell reads `?end=<id>`. */
const ACTION_ID = /^[a-z][a-z0-9-]{0,31}$/;

const WORDS: Record<string, Record<string, string>> = {
  en: {
    title: "How should this worktree end?",
    review: "Review the changes first",
    hint: "Each choice opens its form below this card, which says what it does before anything changes. To keep working, leave this card. A choice made while the agent is still working opens when the turn ends.",
    unreadable: "This card cannot be read: end the worktree from the conversation's End menu.",
  },
};

function t(locale: string, key: string): string {
  const lang = locale.split("-")[0] ?? "en";
  return (WORDS[lang] ?? WORDS.en)?.[key] ?? WORDS.en?.[key] ?? key;
}

function asAction(value: unknown): Action | null {
  if (typeof value !== "object" || value === null) return null;
  const a = value as Record<string, unknown>;
  if (typeof a.id !== "string" || !ACTION_ID.test(a.id) || typeof a.title !== "string") return null;
  return { id: a.id, title: a.title, icon: typeof a.icon === "string" ? a.icon : "", danger: a.danger === true };
}

/** The card's data, checked; null when it is not one. */
export function asCardData(value: unknown): CardData | null {
  if (typeof value !== "object" || value === null) return null;
  const d = value as Record<string, unknown>;
  if (typeof d.conversation !== "string" || d.conversation === "" || typeof d.branch !== "string" || typeof d.details !== "string" || !Array.isArray(d.actions)) return null;
  const actions = d.actions.map(asAction).filter((a): a is Action => a !== null);
  return actions.length === 0 ? null : { conversation: d.conversation, branch: d.branch, details: d.details, actions };
}

/** The address that opens the end dialog of `action` for `conversation`, in the view's workspace. */
export function endRoute(conversation: string, action: string): string {
  return `papote:?${new URLSearchParams({ c: conversation, end: action }).toString()}`;
}

/** A read that failed or was not understood is not a reason to stop: the Review opens with what is known. */
async function read<T>(handler: string, args: Record<string, unknown>, check: (v: unknown) => T | null): Promise<T | null> {
  try {
    return check(await call(handler, args));
  } catch (e) {
    console.warn(`git: finish card could not read ${handler}`, e);
    return null;
  }
}

/**
 * The Review's address for the card's worktree: Compare is its branch and folder, Base the branch it
 * started from, else the default branch (reviewEntry.ts). Unread lists leave the plain branch pair.
 */
export async function reviewRoute(card: Pick<CardData, "conversation" | "branch">): Promise<string | null> {
  const trees = await read("worktrees", {}, asWorktrees);
  const row = trees?.state === "ok" ? (trees.worktrees.find((r) => r.conversation === card.conversation) ?? null) : null;
  const list = await read("branches", {}, asBranches);
  return branchReviewHref(row?.branch ?? card.branch, list?.state === "ok" ? list : null, row);
}

function view(data: unknown, locale: string) {
  const card = asCardData(data);
  if (!card) return el("ui-text", { emphasis: "low" }, [t(locale, "unreadable")]);
  const review = el("ui-button", { tone: "neutral", icon: "git-pull-request" }, [t(locale, "review")], {
    press: () => { void reviewRoute(card).then((href) => { if (href !== null) navigate(href); }); },
  });
  const buttons = card.actions.map((a, i) =>
    el("ui-button", { tone: a.danger ? "danger" : i === 0 ? "primary" : "neutral", icon: a.icon || undefined }, [a.title], {
      press: () => { navigate(endRoute(card.conversation, a.id)); },
    }),
  );
  return el("ui-stack", { gap: 2 }, [
    el("ui-text", { emphasis: "high" }, [t(locale, "title")]),
    el("ui-markdown", { text: card.details }),
    el("ui-row", { gap: 2, wrap: true }, [review, ...buttons]),
    el("ui-text", { emphasis: "low" }, [t(locale, "hint")]),
  ]);
}

onInit(({ data }, init) => {
  send(insert(ROOT_ID, 0, view(data, init.locale)));
  onEnvironmentChange(({ locale }, changed) => {
    if (changed.includes("locale")) send(remove(ROOT_ID, 0), insert(ROOT_ID, 0, view(data, locale)));
  });
});
