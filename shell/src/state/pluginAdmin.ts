// Adding and removing a workspace's plugins (wiki: Plugin runtime › As built: plugins added per
// workspace): the words the shell shows for them. Pure, so the rules are tested without a page:
// a refusal as a sentence naming the plugins, what a plugin is granted, what it lends.

import type { CardOutcome } from "@bindings/CardOutcome";
import type { AddPluginOutcome } from "@bindings/AddPluginOutcome";
import type { ChangeRefusalData } from "@bindings/ChangeRefusalData";
import type { NotFoundReason } from "@bindings/NotFoundReason";
import type { PluginRef } from "@bindings/PluginRef";
import type { RequirementFault } from "@bindings/RequirementFault";
import type { UnavailableReason } from "@bindings/UnavailableReason";
import type { Lends } from "@bindings/Lends";
import type { HostCapability } from "@bindings/HostCapability";
import type { PluginPermissions } from "@bindings/PluginPermissions";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { readNotFound, readRefusal, readUnavailable } from "../api/errorData";
import { RpcFailure, codes } from "../api/rpc";
import { HOST_LABEL, HOST_WORDS, isHostCapability } from "./hostLines";
import { pc, plainErrorWords, rpcErrorWords } from "./pluginChangeStrings";
import { joinNames, pcs, requiredByLine, toolsCount } from "./pluginCountStrings";
import { slotWords } from "./storePage";

/** "A", "A and B", "A, B and C". */
export function listWords(items: readonly string[]): string {
  return joinNames(items, "and");
}

export interface ChangeContext {
  /** `plan`: asking `plugin.addPlan`; `card`: answering an `add-plugin` card. */
  action: "add" | "remove" | "plan" | "card";
  /** The plugin asked for, by id. */
  plugin: string;
  /** The workspace's display name. */
  workspaceName: string;
  /** A plugin's display name from its id; the id when it is not known. */
  nameOf: (id: string) => string;
}

/** A plugin an error names: the name the server gave, else the shell's, else its id. */
export function refName(ref: PluginRef, nameOf: (id: string) => string): string {
  return ref.name ?? nameOf(ref.id);
}

/**
 * Why adding or removing failed (or the plan or the card's answer), as a sentence naming the
 * plugins involved, from the error's typed data. The server's own message only for what the
 * shell has no words of its own.
 */
export function changeErrorText(error: unknown, ctx: ChangeContext): string {
  const name = ctx.nameOf(ctx.plugin);
  const ws = ctx.workspaceName;
  if (!(error instanceof RpcFailure)) return plainErrorWords(error);
  const fallback = error.message || pc(ctx.action === "remove" ? "change.cannotRemove" : "change.cannotAdd", { plugin: name, workspace: ws });
  switch (error.code) {
    case codes.conflict: {
      const refusal = readRefusal(error.data);
      return refusal ? refusalText(refusal, ctx) : fallback;
    }
    case codes.notFound:
      return notFoundText(readNotFound(error.data), ctx) ?? fallback;
    case codes.pluginUnavailable:
      return unavailableText(readUnavailable(error.data), name) ?? fallback;
  }
  return rpcErrorWords(error, ws) ?? fallback;
}

/** A `-32001`, by what was not found; `null` for a reason that has no words here. */
export function notFoundText(reason: NotFoundReason | null, ctx: ChangeContext): string | null {
  const values = { plugin: ctx.nameOf(ctx.plugin), workspace: ctx.workspaceName };
  switch (reason) {
    case "unknown-plugin":
      return pc("notFound.unknownPlugin", values);
    case "not-added":
      return pc("notFound.notAdded", values);
    case "unknown-workspace":
      return pc("notFound.unknownWorkspace", values);
    case "unknown-card":
      return pc("notFound.unknownCard");
    case "unknown-conversation":
      return pc("notFound.unknownConversation");
    case "output-removed":
      return pc("notFound.outputRemoved");
    case "unknown-turn":
    case "unknown-output":
    case "unknown-attachment":
    case "unknown-level":
    case "unknown-mcp-link":
    case "unknown-account":
    case "undeclared":
    case null:
      return null;
  }
}

function unavailableText(reason: UnavailableReason | null, name: string): string | null {
  switch (reason) {
    case "unavailable":
      return pc("unavailable.unavailable", { plugin: name });
    case "timeout":
      return pc("unavailable.timeout", { plugin: name });
    case "protocol":
      return pc("unavailable.protocol", { plugin: name });
    case null:
      return null;
  }
}

/** One refusal of the plugin rules, by name. */
export function refusalText(r: ChangeRefusalData, ctx: ChangeContext): string {
  const plugin = ctx.nameOf(ctx.plugin);
  const workspace = ctx.workspaceName;
  // The plugin asked for is "it" in its own sentence.
  const who = (ref: PluginRef) => (ref.id === ctx.plugin ? pc("refusal.it") : refName(ref, ctx.nameOf));
  switch (r.reason) {
    case "already-added":
      return pc("refusal.alreadyAdded", { plugin: refName(r.plugin, ctx.nameOf), workspace });
    case "changed":
      return pc("refusal.changed", { plugin });
    case "requirement":
      return pc("refusal.requirement", { plugin, workspace, why: requirementText(who(r.plugin), refName(r.requires, ctx.nameOf), r.range, r.cause) });
    case "conflict":
      return pc("refusal.conflict", { plugin, workspace, who: who(r.plugin), other: who(r.with) });
    case "required-by":
      return pc("refusal.requiredBy", { plugin: refName(r.plugin, ctx.nameOf), workspace, why: requiredByText(r.by, ctx.nameOf) });
  }
}

