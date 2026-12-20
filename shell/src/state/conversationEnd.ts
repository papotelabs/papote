// Ending a conversation through an end action of the plugin that made its folder (wiki: Core slot
// handlers, End actions; Git plugin, Ending a conversation): which actions a conversation has,
// the dialog open now (EndDialog.tsx draws it, mounted once in App.tsx), and the calls behind it.
// A conversation that works in a folder it does not own has none (state/sharedFolder.ts).
// The dialog opens from the menus' items, from the shell key `end=<action>`, and from a choice of
// the filler's pending `confirm.ask` card that names an end action: it then answers that card
// through `conversation.end` with `card`, and its Cancel declines the card `cancelled`.

import type { Card } from "@bindings/Card";
import type { CardId } from "@bindings/CardId";
import type { Conversation } from "@bindings/Conversation";
import type { ConversationEndPlanParams } from "@bindings/ConversationEndPlanParams";
import type { ConversationEndResult } from "@bindings/ConversationEndResult";
import type { EndAction } from "@bindings/EndAction";
import type { EndLink } from "@bindings/EndLink";
import type { EndOption } from "@bindings/EndOption";
import type { EndPlan } from "@bindings/EndPlan";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { createSignal, type Accessor } from "solid-js";
import { RpcFailure, codes } from "../api/rpc";
import { answerCard, connection, messageOf, topics } from "./client";
import { cvt } from "./conversationStrings";
import { et } from "./endStrings";
import { endsNow } from "./conversationMenu";
import { openExternal } from "./external";
import { usePlugins } from "./plugins";
import { sharesFolder } from "./sharedFolder";
import { toasts } from "./toasts";

/** The dialog's values, by option id. */
export type EndValues = Record<string, string | boolean>;

/** A conversation's folder and whether it is its own (state/sharedFolder.ts). */
type Foldered = Pick<Conversation, "workingFolder" | "ownWorkingFolder">;

/**
 * The end actions the plugin that made the folder of `conversation` declares, while that plugin is
 * added here and still fills the slot; none otherwise. Whoever owns the folder: `endActionsOf` is
 * what the conversation itself may do.
 */
export function folderEndActions(conversation: Pick<Conversation, "workingFolder">, plugins: PluginsSnapshot | undefined): EndAction[] {
  const maker = conversation.workingFolder?.plugin;
  if (maker === undefined || plugins === undefined) return [];
  const view = plugins.plugins[maker];
  if (view === null || view === undefined || view.added === null) return [];
  return [...(view.workingFolder?.[0]?.end ?? [])];
}

/**
 * The end actions of `conversation`: those of its own folder (`folderEndActions`); none otherwise
 * (a plain End, the folder kept), and none for a folder it does not own, which only its owner
 * ends: the server refuses the plan and the end ("works in a folder it does not own").
 */
export function endActionsOf(conversation: Foldered, plugins: PluginsSnapshot | undefined): EndAction[] {
  return sharesFolder(conversation) ? [] : folderEndActions(conversation, plugins);
}

/** The end actions of `conversation()`, from its workspace's plugins (subscribed only when it has a folder). */
export function useEndActions(conversation: Accessor<Foldered & Pick<Conversation, "workspace">>): Accessor<EndAction[]> {
  return useEndActionState(conversation).actions;
}

/**
 * The end actions of `conversation()`, and whether they are known: `ready` is false while its
 * workspace's plugins are loading or failed to load (an error is not readiness). `error` says why
 * the first read failed, and `retry` subscribes again. `refused`: the end actions of a folder it
 * does not own, which a card's choice may still name and the server refuses.
 */
export function useEndActionState(conversation: Accessor<Foldered & Pick<Conversation, "workspace">>): {
  actions: Accessor<EndAction[]>;
  refused: Accessor<EndAction[]>;
  ready: Accessor<boolean>;
  error: Accessor<string | null>;
  retry: () => void;
} {
  const plugins = usePlugins(() => {
    const c = conversation();
    return c.workingFolder === undefined ? null : c.workspace;
  });
  return {
    actions: () => endActionsOf(conversation(), plugins().data),
    refused: () => (sharesFolder(conversation()) ? folderEndActions(conversation(), plugins().data) : []),
    ready: () => conversation().workingFolder === undefined || plugins().data !== undefined,
    error: () => (plugins().data === undefined && plugins().status === "error" ? plugins().error ?? "" : null),
    retry: () => {
      const workspace = conversation().workspace;
      if (workspace !== null) topics.refresh((topic) => topic === `workspace/${workspace}/plugins`);
    },
  };
}

