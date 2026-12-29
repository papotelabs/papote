// A plugin view's asks of the person and what a view hears of the conversations (wiki: Plugin
// runtime): `conversation.propose` (a new conversation, its task unsent in the composer, marked
// `proposedBy`), `plugin.notify` (a bell entry of kind `notify` with no conversation), both sent by
// the shell on the person's press, with the view's own workspace and plugin; and the `turn.ended`
// notification, to the connections watching `workspace/<slug>`. `-32602` for bad params or an agent
// the workspace lacks (its message lists those it has), `-32001` for any other refusal (a folder
// outside the workspace, the rate: ten proposals, five notifications a minute). What comes off the
// wire is untrusted: anything else reads as `null`.

import type { ConversationProposeParams } from "@bindings/ConversationProposeParams";
import type { ConversationProposeResult } from "@bindings/ConversationProposeResult";
import type { ConversationStartParams } from "@bindings/ConversationStartParams";
import type { ConversationStartPrepareParams } from "@bindings/ConversationStartPrepareParams";
import type { ConversationStartPrepareResult } from "@bindings/ConversationStartPrepareResult";
import type { ConversationStartResult } from "@bindings/ConversationStartResult";
import type { PluginNotifyParams } from "@bindings/PluginNotifyParams";
import type { TurnEndedParams } from "@bindings/TurnEndedParams";
import type { TurnOutcome } from "@bindings/TurnOutcome";
import { isRecord, membersOf } from "./json";

/** The plugin asks' methods, merged into `Methods`. */
export interface PluginAsksMethods {
  /** Answers the new conversation's id; the shell opens it. */
  "conversation.propose": { params: ConversationProposeParams; result: ConversationProposeResult };
  /** Answers `{}`; the entry then comes as a `notification`. */
  "plugin.notify": { params: PluginNotifyParams; result: unknown };
  /** Checks the list and keeps it under a one-time token; starts nothing. Refused whole when one entry is not valid. */
  "conversation.startPrepare": { params: ConversationStartPrepareParams; result: ConversationStartPrepareResult };
  /** Starts exactly the prepared list (the token is good once, for ten minutes). */
  "conversation.start": { params: ConversationStartParams; result: ConversationStartResult };
  /** Drops a prepared list; answers `{}`. */
  "conversation.startCancel": { params: ConversationStartParams; result: unknown };
}

/** The pushed message, part of `Incoming`. */
export type PluginAsksIncoming =
  /** A turn of a conversation of a watched workspace ended (`turn.ended`): no `seq`, not replayed. */
  { kind: "turn-ended"; ended: TurnEndedParams };

const OUTCOMES = membersOf<TurnOutcome>({ completed: true, closed: true, stopped: true });

/** A `turn.ended`, when it reads as one: its workspace, conversation and turn named, its outcome known. */
export function turnEndedOf(value: unknown): TurnEndedParams | null {
  if (!isRecord(value)) return null;
  const { workspace, conversation, turn } = value;
  if (typeof workspace !== "string" || workspace === "" || typeof conversation !== "string" || conversation === "") return null;
  if (typeof turn !== "string" || turn === "") return null;
  const outcome = OUTCOMES.find((o) => o === value.outcome);
  return outcome === undefined ? null : { workspace, conversation, turn, outcome };
}
