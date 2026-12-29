// The words and outcomes of the `confirmation`, `notification` and `secret` cards (wiki: Core
// tools and cards › confirmation, notification, secret). Pure, so the rules are tested without a
// page. An outcome comes off the wire: each reader checks the fields it returns and answers null
// for any other kind's outcome (an `add-plugin` one also has `decision`, but with `alsoAdded`).

import type { CardOutcome } from "@bindings/CardOutcome";
import type { ConfirmWhy } from "@bindings/ConfirmWhy";
import type { ConfirmationOutcome } from "@bindings/ConfirmationOutcome";
import type { AppAction } from "@bindings/AppAction";
import type { NotifyAction } from "@bindings/NotifyAction";
import type { Size } from "@bindings/Size";
import { RpcFailure, codes } from "../api/rpc";
import { cvt } from "./conversationStrings";
import { dl } from "./devLoopStrings";
import { parseShow, type ShowLink } from "./showLink";
import { statusLinkRoute } from "./statusLink";

/** The `confirmation` card's outcome, or null for any other kind's. */
export function confirmOutcomeOf(outcome: CardOutcome | null): ConfirmationOutcome | null {
  if (typeof outcome !== "object" || outcome === null || "alsoAdded" in outcome || !("decision" in outcome)) return null;
  const decision: unknown = outcome.decision;
  if (decision !== "confirmed" && decision !== "always-allowed" && decision !== "declined") return null;
  const reason: unknown = "reason" in outcome ? outcome.reason : null;
  const pick: unknown = "pick" in outcome ? outcome.pick : undefined;
  return {
    decision,
    reason: typeof reason === "string" && reason.trim() !== "" ? reason : null,
    ...(typeof pick === "string" && pick !== "" ? { pick } : {}),
  };
}

/** The settled words of a host card (the Browser origin gate) that was allowed, or null for any other decision. */
export function hostAllowedText(decision: ConfirmationOutcome["decision"], host: string, workspace: string): string | null {
  if (decision === "confirmed") return cvt("card.hostSettledOnce");
  if (decision === "always-allowed") return cvt("card.hostSettledAlways", { host, workspace });
  return null;
}

/** Whether a `notification` card's button was pressed (`{ pressed: true }`). */
export function notifyPressed(outcome: CardOutcome | null): boolean {
  if (typeof outcome !== "object" || outcome === null || !("pressed" in outcome)) return false;
  const pressed: unknown = outcome.pressed;
  return pressed === true;
}

/** Why a go-ahead is asked, as the card's label shows it (the wire value, as core-cards.html) and its icon. */
export const WHY: Record<ConfirmWhy, { label: string; icon: string }> = {
  "outside-workspace": { label: "outside-workspace", icon: "globe" },
  "hard-to-undo": { label: "hard-to-undo", icon: "triangle-alert" },
  "grants-reach": { label: "grants-reach", icon: "key" },
  "changes-workspace": { label: "changes-workspace", icon: "pencil" },
  "first-use": { label: "first use", icon: "lock" },
};

/**
 * The settled words of a first-use card (a plugin tool's first call in the workspace) that was
 * allowed, or null for any other decision.
 */
export function toolAllowedText(decision: ConfirmationOutcome["decision"], tool: string, workspace: string): string | null {
  if (decision === "confirmed") return "allowed once";
  if (decision === "always-allowed") return `${tool} always allowed in ${workspace}`;
  return null;
}

/** The `why` of a card, or null for a value this shell does not know (a newer core). */
export function whyOf(value: unknown): { label: string; icon: string } | null {
  return typeof value === "string" && Object.hasOwn(WHY, value) ? WHY[value as ConfirmWhy] : null;
}

/** How much a confirmation card stands out (permission-cards-options.html's D, "tone ladder"). */
export type ConfirmTone = "quiet" | "notable" | "careful";

/**
 * The card's tone from its `why`, whether it is a host card and the size of the permission it
 * grants (`grant.size`, a permission card's): `hard-to-undo` or a large permission is careful;
 * leaving the workspace (`outside-workspace`, a host) or `grants-reach` is notable; anything
 * else, an unknown `why` included, stays quiet.
 */
export function confirmTone(why: unknown, host: boolean, size?: Size): ConfirmTone {
  if (why === "hard-to-undo" || size === "large") return "careful";
  if (host || why === "outside-workspace" || why === "grants-reach") return "notable";
  return "quiet";
}

