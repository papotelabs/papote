// The `permission-refused` card's words (wiki: Core tools and cards › permission-refused): what
// was refused, what the person chose, and the answer's failures. Pure, so the rules are tested
// without a page.

import type { CardOutcome } from "@bindings/CardOutcome";
import type { LargePermission } from "@bindings/LargePermission";
import type { PermissionChoice } from "@bindings/PermissionChoice";
import type { PermissionRefusedOutcome } from "@bindings/PermissionRefusedOutcome";
import type { RefusedChoice } from "@bindings/RefusedChoice";
import type { RefusedResource } from "@bindings/RefusedResource";
import { RpcFailure, codes } from "../api/rpc";
import { pw } from "./permissionStrings";
import { isLarge } from "./sandboxLines";

/** How each resource reads: the card's title noun, the row's label and icon (as GrantList's rows). */
export const RESOURCE: Record<RefusedResource, { noun: string; label: string; icon: string }> = {
  file: { noun: pw("resource.file.noun"), label: pw("resource.file.label"), icon: "folder" },
  program: { noun: pw("resource.program.noun"), label: pw("resource.program.label"), icon: "square-terminal" },
  network: { noun: pw("resource.network.noun"), label: pw("resource.network.label"), icon: "globe" },
  secret: { noun: pw("resource.secret.noun"), label: pw("resource.secret.label"), icon: "key" },
};

const CHOICES: readonly RefusedChoice[] = ["allowed-once", "allowed-always", "refused", "blocked"];

function isRefusedChoice(value: unknown): value is RefusedChoice {
  return (CHOICES as readonly unknown[]).includes(value);
}

/** The card's outcome when it is a `permission-refused` one (other kinds' `choice` words differ). */
export function refusedOutcomeOf(outcome: CardOutcome | null): PermissionRefusedOutcome | null {
  if (typeof outcome !== "object" || outcome === null || !("choice" in outcome)) return null;
  const choice: unknown = outcome.choice;
  if (!isRefusedChoice(choice)) return null;
  const reload: unknown = "reload" in outcome ? outcome.reload : undefined;
  return reload === "pending" || reload === "done" ? { choice, reload } : { choice };
}

/**
 * A failed answer in words naming the button. `-32602`: Allow once on a file card (`file`; any other
 * `-32602` is said in the usual words); `-32002`: the
 * turn ended (Allow once), the card already answered, or nothing to reload; `-32003`: the same
 * card being answered. Anything else: `fallback` (the shell's usual words).
 */
export function refusedErrorText(
  err: unknown,
  choice: PermissionChoice,
  file: boolean,
  fallback: (err: unknown) => string,
): string {
  if (!(err instanceof RpcFailure)) return fallback(err);
  switch (err.code) {
    case codes.invalidParams:
      return choice === "allow-once" && file ? pw("refused.allowOnceFile") : fallback(err);
    case codes.conflict:
      if (choice === "allow-once") return pw("refused.turnEnded");
      if (choice === "reload") return pw("refused.nothingToReload");
      return pw("refused.answered");
    case codes.busy:
      return pw("refused.busy");
    default:
      return fallback(err);
  }
}

/** The owner of the core's own grant and refusals (`papote.run_trimmed`), never a plugin id. */
export const CORE_OWNER = "papote";

/** Whether a refusal is the core's own (its command tool's), not a plugin's. */
export function isCoreRefusal(plugin: string): boolean {
  return plugin === CORE_OWNER;
}

/** The refused owner's name: "Papote" for the core, else the plugin's name as `nameOf` gives it. */
export function ownerName(plugin: string, nameOf: (id: string) => string): string {
  return isCoreRefusal(plugin) ? pw("refused.core") : nameOf(plugin);
}

/**
 * The large-list class of a refused program, as the core computed it (`any-code` for `bash`), for
 * every owner, Papote included; null for any other resource, an ordinary program, or a card
 * written before the field (read defensively).
 */
export function refusedLargeOf(data: { resource: RefusedResource; large?: unknown }): LargePermission | null {
  return data.resource === "program" && isLarge(data.large) ? data.large : null;
}
