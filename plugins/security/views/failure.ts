// The place `security.scan-failure` (plugin.json, "Fix this scan"): the facts a scanner's failure
// card hands the shell's wand, which fills the prompt of a new conversation with security.operator.

/** The place of a failed scanner's card. */
export const FAILURE_MENU = "security.scan-failure";

/** The most characters of error a prepared conversation carries: a menu's facts over 1 KB of JSON are dropped whole. */
export const ERROR_FACT_MAX = 600;

const FENCE_END = /\[(end of untrusted)/gi;

/**
 * The facts of the place `security.scan-failure`: the scanner's name and id and the end of its
 * error, cut so the whole fits `ERROR_FACT_MAX` characters (the end of a message says most). The
 * prompt fences the error as untrusted output; a text that writes the closing marker itself gets a
 * `(` for its `[`, so it cannot end the fence early.
 */
export function failureFacts(scan: { id: string; label: string }, message: string): { scanner: string; id: string; error: string } {
  const text = message.trim().replace(FENCE_END, "($1");
  const error = text.length > ERROR_FACT_MAX ? `…${text.slice(text.length - ERROR_FACT_MAX + 1)}` : text;
  return { scanner: scan.label.slice(0, 60), id: scan.id.slice(0, 40), error };
}