/**
 * Whether a card's details show in it rather than folded at its foot: a careful card's, since they
 * say what will happen, and a plugin's that grants reach (the account card, whose details list the
 * scopes the plugin gets: what the person decides on).
 */
export function detailsInView(tone: ConfirmTone, source: unknown, why: unknown, grant = false): boolean {
  // A permission card draws its item, size and reason on its face (GrantFacts.tsx): its details,
  // which say the same, stay folded.
  if (grant) return false;
  return tone === "careful" || (source === "plugin" && why === "grants-reach");
}

/** Who gets a permission card's item (`grant`): the plugin, by name, in which workspace, and how big it is. */
export interface Grantee {
  plugin: string;
  workspace: string;
  size: Size;
}

/**
 * A careful or notable card's note: the risk in one plain sentence, with its icon; null on a quiet
 * card. A permission card (`grantee`) names the plugin that gets the item, never the agent that
 * asked: a large one says it is large.
 */
export function confirmNote(why: unknown, host: boolean, agent: string, grantee?: Grantee): { text: string; icon: string } | null {
  if (grantee !== undefined) {
    const values = { plugin: grantee.plugin, workspace: grantee.workspace };
    return grantee.size === "large"
      ? { text: cvt("card.noteGrantLarge", values), icon: "triangle-alert" }
      : { text: cvt("card.noteGrant", values), icon: "key" };
  }
  if (why === "hard-to-undo") return { text: cvt("card.noteHardToUndo"), icon: "triangle-alert" };
  if (host) return { text: cvt("card.noteHost", { agent }), icon: "globe" };
  if (why === "outside-workspace") return { text: cvt("card.noteOutside"), icon: "globe" };
  if (why === "grants-reach") return { text: cvt("card.noteReach", { agent }), icon: "key" };
  return null;
}

/**
 * Who wrote a plugin's card, for "Why Papote asks you": the plugin's own words, except on an account
 * card (`accountCard`), whose words are Papote's (the scopes come from the catalogue) but for the
 * quoted reason.
 */
export function pluginWhoText(plugin: string, accountCard: boolean | undefined): string {
  return cvt(accountCard === true ? "card.pluginWhoAccount" : "card.pluginWho", { plugin });
}

/** A quiet card's one muted line (`first-use`, `changes-workspace`), or null. */
export function confirmQuietLine(why: unknown, tool: string, workspace: string): string | null {
  if (why === "first-use" && tool !== "") return cvt("card.quietFirstUse", { tool, workspace });
  if (why === "changes-workspace") return cvt("card.quietChanges");
  return null;
}

/**
 * A failed answer in words: `-32002` the card was already answered (or its turn ended), `-32003`
 * it is being answered; anything else in the shell's usual words.
 */
export function cardAnswerErrorText(err: unknown, fallback: (err: unknown) => string): string {
  if (!(err instanceof RpcFailure)) return fallback(err);
  if (err.code === codes.conflict) return "This card was already answered, or its turn has ended.";
  if (err.code === codes.busy) return "This card is already being answered. Try again in a moment.";
  return fallback(err);
}

/** What a notification's button does, as the shell can do it. */
export type NotifyTarget =
  | { kind: "route"; route: string; label: string }
  /** A `show:` link: its route, and the element rung there (state/showFollow.ts). */
  | { kind: "show"; show: ShowLink; label: string }
  | { kind: "command"; command: string; label: string }
  /** An action of the app itself (`papote.request_restart`'s Rebuild and restart). */
  | { kind: "app"; app: AppAction; label: string }
  | { kind: "unsupported"; label: string; why: string };

/**
 * A notification's button: an in-app route it opens, a command it runs, an action of the app,
 * or why it cannot be followed here. An app action this shell does not know (a newer core) is
 * refused. A `show:` link goes to its route and rings its anchor (wiki: Show links), one that
 * breaks its rules is refused; anything else is refused as a status link is (statusLinkRoute).
 */
export function notifyTarget(action: NotifyAction): NotifyTarget {
  if ("command" in action) return { kind: "command", command: action.command, label: action.label };
  if ("app" in action) {
    const app: unknown = action.app;
    return app === "dev-restart" ? { kind: "app", app, label: action.label } : { kind: "unsupported", label: action.label, why: dl("act.unknown") };
  }
  const route = statusLinkRoute(action.link);
  if (route !== null) return { kind: "route", route, label: action.label };
  const show = parseShow(action.link);
  if (show !== null) return { kind: "show", show, label: action.label };
  return { kind: "unsupported", label: action.label, why: "This link is not an address Papote can open." };
}
