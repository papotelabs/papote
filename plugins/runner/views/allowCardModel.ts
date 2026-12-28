// The `allow` card's logic (views/allowCard.ts; backend `plugin_allow.rs`), pure so it is tested
// without a shell. The card's data is the script as the backend listed it when the agent asked
// (`ask_allow`, or `start` of a script that needs the OK), fixed once shown; what the card says
// now comes from the backend's `script` read, never from that data alone: a card drawn again
// later shows the script allowed, changed or gone as it is then.

import { workspaceLink } from "@papote/plugin/view";
import { reasonOf } from "./errors.ts";
import { asEntry, type Entry, type SavedBy, type ValidScript } from "./model.ts";

/** What the card says of its script now. */
export type Phase =
  /** Not read yet, or the read failed: Allow is offered, since the backend checks the digest. */
  | { kind: "reading" }
  /** Still the line the card shows, still needing the OK: Allow. */
  | { kind: "needs-ok" }
  /** The person declined the card's line: it will not run, and agents no longer ask; Allow stays in the Runner tab. */
  | { kind: "declined" }
  /** The card's line is allowed, by the person or by an agent's `allow_script` (`by`). */
  | { kind: "allowed"; by: SavedBy | null }
  /** The file's script is no longer the card's line (or cannot run): nothing to allow here. */
  | { kind: "changed" }
  /** No script of that name any more. */
  | { kind: "gone" };

/** The card's data, checked: a script the backend could read; null when it is not one. */
export function asCard(data: unknown): ValidScript | null {
  const e = asEntry(data);
  return e?.valid ? e : null;
}

/** What the card shows of `card` when the file's script is `now` (null: no such script). */
export function phaseOf(card: ValidScript, now: Entry | null): Phase {
  if (now === null) return { kind: "gone" };
  if (!now.valid || now.digest !== card.digest) return { kind: "changed" };
  if (!now.needsOk) return { kind: "allowed", by: now.allowedBy };
  return { kind: now.declined ? "declined" : "needs-ok" };
}

/**
 * The script in a `script` or `allow` answer (`{ script }`): the entry, null when the file has no
 * such script, undefined when the answer is not shaped as one.
 */
export function scriptNow(answer: unknown): Entry | null | undefined {
  if (typeof answer !== "object" || answer === null || !("script" in answer)) return undefined;
  const s: unknown = (answer as { script: unknown }).script;
  return s === null ? null : (asEntry(s) ?? undefined);
}

/** What a refused Allow says of the script (`data.reason`), or null when the refusal is shown as words. */
export function phaseAfterRefusal(e: unknown): Phase | null {
  const reason = reasonOf(e);
  if (reason === "changed" || reason === "invalid") return { kind: "changed" };
  if (reason === "unknown") return { kind: "gone" };
  return null;
}

/** Whether Allow and Decline are offered in `phase`: only while the card's line may still need the OK. */
export function offersAllow(phase: Phase): boolean {
  return phase.kind === "needs-ok" || phase.kind === "reading";
}

/** The script in the Runner tab. */
export function cardHref(name: string): string {
  return workspaceLink(["runner"], { script: name });
}
