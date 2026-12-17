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
// The answer of the core request `providers.status` (WIT `papote:plugin/providers`.`status`), for
// a provider's plugin that passes its row on to its views: never the key, only where it comes from.
export type { ProvidersStatusAnswer } from "../../../bindings/ProvidersStatusAnswer.js";
export type { ProviderStatus } from "../../../bindings/ProviderStatus.js";
export type { ProviderKeyStatus } from "../../../bindings/ProviderKeyStatus.js";