type ConfirmationCard = Extract<Card, { kind: "confirmation" }>;

/**
 * The end action a choice of a pending card stands for: the card is the folder filler's own
 * `confirm.ask` and the choice names one of its end actions. Undefined for any other choice,
 * which answers the card directly.
 */
export function endActionOfChoice(card: ConfirmationCard, choice: string, maker: string | undefined, actions: readonly EndAction[]): EndAction | undefined {
  if (card.data.source !== "plugin" || maker === undefined || card.data.plugin?.id !== maker) return undefined;
  return actions.find((a) => a.id === choice);
}

/** The pending card of the folder's filler that offers `action` as a choice, for the key `end` to answer it; null when none. */
export function pendingEndCard(cards: Readonly<Record<string, Card>>, maker: string | undefined, action: string): CardId | null {
  for (const any of Object.values(cards)) {
    // The core's own card: a plugin's card may name any kind.
    if (any.owner !== "papote" || any.kind !== "confirmation" || any.status !== "pending") continue;
    const card = any as ConfirmationCard;
    const offers = (card.data.choices ?? []).some((c) => c.id === action);
    if (offers && card.data.source === "plugin" && maker !== undefined && card.data.plugin?.id === maker) return card.id;
  }
  return null;
}

/** What the dialog is open on. */
export interface EndRequest {
  conversation: string;
  action: EndAction;
  /** The pending card the dialog answers; null when opened from a menu or the address. */
  card: CardId | null;
  /**
   * The plugin card (Git's finish card) whose button opened it: the form then shows inside the
   * conversation, under that card, rather than in a modal dialog. Absent: the dialog.
   */
  inline?: CardId;
}

/** The latest card the folder's filler left to end its worktree (kind `finish`); null when none. */
export function finishCardOf(cards: Readonly<Record<string, Card>>, maker: string | undefined): CardId | null {
  if (maker === undefined) return null;
  let found: CardId | null = null;
  for (const card of Object.values(cards)) if (card.owner === maker && card.kind === "finish") found = card.id;
  return found;
}

const [request, setRequest] = createSignal<EndRequest | null>(null);

/** The end dialog open now, or null. */
export const endRequest = request;

const [busy, setBusy] = createSignal(false);

/** Whether the dialog's call is under way: another request does not replace the one it answers. */
export const endBusy = busy;
export const setEndBusy = setBusy;

/** Opens the dialog on `r`; refused while the open one is still at its call. */
export function openEnd(r: EndRequest): void {
  if (busy()) return;
  unsettle(r.inline);
  setRequest({ ...r });
}

export function closeEnd(): void {
  setRequest(null);
  setBusy(false);
}

/** The plan of `r` for the values so far (none at the first ask). */
export async function fetchEndPlan(r: EndRequest, options?: EndValues): Promise<EndPlan> {
  const params: ConversationEndPlanParams = {
    conversation: r.conversation,
    action: r.action.id,
    ...(options === undefined ? {} : { options }),
    ...(r.card === null ? {} : { card: r.card }),
  };
  return (await connection.request("conversation.endPlan", params)).plan;
}

/** Ends the conversation (or answers the card) with the dialog's values. */
export async function runEnd(r: EndRequest, options: EndValues): Promise<ConversationEndResult> {
  return connection.request("conversation.end", {
    conversation: r.conversation,
    action: r.action.id,
    options,
    ...(r.card === null ? {} : { card: r.card }),
  });
}

/** A refusal in words: the plugin's message of a `-32002` (`EndRefusal`), else the error's. */
export function endRefusalText(error: unknown): string {
  if (error instanceof RpcFailure && error.code === codes.conflict) {
    const data = error.data;
    if (typeof data === "object" && data !== null && "message" in data && typeof data.message === "string" && data.message.trim() !== "") {
      return data.message;
    }
  }
  return messageOf(error);
}

/**
 * The dialog's Cancel: a card it answers is declined `cancelled`; the tool waiting on it returns.
 * A card no longer pending (Stop, another client answered) is refused with a conflict: there is
 * nothing to decline, so the dialog may close.
 */
export async function cancelEnd(r: EndRequest): Promise<void> {
  if (r.card === null) return;
  try {
    await answerCard(r.card, { kind: "confirmation", choice: "decline", reason: "cancelled" });
  } catch (e) {
    if (!(e instanceof RpcFailure && e.code === codes.conflict)) throw e;
  }
}