/** "it needs Dice faces ^1.0, but 0.9.0 is found." */
function requirementText(who: string, required: string, range: string, cause: RequirementFault): string {
  switch (cause.kind) {
    case "wrong-version":
      return pc("requirement.wrongVersion", { who, required, wanted: cause.wanted, found: cause.found });
    case "missing":
      return pc("requirement.missing", { who, required, range });
    case "unreadable-range":
      return pc("requirement.unreadableRange", { who, required, range });
  }
}

/** "Demo requires it; remove Demo first." (the plugins added here that require one). */
export function requiredByText(by: readonly PluginRef[], nameOf: (id: string) => string): string {
  if (by.length === 0) return pcs("requiredBy.unnamed");
  const names = listWords(by.map((p) => refName(p, nameOf)));
  return requiredByLine(by.length, names);
}


/** One value of a permission line: mono text, with an optional plain note. */
export interface GrantChip {
  text: string;
  note: string | null;
  /** On the `host` line: the capability it says, for its large mark. */
  capability?: HostCapability;
}

/** One line of "It asks for": always drawn, with `none` when empty, as the mockup's card does. */
export interface GrantRow {
  key: "files" | "programs" | "network" | "embed" | "host" | "secrets";
  label: string;
  icon: string;
  chips: GrantChip[];
  /** What the line says when there is nothing: "none", "no programs". */
  none: string;
}

/**
 * The permissions block as the add card and the confirmation list it: folders, programs, network,
 * secrets (embeds, and what it asks Papote itself to do, when any).
 */
export function grantRows(p: PluginPermissions): GrantRow[] {
  const files: GrantChip[] = [
    ...p.files.read.map((text) => ({ text, note: pc("grant.read") })),
    ...p.files.write.map((text) => ({ text, note: pc("grant.write") })),
    ...p.files.cache.map((text) => ({ text, note: pc("grant.cache") })),
  ];
  const programs: GrantChip[] = [
    ...p.programs.always.map((text) => ({ text, note: null })),
    ...p.programs.detect.map((text) => ({ text, note: pc("grant.detect") })),
  ];
  const rows: GrantRow[] = [
    { key: "files", label: pc("grant.files"), icon: "folder", chips: files, none: pc("grant.none") },
    { key: "programs", label: pc("grant.programs"), icon: "square-terminal", chips: programs, none: pc("grant.noPrograms") },
    { key: "network", label: pc("grant.network"), icon: "globe", chips: p.network.map((text) => ({ text, note: null })), none: pc("grant.noNetwork") },
  ];
  if (p.embed.length > 0) {
    rows.push({ key: "embed", label: pc("grant.embed"), icon: "globe", chips: p.embed.map((text) => ({ text, note: null })), none: pc("grant.none") });
  }
  // Absent from a grant recorded before it existed.
  const host = (p.host as HostCapability[] | undefined) ?? [];
  if (host.length > 0) {
    const chips = host.filter(isHostCapability).map((capability) => ({ text: HOST_WORDS[capability], note: null, capability }));
    rows.push({ key: "host", label: HOST_LABEL, icon: "monitor", chips, none: pc("grant.none") });
  }
  rows.push({
    key: "secrets",
    label: pc("grant.secrets"),
    icon: "key",
    chips: p.secrets.map((s) => ({ text: s.label.trim() || s.id, note: s.description.trim() || null })),
    none: pc("grant.noSecrets"),
  });
  return rows;
}

/** Most tool names one chip lists; the rest are counted. */
export const MAX_TOOL_NAMES = 6;

/** "It lends:" chips, from the card's `lends`: tools, then contributions, then agents. */
export function lendChips(lends: Lends): string[] {
  const chips: string[] = [];
  const tools = lends.tools;
  if (tools.length > 0) {
    const shown = tools.slice(0, MAX_TOOL_NAMES).join(", ");
    const more = tools.length > MAX_TOOL_NAMES ? pcs("toolsMore", { count: tools.length - MAX_TOOL_NAMES }) : "";
    chips.push(pcs("toolsChip", { tools: toolsCount(tools.length), names: shown, more }));
  }
  // Named contributions one chip each; unnamed ones counted per slot, in first-seen order.
  const unnamed = new Map<string, number>();
  for (const c of lends.contributions) {
    const words = slotWords(c.slot);
    const name = c.name?.trim() ?? "";
    if (name !== "") chips.push(pc("lends.named", { slot: words?.one ?? c.slot, name }));
    else unnamed.set(c.slot, (unnamed.get(c.slot) ?? 0) + 1);
  }
  for (const [slot, n] of unnamed) {
    const words = slotWords(slot);
    chips.push(words ? pcs("slotChip", { count: n, word: n === 1 ? words.one : words.many }) : pcs("slotUnknown", { count: n, slot }));
  }
  chips.push(pc(lends.agents.length > 0 ? "lends.agents" : "lends.noAgents"));
  return chips;
}

/** The card's outcome when it is an `add-plugin` one. */
export function addOutcomeOf(outcome: CardOutcome | null): AddPluginOutcome | null {
  return outcome !== null && "alsoAdded" in outcome ? outcome : null;
}

/** A plugin's display name in the workspace's snapshot, else its id (own keys only). */
export function nameIn(snapshot: PluginsSnapshot | undefined, id: string): string {
  if (!snapshot || !Object.hasOwn(snapshot.plugins, id)) return id;
  return snapshot.plugins[id]?.name ?? id;
}
