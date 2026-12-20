// The backend contract's types, generated from Papote's Rust by ts-rs into the repository's
// bindings/ folder: re-exported here, never copied by hand, so they cannot drift from what the
// core reads. The build emits them into dist/bindings/ beside the package's own files.

export type { CardEntry } from "../../../bindings/CardEntry.js";
export type { PluginCard } from "../../../bindings/PluginCard.js";
export type { PluginPermissions } from "../../../bindings/PluginPermissions.js";
export type { Side } from "../../../bindings/Side.js";
export type { StatusEntry } from "../../../bindings/StatusEntry.js";
export type { StatusValue } from "../../../bindings/StatusValue.js";
export type { TabEntry } from "../../../bindings/TabEntry.js";
export type { Tone } from "../../../bindings/Tone.js";
export type { When } from "../../../bindings/When.js";
export type { ContextFact } from "../../../bindings/ContextFact.js";
export type { ContextType } from "../../../bindings/ContextType.js";
export type { OfferEntry } from "../../../bindings/OfferEntry.js";
export type { PluginId } from "../../../bindings/PluginId.js";
export type { SlotAccepts } from "../../../bindings/SlotAccepts.js";
export type { SlotCallAnswer } from "../../../bindings/SlotCallAnswer.js";
export type { SlotCallError } from "../../../bindings/SlotCallError.js";
export type { SlotCallParams } from "../../../bindings/SlotCallParams.js";
export type { SlotCallResult } from "../../../bindings/SlotCallResult.js";
export type { SlotCallStep } from "../../../bindings/SlotCallStep.js";
export type { SlotKind } from "../../../bindings/SlotKind.js";
// The answer of the core request `claude.status` (WIT `papote:plugin/claude`.`status`), for a
// plugin that passes it on to its views (wiki: Claude plugin, The core request).
export type { ClaudeStatus } from "../../../bindings/ClaudeStatus.js";
export type { ClaudeCli } from "../../../bindings/ClaudeCli.js";
export type { PlanUsage } from "../../../bindings/PlanUsage.js";
export type { PlanWindow } from "../../../bindings/PlanWindow.js";
// The answer of the core request `provider.status` (WIT `papote:plugin/provider`.`status`, params
// `{ provider?: string, refresh?: boolean }`, the provider being the calling plugin's own id), for a
// key-based provider's plugin that passes its row, key, models and tiers on to its views.
export type { ProviderPluginStatus } from "../../../bindings/ProviderPluginStatus.js";
export type { ProviderKey } from "../../../bindings/ProviderKey.js";
export type { KeyFound } from "../../../bindings/KeyFound.js";
export type { ProviderModel } from "../../../bindings/ProviderModel.js";
export type { ModelPriceUsd } from "../../../bindings/ModelPriceUsd.js";
export type { ModelsFrom } from "../../../bindings/ModelsFrom.js";
export type { ProviderState } from "../../../bindings/ProviderState.js";
export type { ProviderProblem } from "../../../bindings/ProviderProblem.js";
export type { TierRow } from "../../../bindings/TierRow.js";
export type { Tier } from "../../../bindings/Tier.js";
// The core request `conversation.list` (WIT `papote:plugin/conversation`.`request`, a native
// backend on its channel), for a plugin granted `capability:conversations.read`: its params, and
// its answer, which a backend passes on to its views. The views hear `conversations.changed`.
export type { ConversationListParams } from "../../../bindings/ConversationListParams.js";
export type { ConversationList } from "../../../bindings/ConversationList.js";
export type { ListedConversation } from "../../../bindings/ListedConversation.js";
export type { TurnNow } from "../../../bindings/TurnNow.js";
export type { TurnSpend } from "../../../bindings/TurnSpend.js";
export type { TurnCaps } from "../../../bindings/TurnCaps.js";
export type { WaitingOn } from "../../../bindings/WaitingOn.js";
