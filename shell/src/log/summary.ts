// `announce: "summary"` (wiki: Log widget, "Accessibility"): while lines arrive and the log has the
// focus, "128 new lines, 2 errors" at most once each 10 s, counted from the focus or the last one.

import type { LogBuffer } from "./buffer";
import { t, tn } from "./strings";

/** At most one message this often. */
export const SUMMARY_MS = 10_000;

export function createSummary(o: { on: () => boolean; buffer: () => LogBuffer; locale: () => string; say: (text: string) => void; now?: () => number }) {
  const now = o.now ?? Date.now;
  let since = { at: 0, lines: 0, errors: 0 };
  return {
    /** The log took the focus: counted from here. */
    start(): void {
      since = { at: now(), ...o.buffer().added };
    },
    /** A frame drew while the log has the focus. */
    tick(): void {
      if (!o.on()) return;
      const at = now();
      const added = o.buffer().added;
      if (added.lines < since.lines) since = { at, ...added };
      if (at - since.at < SUMMARY_MS || added.lines === since.lines) return;
      const lines = tn("say.newLines", added.lines - since.lines, o.locale());
      const errors = added.errors - since.errors;
      o.say(errors > 0 ? t("say.summary", { lines, errors: tn("say.errors", errors, o.locale()) }) : lines);
      since = { at, ...added };
    },
  };
}
