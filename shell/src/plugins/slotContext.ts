// The weight of a `ui-slot`'s `context` (wiki: Remote rendering, "ui-slot"): 4 KiB in a core
// slot, 20 KiB in a view slot the hosting view's own plugin owns (a Dashboard panel: its config,
// up to 16 KiB, with the other fields). Measured as the JSON text in UTF-8, what crosses to the
// lent view's worker. Over it, the slot runs no view and says so: a view is never told a context
// cut short. Pure, so the rule is tested without a page.

import { OWNED_SLOT_CONTEXT_MAX_BYTES, SLOT_CONTEXT_MAX_BYTES } from "@papote/plugin";

export type ContextWeight = { ok: true } | { ok: false; bytes: number; max: number };

const encoder = new TextEncoder();

/** The context's JSON text, in UTF-8 bytes; anything that is not JSON weighs too much. */
export function contextBytes(context: unknown): number {
  try {
    const json = JSON.stringify(context ?? {});
    return typeof json === "string" ? encoder.encode(json).length : Number.POSITIVE_INFINITY;
  } catch {
    return Number.POSITIVE_INFINITY;
  }
}

/** Whether `context` may cross to a slot's view: `owned` when the slot is the hosting plugin's own. */
export function weighContext(context: unknown, owned: boolean): ContextWeight {
  const max = owned ? OWNED_SLOT_CONTEXT_MAX_BYTES : SLOT_CONTEXT_MAX_BYTES;
  const bytes = contextBytes(context);
  return bytes <= max ? { ok: true } : { ok: false, bytes, max };
}

const TEXT = {
  tooLarge: "{title}: not started. What it is given is too large ({size}; at most {max}).",
  tooLargeNotJson: "{title}: not started. What it is given is not plain data.",
} as const;

/** Bytes as kilobytes of 1,024, one decimal at most, rounded up (20,481 bytes is not "20 KB"). */
const kib = (bytes: number, locale: string) => `${new Intl.NumberFormat(locale, { maximumFractionDigits: 1 }).format(Math.ceil((bytes / 1024) * 10) / 10)} KB`;

/** The line a slot shows when its context weighs too much, its sizes in `locale`. */
export function tooLargeText(title: string, weight: { bytes: number; max: number }, locale = "en"): string {
  const values: Record<string, string> = { title, size: kib(weight.bytes, locale), max: kib(weight.max, locale) };
  const line = Number.isFinite(weight.bytes) ? TEXT.tooLarge : TEXT.tooLargeNotJson;
  return line.replace(/\{(\w+)\}/g, (all, name: string) => values[name] ?? all);
}