/**
 * Whether the dialog still has something to do: a card it answers is still pending, or, with no
 * card, the conversation is on the person's turn or done (`snapshot`: the conversation's).
 */
export function endStillOpen(r: EndRequest, snapshot: { conversation: Pick<Conversation, "state">; cards: Readonly<Record<string, Card>> }): boolean {
  if (r.card === null) return endsNow(snapshot.conversation.state);
  const card = snapshot.cards[r.card];
  return card === undefined || card.status === "pending";
}

/** The plan's values, with what the person changed over them. */
export function endValues(options: readonly EndOption[], edits: Readonly<EndValues>): EndValues {
  const values: EndValues = {};
  for (const o of options) values[o.id] = edits[o.id] ?? o.value;
  return values;
}

/**
 * The edits that still name something the plan offers: a refreshed plan may drop a choice an
 * earlier edit picked, and that edit would otherwise be submitted with no control left to change it.
 */
export function validEdits(options: readonly EndOption[], edits: Readonly<EndValues>): EndValues {
  const kept: EndValues = {};
  for (const [id, value] of Object.entries(edits)) {
    const option = options.find((o) => o.id === id);
    if (option?.kind === "choice" && !(option.choices ?? []).some((c) => c.id === value)) continue;
    kept[id] = value;
  }
  return kept;
}

/** Why the dialog's button is off, `null` when it may be pressed: a blocker, a required tick or text missing. */
export function endBlocked(plan: EndPlan, values: Readonly<EndValues>): string | null {
  const blocker = plan.blockers[0];
  if (blocker !== undefined) return blocker.message;
  for (const o of plan.options) {
    if (o.required !== true) continue;
    const v = values[o.id];
    if (o.kind === "check" ? v !== true : typeof v !== "string" || v.trim() === "") return et("required", { field: o.title });
  }
  return null;
}

const FROM = cvt("toast.from");
const owner = {};

/**
 * The plugin's message, without the link's address it ends with ("Pull request #12 opened:
 * https://…" is "Pull request #12 opened"): the link is shown as a link beside it.
 */
export function endOutcome(result: Pick<ConversationEndResult, "message" | "link">): string {
  const message = (result.message ?? "").trim();
  const url = result.link?.url;
  if (url === undefined || !message.endsWith(url)) return message;
  return message.slice(0, -url.length).replace(/[\s:—-]+$/u, "");
}

/**
 * The plugin's words once it ended, in a toast: its message and warnings, if any; with a `link`
 * (the pull request it opened), the toast's action is that link, opened in the system browser.
 */
export function endedToast(result: ConversationEndResult): void {
  const link = result.link;
  const lines = [endOutcome(result), ...(result.warnings ?? [])].filter((l) => l.trim() !== "");
  if (lines.length === 0 && link === undefined) return;
  const tone = (result.warnings ?? []).length > 0 ? "warning" : "success";
  const text = lines.length > 0 ? lines.join("\n") : et("ended");
  if (link === undefined) {
    toasts.pushView(owner, `end:${result.conversation.id}`, FROM, { text, tone }, null);
    return;
  }
  const open = () => { void openExternal(link.url); };
  toasts.pushView(owner, `end:${result.conversation.id}`, FROM, { text, tone, action: { label: link.title, open: link.url } }, open);
}

/** What the inline form under a finish card shows once its end returned a link (mockup git-worktrees 14). */
export interface EndSettled {
  action: EndAction;
  /** The plugin's words without the address (`endOutcome`); empty: none. */
  outcome: string;
  link: EndLink;
  warnings: string[];
}

const [settledByCard, setSettledByCard] = createSignal<Readonly<Record<string, EndSettled>>>({});

/** The settled result shown under `card`, or null. */
export function endSettledOf(card: string): EndSettled | null {
  return settledByCard()[card] ?? null;
}

/** Keeps the result of `r`, an inline form's end that returned a link, to show under its card. */
export function settleEnd(r: EndRequest, result: ConversationEndResult): void {
  const card = r.inline;
  const link = result.link;
  if (card === undefined || link === undefined) return;
  const settled: EndSettled = { action: r.action, outcome: endOutcome(result), link: { ...link }, warnings: [...(result.warnings ?? [])] };
  setSettledByCard((all) => ({ ...all, [card]: settled }));
}

/** Forgets the settled result under `card`: a new end opens there. */
function unsettle(card: string | undefined): void {
  if (card === undefined || !(card in settledByCard())) return;
  setSettledByCard((all) => Object.fromEntries(Object.entries(all).filter(([k]) => k !== card)));
}
