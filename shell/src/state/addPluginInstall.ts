// The add-plugin card of a plugin not installed yet (`data.install`; wiki: Core tools and cards ›
// `add-plugin`): **Add** installs it from the source through the Marketplace's own install
// (`plugin.sourcePlan`, its confirmation, `plugin.install`), then reads `plugin.addPlan` and answers
// the card with that plan: at once when it asks nothing the confirmation did not show
// (installAdd.ts's rule), else once the person confirms it in the Add dialog. Pure but for the
// calls passed in, so tested without a socket.

import type { AddPlan } from "@bindings/AddPlan";
import type { CardAnswer } from "@bindings/CardAnswer";
import type { PluginPermissions } from "@bindings/PluginPermissions";
import { RpcFailure, codes } from "../api/rpc";
import { planAfterInstall } from "./installAdd";
import { declinedOfPlan, planDeclining } from "./requests";

/** Where the card's own steps stand, beside the source plan's (downloading, refused, ready). */
export type CardInstallStep =
  /** Nothing under way: **Add <name>**, or **Try again** once something failed. */
  | { kind: "idle" }
  /** The confirmation is open on the plan the source gave. */
  | { kind: "confirm" }
  /** `plugin.install` refused or failed: said on the card, with Try again. */
  | { kind: "installFailed"; message: string }
  /** Installed: `plugin.addPlan` is read, and the card answered when it asks nothing new. */
  | { kind: "planning" }
  /** The plan asks more than the confirmation showed: the Add dialog shows it. */
  | { kind: "ask" };

/** **Add**'s answer for a card whose plugin was installed: the plan the person saw. */
export function addWithPlan(plan: AddPlan): CardAnswer {
  // Nothing was asked of the person here, so the optional requests stay unticked, as on any add card.
  return { kind: "add-plugin", choice: "add", plan: planDeclining(plan, declinedOfPlan(plan)) };
}

/**
 * Once installed: answers the card with the add plan when it asks nothing beyond `shown` (the
 * permissions the confirmation listed); `ask` when it asks more, could not be read, or nothing was
 * shown (the plugin was installed elsewhere since the card was proposed).
 */
export async function answerAfterInstall(
  workspace: string,
  plugin: string,
  shown: PluginPermissions | null,
  send: (answer: CardAnswer) => Promise<void>,
): Promise<"answered" | "ask"> {
  if (shown === null) return "ask";
  const planned = await planAfterInstall(workspace, plugin, shown);
  if (planned.kind === "ask") return "ask";
  await send(addWithPlan(planned.plan));
  return "answered";
}

/**
 * The words for a refused answer that only an install card meets: `-32602` there means the shell
 * answered Add before the plugin was installed or without its plan, a bug of the shell's. Null for
 * any other failure, said as the card always says it.
 */
export function installAnswerErrorText(error: unknown, name: string): string | null {
  if (!(error instanceof RpcFailure) || error.code !== codes.invalidParams) return null;
  return `Papote's shell answered without ${name} installed or without what adding it grants: this is a bug of the shell, please report it. Nothing was added; the card stays open.`;
}
